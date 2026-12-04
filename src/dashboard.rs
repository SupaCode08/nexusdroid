use crate::adb::{self, AvdConfig};
use crate::icons::Icon;
use crate::theme::*;
use crate::win32_embed;
use eframe::egui::{self, vec2, Stroke};
use std::collections::{HashMap, HashSet};
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const TOAST_FOR: Duration = Duration::from_secs(4);

#[derive(Default)]
struct Shared {
    running: HashMap<String, String>, // avd name -> serial
    open_windows: HashSet<String>,    // avd names whose player window is open
    toast: Option<(String, bool, Instant)>,
    creating: bool,
    created: bool,
}

enum RowAction {
    Start(String, bool),
    Show(String),
    Stop(String, String),
    Edit(AvdConfig),
}

pub struct Dashboard {
    avds: Vec<AvdConfig>,
    show_create: bool,
    new_cfg: AvdConfig,
    edit_cfg: Option<AvdConfig>,
    shared: Arc<Mutex<Shared>>,
    logo: egui::TextureHandle,
}

pub fn name_error(name: &str, existing: &[AvdConfig]) -> Option<&'static str> {
    if name.is_empty() {
        Some(tr("ตั้งชื่อเครื่องก่อน", "Enter a device name"))
    } else if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.') {
        Some(tr("ใช้ได้เฉพาะ A-Z, 0-9, _ - .", "Use only A-Z, 0-9, _ - ."))
    } else if existing.iter().any(|a| a.name.eq_ignore_ascii_case(name)) {
        Some(tr("มีเครื่องชื่อนี้แล้ว", "A device with this name already exists"))
    } else {
        None
    }
}

/// Opens (or focuses) the separate player window for a device.
pub fn open_player(name: &str, cold: bool) -> Result<(), String> {
    if let Some(hwnd) = win32_embed::find_window_by_title(&player_title(name)) {
        win32_embed::focus_window(hwnd);
        return Ok(());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut cmd = Command::new(exe);
    cmd.args(["--player", name]).creation_flags(0x0800_0000);
    if cold {
        cmd.arg("--cold");
    }
    cmd.spawn().map(|_| ()).map_err(|e| trf!("เปิดหน้าต่างเครื่องไม่ได้: {e}", "Couldn't open the device window: {e}"))
}

impl Dashboard {
    pub fn new(ctx: &egui::Context) -> Self {
        let avds = adb::list_avds();
        let shared = Arc::new(Mutex::new(Shared::default()));

        // One `adb devices` + window scan every 2.5s off the UI thread so dragging never stutters.
        let poll_shared = Arc::clone(&shared);
        let poll_ctx = ctx.clone();
        let initial_names: Vec<String> = avds.iter().map(|a| a.name.clone()).collect();
        thread::spawn(move || {
            let mut names = HashMap::new();
            let mut known = initial_names;
            loop {
                let map: HashMap<String, String> =
                    adb::running_devices(&mut names).into_iter().map(|(s, n)| (n, s)).collect();
                for k in map.keys() {
                    if !known.contains(k) {
                        known.push(k.clone());
                    }
                }
                let open: HashSet<String> = known
                    .iter()
                    .filter(|n| win32_embed::find_window_by_title(&player_title(n)).is_some())
                    .cloned()
                    .collect();
                let changed = {
                    let mut st = lock(&poll_shared);
                    let changed = st.running != map || st.open_windows != open;
                    st.running = map;
                    st.open_windows = open;
                    changed
                };
                if changed {
                    poll_ctx.request_repaint();
                }
                thread::sleep(Duration::from_millis(2500));
            }
        });

        let new_cfg = new_device_cfg(avds.len());
        let logo = app_logo_texture(ctx);
        Self { avds, show_create: false, new_cfg, edit_cfg: None, shared, logo }
    }

    fn toast(&self, msg: impl Into<String>, err: bool) {
        lock(&self.shared).toast = Some((msg.into(), err, Instant::now()));
    }

    fn create_device(&mut self, ctx: &egui::Context) {
        let cfg = self.new_cfg.clone();
        lock(&self.shared).creating = true;
        let shared = Arc::clone(&self.shared);
        let ctx = ctx.clone();
        thread::spawn(move || {
            let res = adb::create_avd(&cfg);
            {
                let mut st = lock(&shared);
                st.creating = false;
                st.toast = Some(match res {
                    Ok(()) => {
                        st.created = true;
                        (trf!("สร้าง {} แล้ว", "Created {}", cfg.name), false, Instant::now())
                    }
                    Err(e) => (trf!("สร้างไม่สำเร็จ: {e}", "Couldn't create the device: {e}"), true, Instant::now()),
                });
            }
            ctx.request_repaint();
        });
    }

    fn stop_device(&self, ctx: &egui::Context, name: String, serial: String) {
        let shared = Arc::clone(&self.shared);
        let ctx = ctx.clone();
        thread::spawn(move || {
            let res = adb::stop_emulator(&serial);
            {
                let mut st = lock(&shared);
                st.running.remove(&name);
                st.toast = Some(match res {
                    Ok(_) => (trf!("ปิด {name} แล้ว (บันทึกสถานะไว้เปิดเร็วครั้งหน้า)", "Shut down {name} (state saved for a fast next boot)"), false, Instant::now()),
                    Err(e) => (trf!("ปิด {name} ไม่สำเร็จ: {e}", "Couldn't shut down {name}: {e}"), true, Instant::now()),
                });
            }
            ctx.request_repaint();
        });
    }
}

impl eframe::App for Dashboard {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let (running, open_windows, toast, creating, created) = {
            let mut st = lock(&self.shared);
            if st.toast.as_ref().map_or(false, |(_, _, at)| at.elapsed() > TOAST_FOR) {
                st.toast = None;
            }
            if let Some((_, _, at)) = &st.toast {
                ctx.request_repaint_after(TOAST_FOR.saturating_sub(at.elapsed()));
            }
            (
                st.running.clone(),
                st.open_windows.clone(),
                st.toast.as_ref().map(|(m, e, _)| (m.clone(), *e)),
                st.creating,
                std::mem::take(&mut st.created),
            )
        };
        if created {
            self.avds = adb::list_avds();
            self.show_create = false;
            self.new_cfg = new_device_cfg(self.avds.len());
        }

        self.header(ctx, running.len());

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(PAPER).inner_margin(egui::Margin::symmetric(24.0, 20.0)))
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                if self.edit_cfg.is_some() {
                    self.settings(ui);
                } else if self.show_create {
                    self.create(ui, creating);
                } else if self.avds.is_empty() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(rect.height() * 0.3);
                        ui.label(h(tr("ยังไม่มีเครื่อง", "No devices yet"), 18.0, INK));
                        ui.add_space(4.0);
                        ui.label(t(tr("สร้างเครื่อง Android 15 เครื่องแรกเพื่อเริ่มใช้งาน", "Create your first Android 15 device to get started"), 13.0, INK_2));
                        ui.add_space(16.0);
                        if button(ui, tr("เพิ่มเครื่อง", "New device"), Some(Icon::Plus), Kind::Primary, true).clicked() {
                            self.show_create = true;
                        }
                    });
                } else {
                    let mut action = None;
                    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 10.0;
                        for avd in &self.avds {
                            let serial = running.get(&avd.name).cloned();
                            let window_open = open_windows.contains(&avd.name);
                            if let Some(a) = device_row(ui, avd, serial, window_open) {
                                action = Some(a);
                            }
                        }
                    });
                    let opened = match action {
                        Some(RowAction::Start(name, cold)) => Some(open_player(&name, cold)),
                        Some(RowAction::Show(name)) => Some(open_player(&name, false)),
                        Some(RowAction::Stop(name, serial)) => {
                            self.stop_device(ctx, name, serial);
                            None
                        }
                        Some(RowAction::Edit(cfg)) => {
                            self.edit_cfg = Some(cfg);
                            None
                        }
                        None => None,
                    };
                    if let Some(Err(e)) = opened {
                        self.toast(e, true);
                    }
                }
                if let Some((msg, err)) = &toast {
                    paint_toast(ui, rect, msg, *err);
                }
            });
    }
}

impl Dashboard {
    fn header(&mut self, ctx: &egui::Context, running: usize) {
        egui::TopBottomPanel::top("nx_header")
            .resizable(false)
            .exact_height(60.0)
            .frame(
                egui::Frame::none()
                    .fill(CARD)
                    .stroke(Stroke::new(1.0_f32, LINE))
                    .inner_margin(egui::Margin::symmetric(24.0, 0.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.add(egui::Image::new(&self.logo).fit_to_exact_size(vec2(30.0, 30.0)));
                    ui.add_space(6.0);
                    ui.label(h("NexusDroid", 16.0, INK));

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if !self.show_create && self.edit_cfg.is_none() {
                            if button(ui, tr("เพิ่มเครื่อง", "New device"), Some(Icon::Plus), Kind::Primary, true).clicked() {
                                self.show_create = true;
                            }
                            if button(ui, "", Some(Icon::Refresh), Kind::Ghost, true).on_hover_text(tip(tr("รีเฟรชรายการ", "Refresh list"))).clicked() {
                                self.avds = adb::list_avds();
                            }
                            ui.add_space(8.0);
                        }
                        let lang = if en() { "ไทย" } else { "EN" };
                        if button(ui, lang, None, Kind::Ghost, true).on_hover_text(tip(tr("เปลี่ยนภาษา", "Change language"))).clicked() {
                            set_lang(!en());
                        }
                        ui.add_space(4.0);
                        if running > 0 {
                            ui.label(t(trf!("ทำงานอยู่ {} จาก {}", "{} of {} running", running, self.avds.len()), 13.0, INK_2));
                            status_dot(ui, LIVE, true);
                        }
                    });
                });
            });
    }

    fn create(&mut self, ui: &mut egui::Ui, creating: bool) {
        let err = name_error(&self.new_cfg.name, &self.avds);
        let mut submit = false;
        let mut cancel = false;
        card_frame().show(ui, |ui| {
            ui.set_width(420.0);
            ui.label(h(tr("เพิ่มเครื่อง", "New device"), 18.0, INK));
            ui.add_space(2.0);
            ui.label(t(tr("Android 15 พร้อม Google Play", "Android 15 with Google Play"), 13.0, INK_2));
            ui.add_space(18.0);

            ui.label(t(tr("ชื่อเครื่อง", "Device name"), 13.0, INK_2));
            let resp = ui.add_enabled(!creating, egui::TextEdit::singleline(&mut self.new_cfg.name).desired_width(f32::INFINITY));
            if let Some(e) = err {
                ui.label(t(e, 12.0, DANGER));
            }
            if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                submit = true;
            }
            ui.add_space(14.0);
            ui.add_enabled_ui(!creating, |ui| spec_fields(ui, &mut self.new_cfg, "nx_create"));
            ui.add_space(22.0);

            ui.horizontal(|ui| {
                let label = if creating { tr("กำลังสร้าง…", "Creating…") } else { tr("สร้างเครื่อง", "Create device") };
                if button(ui, label, None, Kind::Primary, !creating && err.is_none()).clicked() {
                    submit = true;
                }
                if !creating && button(ui, tr("ยกเลิก", "Cancel"), None, Kind::Ghost, true).clicked() {
                    cancel = true;
                }
            });
        });

        if submit && !creating && err.is_none() {
            self.create_device(ui.ctx());
        } else if cancel {
            self.show_create = false;
        }
    }

    fn settings(&mut self, ui: &mut egui::Ui) {
        let Some(mut cfg) = self.edit_cfg.clone() else {
            return;
        };
        let (mut save, mut close) = (false, false);
        card_frame().show(ui, |ui| {
            ui.set_width(420.0);
            ui.label(h(trf!("ตั้งค่า {}", "{} settings", cfg.name), 18.0, INK));
            ui.add_space(2.0);
            ui.label(t(tr("มีผลเมื่อ Cold boot ครั้งถัดไป", "Applies on the next cold boot"), 13.0, INK_2));
            ui.add_space(18.0);
            spec_fields(ui, &mut cfg, "nx_settings");
            ui.add_space(22.0);
            ui.horizontal(|ui| {
                save = button(ui, tr("บันทึก", "Save"), None, Kind::Primary, true).clicked();
                close = button(ui, tr("ยกเลิก", "Cancel"), None, Kind::Ghost, true).clicked();
            });
        });

        if save {
            match adb::save_avd_config(&cfg) {
                Ok(()) => {
                    self.toast(tr("บันทึกแล้ว ใช้ Cold boot เพื่อให้สเปกใหม่มีผล", "Saved. Cold boot to apply the new specs"), false);
                    self.avds = adb::list_avds();
                    self.edit_cfg = None;
                }
                Err(e) => self.toast(e, true),
            }
        } else if close {
            self.edit_cfg = None;
        } else {
            self.edit_cfg = Some(cfg);
        }
    }
}

/// Defaults for a new device; refresh rate follows the host monitor.
fn new_device_cfg(count: usize) -> AvdConfig {
    let mut cfg = AvdConfig::default();
    cfg.name = format!("Device_{}", count + 1);
    cfg.refresh = win32_embed::host_refresh_rate();
    cfg
}

fn spec_fields(ui: &mut egui::Ui, cfg: &mut AvdConfig, id: &str) {
    egui::Grid::new(id).num_columns(2).spacing([20.0, 12.0]).show(ui, |ui| {
        ui.label(t("CPU", 13.0, INK_2));
        egui::ComboBox::from_id_salt((id, "cpu"))
            .width(220.0)
            .selected_text(format!("{} cores", cfg.cores))
            .show_ui(ui, |ui| {
                for c in [2, 4, 6, 8] {
                    ui.selectable_value(&mut cfg.cores, c, format!("{c} cores"));
                }
            });
        ui.end_row();

        ui.label(t("RAM", 13.0, INK_2));
        egui::ComboBox::from_id_salt((id, "ram"))
            .width(220.0)
            .selected_text(format!("{} GB", cfg.ram_mb / 1024))
            .show_ui(ui, |ui| {
                for r in [4096, 6144, 8192, 12288] {
                    ui.selectable_value(&mut cfg.ram_mb, r, format!("{} GB", r / 1024));
                }
            });
        ui.end_row();

        ui.label(t(tr("อัตรารีเฟรช", "Refresh rate"), 13.0, INK_2));
        egui::ComboBox::from_id_salt((id, "hz"))
            .width(220.0)
            .selected_text(format!("{} Hz", cfg.refresh))
            .show_ui(ui, |ui| {
                for r in [60, 75, 90, 120, 144, 165, 240] {
                    ui.selectable_value(&mut cfg.refresh, r, format!("{r} Hz"));
                }
            });
        ui.end_row();

        ui.label(t(tr("หน้าจอ", "Display"), 13.0, INK_2));
        egui::ComboBox::from_id_salt((id, "disp"))
            .width(220.0)
            .selected_text(format!("{} × {}, {} dpi", cfg.width, cfg.height, cfg.density))
            .show_ui(ui, |ui| {
                for (w, hh, d, l) in [
                    (1280, 720, 240, "1280 × 720, 240 dpi"),
                    (1280, 720, 192, tr("1280 × 720, 192 dpi (แท็บเล็ต)", "1280 × 720, 192 dpi (tablet)")),
                    (1600, 900, 240, "1600 × 900, 240 dpi"),
                    (1920, 1080, 320, "1920 × 1080, 320 dpi"),
                ] {
                    let sel = cfg.width == w && cfg.height == hh && cfg.density == d;
                    if ui.selectable_label(sel, l).clicked() {
                        cfg.width = w;
                        cfg.height = hh;
                        cfg.density = d;
                    }
                }
            });
        ui.end_row();
    });
}

fn device_row(ui: &mut egui::Ui, avd: &AvdConfig, serial: Option<String>, window_open: bool) -> Option<RowAction> {
    let mut action = None;
    let running = serial.is_some();
    let opening = window_open && !running;
    egui::Frame::none()
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, LINE))
        .rounding(12.0)
        .inner_margin(egui::Margin::symmetric(18.0, 14.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                status_dot(ui, if running || opening { LIVE } else { INK_3 }, running);
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(h(&avd.name, 15.0, INK));
                        let state = if opening {
                            tr("กำลังเปิด", "Starting")
                        } else if running {
                            tr("ทำงานอยู่", "Running")
                        } else {
                            tr("ปิดอยู่", "Off")
                        };
                        ui.label(t(state, 12.5, if running || opening { LIVE } else { INK_3 }));
                    });
                    ui.label(t(
                        format!(
                            "Android 15   {} cores   {} GB RAM   {} × {}, {} dpi   {} Hz",
                            avd.cores,
                            avd.ram_mb / 1024,
                            avd.width,
                            avd.height,
                            avd.density,
                            avd.refresh
                        ),
                        12.5,
                        INK_2,
                    ));
                });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if running || opening {
                        if button(ui, tr("เปิดหน้าจอ", "Open"), Some(Icon::Play), Kind::Primary, true).clicked() {
                            action = Some(RowAction::Show(avd.name.clone()));
                        }
                        if let Some(s) = serial {
                            if button(ui, "", Some(Icon::Stop), Kind::Ghost, true)
                                .on_hover_text(tip(tr("ปิดเครื่อง (บันทึกสถานะไว้เปิดเร็วครั้งหน้า)", "Shut down (saves state for a fast next boot)")))
                                .clicked()
                            {
                                action = Some(RowAction::Stop(avd.name.clone(), s));
                            }
                        }
                    } else {
                        if button(ui, tr("เริ่ม", "Start"), Some(Icon::Play), Kind::Primary, true).clicked() {
                            action = Some(RowAction::Start(avd.name.clone(), false));
                        }
                        if button(ui, "Cold boot", None, Kind::Ghost, true)
                            .on_hover_text(tip(tr("เริ่มใหม่แบบล้างสถานะ ใช้หลังเปลี่ยนสเปก", "Fresh restart. Use after changing specs")))
                            .clicked()
                        {
                            action = Some(RowAction::Start(avd.name.clone(), true));
                        }
                    }
                    if button(ui, "", Some(Icon::Settings), Kind::Ghost, true).on_hover_text(tip(tr("ตั้งค่าเครื่อง", "Device settings"))).clicked() {
                        action = Some(RowAction::Edit(avd.clone()));
                    }
                });
            });
        });
    action
}

pub fn run() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        vsync: false,
        viewport: egui::ViewportBuilder::default()
            .with_title("NexusDroid")
            .with_icon(Arc::new(window_icon()))
            .with_inner_size([880.0, 560.0])
            .with_min_inner_size([640.0, 400.0]),
        ..Default::default()
    };
    eframe::run_native(
        "NexusDroid",
        options,
        Box::new(|cc| {
            setup_theme(&cc.egui_ctx);
            Ok(Box::new(Dashboard::new(&cc.egui_ctx)))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_validation() {
        let existing = vec![AvdConfig::default()];
        assert!(name_error("", &existing).is_some());
        assert!(name_error("bad name", &existing).is_some());
        assert!(name_error("aosp_15_play", &existing).is_some());
        assert!(name_error("Device_2", &existing).is_none());
    }
}
