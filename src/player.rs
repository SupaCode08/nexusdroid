//! One window per running device. The emulator's native window is embedded
//! into the central area; tabs and the tool sidebar are drawn by egui.

use crate::adb::{self, AppTab, AvdConfig};
use crate::icons::{draw_icon, Icon};
use crate::theme::*;
use crate::win32_embed::{self, KeyEdge};
use eframe::egui::{self, pos2, vec2, Color32, Sense};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::collections::HashSet;
use std::path::PathBuf;
use std::process::Child;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU8, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::HWND;

const VK_F11: i32 = 0x7A;
const VK_ESCAPE: i32 = 0x1B;
const KEY_F11: u8 = 1;
const KEY_ESC: u8 = 2;
const TOAST_FOR: Duration = Duration::from_secs(4);
const TAB_BAR_H: f32 = 42.0;

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Booting,
    Ready,
    Failed,
}

struct State {
    phase: Phase,
    progress: f32,
    status: String,
    serial: Option<String>,
    toast: Option<(String, bool, Instant)>,
    tabs: Vec<AppTab>,
    active_pkg: Option<String>,
    closed_pkgs: HashSet<String>,
    gone: bool,
    emu_child: Option<Child>,
    recorder: Option<Child>,
    boot_id: u32,
}

/// Lock-free flags shared with the background threads.
#[derive(Default)]
struct Signals {
    hwnd: AtomicIsize,
    keys: AtomicU8,
    embedded: AtomicBool,
    poll_now: AtomicBool,
}

pub struct Player {
    cfg: AvdConfig,
    st: Arc<Mutex<State>>,
    sig: Arc<Signals>,
    ctx: egui::Context,
    app_hwnd: Option<HWND>,
    emu_hwnd: Option<HWND>,
    ready_since: Option<Instant>,
    boot_started: Instant,
    fullscreen: bool,
    sidebar: bool,
    rotated: bool,
    last_rect: (i32, i32, i32, i32),
    last_visible: bool,
    reapply_frames: u8,
    hint: Option<&'static str>,
}

impl Player {
    fn new(ctx: &egui::Context, cfg: AvdConfig, cold: bool) -> Self {
        let st = Arc::new(Mutex::new(State {
            phase: Phase::Booting,
            progress: 0.0,
            status: String::new(),
            serial: None,
            toast: None,
            tabs: Vec::new(),
            active_pkg: None,
            closed_pkgs: HashSet::new(),
            gone: false,
            emu_child: None,
            recorder: None,
            boot_id: 0,
        }));
        let sig = Arc::new(Signals::default());
        spawn_key_thread(ctx.clone(), Arc::clone(&sig));
        spawn_worker(ctx.clone(), Arc::clone(&st), Arc::clone(&sig), cfg.name.clone());

        let mut p = Self {
            cfg,
            st,
            sig,
            ctx: ctx.clone(),
            app_hwnd: None,
            emu_hwnd: None,
            ready_since: None,
            boot_started: Instant::now(),
            fullscreen: false,
            sidebar: false,
            rotated: false,
            last_rect: (0, 0, 0, 0),
            last_visible: false,
            reapply_frames: 0,
            hint: None,
        };
        p.spawn_boot(cold, None);
        p
    }

    fn toast(&self, msg: impl Into<String>, err: bool) {
        lock(&self.st).toast = Some((msg.into(), err, Instant::now()));
    }

    fn spawn_boot(&mut self, cold: bool, kill_first: Option<String>) {
        if let Some(child) = self.emu_hwnd.take() {
            win32_embed::detach_window(child);
        }
        self.sig.embedded.store(false, Relaxed);
        self.last_visible = false;
        self.ready_since = None;
        self.rotated = false;
        self.boot_started = Instant::now();

        let id = {
            let mut s = lock(&self.st);
            s.boot_id += 1;
            s.phase = Phase::Booting;
            s.progress = 0.05;
            s.status = if cold { "Cold boot…" } else { tr("กำลังเปิดเครื่อง…", "Starting…") }.to_string();
            s.serial = None;
            s.tabs.clear();
            s.boot_id
        };
        let (st, ctx, cfg) = (Arc::clone(&self.st), self.ctx.clone(), self.cfg.clone());
        thread::spawn(move || boot(st, ctx, cfg, cold, kill_first, id));
    }

    fn run_action(&self, done: &'static str, f: impl FnOnce(String) -> Result<String, String> + Send + 'static) {
        let Some(serial) = lock(&self.st).serial.clone() else {
            self.toast(tr("เครื่องยังไม่พร้อม", "The device isn't ready yet"), true);
            return;
        };
        let (st, sig, ctx) = (Arc::clone(&self.st), Arc::clone(&self.sig), self.ctx.clone());
        thread::spawn(move || {
            let res = f(serial);
            {
                let mut s = lock(&st);
                match res {
                    Ok(m) if !m.is_empty() => s.toast = Some((m, false, Instant::now())),
                    Ok(_) if !done.is_empty() => s.toast = Some((done.to_string(), false, Instant::now())),
                    Ok(_) => {}
                    Err(e) => s.toast = Some((e, true, Instant::now())),
                }
            }
            sig.poll_now.store(true, Relaxed);
            ctx.request_repaint();
        });
    }

    fn open_tab(&self, pkg: &str) {
        {
            let mut s = lock(&self.st);
            s.closed_pkgs.remove(pkg);
            s.active_pkg = Some(pkg.to_string());
        }
        let pkg = pkg.to_string();
        self.run_action("", move |s| adb::open_app(&s, &pkg));
    }

    fn close_tab(&self, pkg: &str) {
        {
            let mut s = lock(&self.st);
            s.closed_pkgs.insert(pkg.to_string());
            s.tabs.retain(|t| t.pkg != pkg);
            if s.active_pkg.as_deref() == Some(pkg) {
                s.active_pkg = None;
            }
        }
        let pkg = pkg.to_string();
        self.run_action("", move |s| adb::close_app(&s, &pkg));
    }

    /// Home key directly opens NexusHome (all apps on Home).
    fn go_home(&self) {
        lock(&self.st).active_pkg = None;
        self.run_action("", |s| adb::send_key(&s, "KEYCODE_HOME"));
    }

    fn install(&self, path: PathBuf) {
        self.toast(tr("กำลังติดตั้ง APK…", "Installing APK…"), false);
        let p = path.to_string_lossy().to_string();
        self.run_action("", move |s| adb::install_apk(&s, &p));
    }

    fn pick_and_install(&self) {
        let Some(serial) = lock(&self.st).serial.clone() else {
            self.toast(tr("เครื่องยังไม่พร้อม", "The device isn't ready yet"), true);
            return;
        };
        let (st, ctx) = (Arc::clone(&self.st), self.ctx.clone());
        thread::spawn(move || {
            let Some(path) = rfd::FileDialog::new().add_filter("Android app", &["apk"]).pick_file() else {
                return;
            };
            lock(&st).toast = Some((tr("กำลังติดตั้ง APK…", "Installing APK…").into(), false, Instant::now()));
            ctx.request_repaint();
            let res = adb::install_apk(&serial, &path.to_string_lossy());
            lock(&st).toast = Some(match res {
                Ok(m) => (m, false, Instant::now()),
                Err(e) => (e, true, Instant::now()),
            });
            ctx.request_repaint();
        });
    }

    fn toggle_recording(&self) {
        let Some(serial) = lock(&self.st).serial.clone() else {
            self.toast(tr("เครื่องยังไม่พร้อม", "The device isn't ready yet"), true);
            return;
        };
        let running = lock(&self.st).recorder.take();
        match running {
            Some(child) => {
                self.toast(tr("กำลังบันทึกวิดีโอ…", "Saving video…"), false);
                let (st, ctx) = (Arc::clone(&self.st), self.ctx.clone());
                thread::spawn(move || {
                    let res = adb::stop_recording(&serial, child);
                    lock(&st).toast = Some(match res {
                        Ok(m) => (m, false, Instant::now()),
                        Err(e) => (e, true, Instant::now()),
                    });
                    ctx.request_repaint();
                });
            }
            None => match adb::start_recording(&serial) {
                Ok(child) => {
                    let mut s = lock(&self.st);
                    s.recorder = Some(child);
                    s.toast = Some((tr("กำลังอัดหน้าจอ กดปุ่มเดิมเพื่อหยุด (สูงสุด 3 นาที)", "Recording. Press the same button to stop (max 3 min)").into(), false, Instant::now()));
                }
                Err(e) => self.toast(e, true),
            },
        }
    }

    fn set_fullscreen(&mut self, ctx: &egui::Context, on: bool) {
        if self.fullscreen != on {
            self.fullscreen = on;
            self.reapply_frames = 10;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(on));
        }
    }

    fn capture_hwnd(&mut self, frame: &eframe::Frame) {
        if self.app_hwnd.is_some() {
            return;
        }
        if let Ok(handle) = frame.window_handle() {
            if let RawWindowHandle::Win32(w) = handle.as_raw() {
                let hwnd = w.hwnd.get() as HWND;
                self.app_hwnd = Some(hwnd);
                self.sig.hwnd.store(hwnd as isize, Relaxed);
            }
        }
    }

    fn embed_when_ready(&mut self) {
        let Some(parent) = self.app_hwnd else {
            return;
        };
        self.ready_since.get_or_insert_with(Instant::now);
        if self.emu_hwnd.is_none() {
            if let Some(found) = win32_embed::find_window_by_title_contains(&emu_title(&self.cfg.name)) {
                win32_embed::embed_window(found, parent);
                self.emu_hwnd = Some(found);
                self.reapply_frames = 15;
                self.sig.embedded.store(true, Relaxed);
            }
        }
    }
}

/// Boots (or attaches to) the emulator, reporting progress into `State`.
fn boot(st: Arc<Mutex<State>>, ctx: egui::Context, cfg: AvdConfig, cold: bool, kill_first: Option<String>, id: u32) {
    let update = |f: &dyn Fn(&mut State)| {
        let mut s = lock(&st);
        if s.boot_id == id {
            f(&mut s);
        }
        drop(s);
        ctx.request_repaint();
    };

    let mut kill = kill_first;
    if kill.is_none() {
        if let Some(serial) = adb::find_running_serial_for(&cfg.name) {
            if win32_embed::find_window_by_title_contains(&emu_title(&cfg.name)).is_some() {
                // Already running with a window we can take over.
                update(&|s| {
                    s.serial = Some(serial.clone());
                    s.phase = Phase::Ready;
                    s.progress = 1.0;
                });
                return;
            }
            kill = Some(serial); // running headless: restart so there is a window to embed
        }
    }
    if let Some(serial) = kill {
        let _ = adb::stop_emulator(&serial);
        thread::sleep(Duration::from_millis(1000));
    }

    match adb::launch_emulator(&cfg, cold) {
        Ok(child) => lock(&st).emu_child = Some(child),
        Err(e) => {
            update(&|s| {
                s.phase = Phase::Failed;
                s.status = e.clone();
            });
            return;
        }
    }

    for i in 0..240 {
        thread::sleep(Duration::from_millis(450));
        if lock(&st).boot_id != id {
            return;
        }
        if let Some(serial) = adb::find_running_serial_for(&cfg.name) {
            update(&|s| {
                s.serial = Some(serial.clone());
                if s.progress < 0.72 {
                    s.progress = 0.72;
                    s.status = tr("กำลังโหลด Android…", "Loading Android…").to_string();
                }
            });
            if adb::is_boot_completed(&serial) {
                // Show Android immediately; run debloat/optimize in the background so loading ends faster.
                let s_bg = serial.clone();
                let refresh = cfg.refresh;
                thread::spawn(move || {
                    let _ = adb::optimize(&s_bg, refresh);
                });
                update(&|s| {
                    s.phase = Phase::Ready;
                    s.progress = 1.0;
                });
                return;
            }
        } else {
            let target = (0.08 + i as f32 * 0.018).min(0.68);
            update(&|s| s.progress = s.progress.max(target));
        }
    }
    update(&|s| {
        s.phase = Phase::Failed;
        s.status = tr("เครื่องไม่ตอบสนอง", "The device isn't responding").to_string();
    });
}

/// F11 / Esc via GetAsyncKeyState: the embedded emulator (another process) owns
/// keyboard focus, so egui never sees these keys. Wakes the UI only on a press.
fn spawn_key_thread(ctx: egui::Context, sig: Arc<Signals>) {
    thread::spawn(move || {
        let mut f11 = KeyEdge::new(VK_F11);
        let mut esc = KeyEdge::new(VK_ESCAPE);
        loop {
            thread::sleep(Duration::from_millis(40));
            let h = sig.hwnd.load(Relaxed);
            let fg = h != 0 && win32_embed::is_foreground(h as HWND);
            let mut k = 0;
            if f11.poll(fg) {
                k |= KEY_F11;
            }
            if esc.poll(fg) {
                k |= KEY_ESC;
            }
            if k != 0 {
                sig.keys.fetch_or(k, Relaxed);
                ctx.request_repaint();
            }
        }
    });
}

/// Keeps the emulator's own Qt windows hidden and refreshes the app tabs.
fn spawn_worker(ctx: egui::Context, st: Arc<Mutex<State>>, sig: Arc<Signals>, name: String) {
    thread::spawn(move || {
        let title = emu_title(&name);
        let mut tick: u32 = 0;
        let mut fails = 0;
        loop {
            let (phase, serial, gone) = {
                let s = lock(&st);
                (s.phase, s.serial.clone(), s.gone)
            };
            if gone {
                return;
            }
            let embedded = sig.embedded.load(Relaxed);
            // Poll at 60Hz (16ms) while booting/unembedded so the black Qt window never flashes on screen.
            let sleep_ms = if phase == Phase::Booting || !embedded { 16 } else { 250 };
            thread::sleep(Duration::from_millis(sleep_ms));
            tick = tick.wrapping_add(1);

            if phase != Phase::Failed && (!embedded || tick % 8 == 0) {
                win32_embed::hide_qt_toolbar_by_title();
                if let Some(emu) = win32_embed::find_window_by_title_contains(&title) {
                    win32_embed::hide_emulator_windows(emu, phase == Phase::Booting);
                }
            }

            let h = sig.hwnd.load(Relaxed);
            let minimized = h != 0 && win32_embed::is_minimized(h as HWND);
            let due = tick % 8 == 0 || sig.poll_now.swap(false, Relaxed);
            let (Phase::Ready, Some(serial), false, true) = (phase, serial, minimized, due) else {
                continue;
            };
            match adb::app_tabs(&serial) {
                Ok((mut tabs, active)) => {
                    fails = 0;
                    let mut s = lock(&st);
                    if let Some(ref act) = active {
                        s.closed_pkgs.remove(act);
                    }
                    tabs.retain(|t| !s.closed_pkgs.contains(&t.pkg));
                    if s.tabs != tabs || s.active_pkg != active {
                        s.tabs = tabs;
                        s.active_pkg = active;
                        drop(s);
                        ctx.request_repaint();
                    }
                }
                Err(_) => {
                    fails += 1;
                    if fails >= 3 && adb::run_adb(&["-s", &serial, "get-state"]).is_err() {
                        lock(&st).gone = true; // stopped from the dashboard or crashed
                        ctx.request_repaint();
                        return;
                    }
                }
            }
        }
    });
}

impl eframe::App for Player {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.capture_hwnd(frame);

        let keys = self.sig.keys.swap(0, Relaxed);
        if keys & KEY_F11 != 0 {
            self.set_fullscreen(ctx, !self.fullscreen);
        } else if keys & KEY_ESC != 0 && lock(&self.st).serial.is_some() {
            // Esc = Android Back (F11 leaves full screen).
            self.run_action("", |s| adb::send_key(&s, "KEYCODE_BACK"));
        }

        let (phase, progress, status, serial, toast, tabs, active, gone, recording) = {
            let mut s = lock(&self.st);
            if s.toast.as_ref().map_or(false, |(_, _, at)| at.elapsed() > TOAST_FOR) {
                s.toast = None;
            }
            if let Some((_, _, at)) = &s.toast {
                ctx.request_repaint_after(TOAST_FOR.saturating_sub(at.elapsed()));
            }
            (
                s.phase,
                s.progress,
                s.status.clone(),
                s.serial.clone(),
                s.toast.as_ref().map(|(m, e, _)| (m.clone(), *e)),
                s.tabs.clone(),
                s.active_pkg.clone(),
                s.gone,
                s.recorder.is_some(),
            )
        };

        // Emulator stopped elsewhere, or its window died: this window has nothing left to show.
        let window_died = self.emu_hwnd.map_or(false, |c| !win32_embed::is_valid_hwnd(c));
        if gone || window_died {
            self.emu_hwnd = None;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if phase == Phase::Ready {
            self.embed_when_ready();
        }

        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        for path in dropped {
            if path.extension().map_or(false, |e| e.eq_ignore_ascii_case("apk")) {
                self.install(path);
            } else {
                self.toast(tr("ลากมาวางได้เฉพาะไฟล์ .apk", "Only .apk files can be dropped here"), true);
            }
        }

        let hint = self.hint.take();
        if !self.fullscreen {
            self.tab_bar(ctx, phase, &tabs, active.as_deref(), toast, hint);
            if self.sidebar {
                self.side_bar(ctx, recording);
            }
        }

        let embedded = self.emu_hwnd.is_some();
        let (mut dw, mut dh) = (self.cfg.width.max(1) as f32, self.cfg.height.max(1) as f32);
        if self.rotated {
            std::mem::swap(&mut dw, &mut dh);
        }
        let mut screen = egui::Rect::NOTHING;
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(NIGHT))
            .show(ctx, |ui| {
                let area = ui.max_rect();
                // Fit to the device's aspect ratio: no letterbox inside the emulator window.
                let scale = (area.width() / dw).min(area.height() / dh);
                screen = egui::Rect::from_center_size(area.center(), vec2(dw * scale, dh * scale));
                if !(phase == Phase::Ready && embedded) {
                    self.loading(ui, area, phase, progress, &status, serial);
                }
            });

        if let Some(child) = self.emu_hwnd {
            let visible = phase == Phase::Ready;
            let ppp = ctx.pixels_per_point();
            let rect = (
                (screen.min.x * ppp).round() as i32,
                (screen.min.y * ppp).round() as i32,
                (screen.width() * ppp).round() as i32,
                (screen.height() * ppp).round() as i32,
            );
            let drifted = visible
                && self.app_hwnd.map_or(false, |p| !win32_embed::is_child_aligned(child, p, rect.0, rect.1, rect.2, rect.3));
            if rect != self.last_rect || visible != self.last_visible || self.reapply_frames > 0 || drifted {
                win32_embed::position_embedded(child, rect.0, rect.1, rect.2, rect.3, visible);
                self.last_rect = rect;
                self.last_visible = visible;
                self.reapply_frames = self.reapply_frames.saturating_sub(1);
            }
        }

        // Idle = no repaint at all; background threads wake us when something changes.
        if self.reapply_frames > 0 {
            ctx.request_repaint_after(Duration::from_millis(30));
        } else if phase == Phase::Ready && !embedded {
            ctx.request_repaint_after(Duration::from_millis(150));
        } else if phase == Phase::Booting {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(child) = self.emu_hwnd.take() {
            win32_embed::detach_window(child);
        }
        let (serial, recorder, emu_child) = {
            let mut s = lock(&self.st);
            (s.serial.clone(), s.recorder.take(), s.emu_child.take())
        };
        if let Some(mut r) = recorder {
            let _ = r.kill();
        }
        // Closing the window shuts the device down (state is saved for a fast next boot).
        match serial.or_else(|| adb::find_running_serial_for(&self.cfg.name)) {
            Some(s) => {
                let _ = adb::stop_emulator(&s);
            }
            None => {
                if let Some(mut c) = emu_child {
                    let _ = c.kill();
                }
            }
        }
    }
}

// ---------- chrome ----------

/// A browser-style tab. Returns (activate, close).
fn tab(ui: &mut egui::Ui, label: &str, icon: Option<Icon>, active: bool, closable: bool, width: f32) -> (bool, bool) {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 32.0), Sense::click());
    let close_rect = egui::Rect::from_center_size(pos2(rect.max.x - 15.0, rect.center().y), vec2(20.0, 20.0));
    let pointer = resp.interact_pointer_pos().or(resp.hover_pos());
    let on_close = closable && pointer.map_or(false, |p| close_rect.contains(p));

    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let bg = if active {
            NIGHT_3
        } else if resp.hovered() {
            NIGHT_2
        } else {
            Color32::TRANSPARENT
        };
        p.rect_filled(rect, 8.0, bg);
        if active {
            let bar = egui::Rect::from_min_max(pos2(rect.min.x + 12.0, rect.max.y - 2.0), pos2(rect.max.x - 12.0, rect.max.y));
            p.rect_filled(bar, 1.0, ACCENT);
        }
        if resp.has_focus() {
            p.rect_stroke(rect, 8.0, egui::Stroke::new(2.0_f32, ACCENT));
        }
        let fg = if active { NIGHT_TEXT } else { NIGHT_MUTED };
        let mut x = rect.min.x + 12.0;
        if let Some(i) = icon {
            draw_icon(p, pos2(x + 7.0, rect.center().y), 14.0, i, fg);
            x += 22.0;
        }
        let right = if closable { close_rect.min.x - 2.0 } else { rect.max.x - 10.0 };
        let mut job = text_job(label, 13.0, fg, false);
        job.wrap = egui::text::TextWrapping::truncate_at_width((right - x).max(8.0));
        let galley = ui.fonts(|f| f.layout_job(job));
        p.galley(pos2(x, rect.center().y - galley.size().y / 2.0), galley, fg);

        if closable && (resp.hovered() || active) {
            if on_close {
                p.rect_filled(close_rect, 6.0, NIGHT_LINE);
            }
            draw_icon(p, close_rect.center(), 12.0, Icon::Close, if on_close { NIGHT_TEXT } else { NIGHT_MUTED });
        }
    }
    let close = closable && ((resp.clicked() && on_close) || resp.middle_clicked());
    (resp.clicked() && !close, close)
}

impl Player {
    fn tab_bar(
        &mut self,
        ctx: &egui::Context,
        phase: Phase,
        tabs: &[AppTab],
        active: Option<&str>,
        toast: Option<(String, bool)>,
        hint: Option<&'static str>,
    ) {
        egui::TopBottomPanel::top("nx_tabs")
            .resizable(false)
            .exact_height(TAB_BAR_H)
            .frame(
                egui::Frame::none()
                    .fill(NIGHT)
                    .stroke(egui::Stroke::new(1.0_f32, NIGHT_LINE))
                    .inner_margin(egui::Margin::symmetric(6.0, 0.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let fs = dark_icon(ui, Icon::Fullscreen, 32.0, false, None);
                        if fs.hovered() {
                            self.hint = Some(tr("เต็มจอ (กด F11 เพื่อออก)", "Full screen (F11 to exit)"));
                        }
                        if fs.clicked() {
                            self.set_fullscreen(ctx, true);
                        }
                        let sb = dark_icon(ui, Icon::Sidebar, 32.0, self.sidebar, None);
                        if sb.hovered() {
                            self.hint = Some(if self.sidebar { tr("ซ่อนแถบเครื่องมือ", "Hide toolbar") } else { tr("แสดงแถบเครื่องมือ", "Show toolbar") });
                        }
                        if sb.clicked() {
                            self.sidebar = !self.sidebar;
                            self.reapply_frames = 8;
                        }
                        // Messages live up here: anything drawn over the device would sit under the native window.
                        let msg = match (&toast, hint) {
                            (Some((m, err)), _) => Some(t(m, 12.5, if *err { DANGER_SOFT } else { NIGHT_TEXT })),
                            (None, Some(hh)) => Some(t(hh, 12.5, NIGHT_MUTED)),
                            _ => None,
                        };
                        if let Some(m) = msg {
                            ui.add_space(6.0);
                            ui.scope(|ui| {
                                ui.set_max_width(ui.available_width().min(300.0));
                                ui.add(egui::Label::new(m).truncate());
                            });
                        }

                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            if phase != Phase::Ready {
                                ui.add_space(8.0);
                                ui.label(h(&self.cfg.name, 13.5, NIGHT_TEXT));
                                return;
                            }
                            let n = tabs.len() as f32 + 1.0;
                            let w = ((ui.available_width() - n * 4.0) / n).clamp(72.0, 190.0);
                            if tab(ui, tr("หน้าหลัก", "Home"), Some(Icon::Home), active.is_none(), false, w).0 {
                                self.go_home();
                            }
                            for app in tabs {
                                let (open, close) = tab(ui, &app.label, None, active == Some(app.pkg.as_str()), true, w);
                                if close {
                                    self.close_tab(&app.pkg);
                                } else if open {
                                    self.open_tab(&app.pkg);
                                }
                            }
                        });
                    });
                });
            });
    }

    fn side_bar(&mut self, ctx: &egui::Context, recording: bool) {
        egui::SidePanel::right("nx_tools")
            .resizable(false)
            .exact_width(52.0)
            .frame(
                egui::Frame::none()
                    .fill(NIGHT)
                    .stroke(egui::Stroke::new(1.0_f32, NIGHT_LINE))
                    .inner_margin(egui::Margin::symmetric(7.0, 8.0)),
            )
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                let mut hovered: Option<&'static str> = None;
                let mut item = |ui: &mut egui::Ui, icon: Icon, label: &'static str, on: bool, tint: Option<Color32>| -> bool {
                    let r = dark_icon(ui, icon, 38.0, on, tint);
                    if r.hovered() {
                        hovered = Some(label);
                    }
                    r.clicked()
                };
                ui.vertical_centered(|ui| {
                    if item(ui, Icon::VolUp, tr("เพิ่มเสียง", "Volume up"), false, None) {
                        self.run_action("", |s| adb::send_key(&s, "KEYCODE_VOLUME_UP"));
                    }
                    if item(ui, Icon::VolDown, tr("ลดเสียง", "Volume down"), false, None) {
                        self.run_action("", |s| adb::send_key(&s, "KEYCODE_VOLUME_DOWN"));
                    }
                    if item(ui, Icon::Camera, tr("ถ่ายภาพหน้าจอ", "Screenshot"), false, None) {
                        self.run_action(tr("ถ่ายภาพหน้าจอแล้ว", "Screenshot saved"), |s| adb::take_screenshot(&s));
                    }
                    let rec_label = if recording { tr("หยุดอัดและบันทึกวิดีโอ", "Stop and save recording") } else { tr("อัดหน้าจอ", "Record screen") };
                    if item(ui, Icon::Record, rec_label, recording, recording.then_some(DANGER_SOFT)) {
                        self.toggle_recording();
                    }
                    if item(ui, Icon::Rotate, tr("หมุนหน้าจอ", "Rotate screen"), false, None) {
                        self.rotated = !self.rotated;
                        self.reapply_frames = 12;
                        self.run_action("", |s| adb::rotate(&s));
                    }
                    if item(ui, Icon::Install, tr("ติดตั้ง APK (ลากไฟล์มาวางที่แถบด้านบนก็ได้)", "Install APK (or drop the file on the top bar)"), false, None) {
                        self.pick_and_install();
                    }
                    if item(ui, Icon::Folder, tr("เปิดโฟลเดอร์ภาพและวิดีโอ", "Open screenshots and videos folder"), false, None) {
                        adb::open_media_folder();
                    }
                    ui.add_space(10.0);
                    if item(ui, Icon::Power, tr("ปิดเครื่อง", "Shut down"), false, Some(DANGER_SOFT)) {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }

                    ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                        if item(ui, Icon::Recents, tr("สลับแอป", "Recent apps"), false, None) {
                            self.run_action("", |s| adb::send_key(&s, "KEYCODE_APP_SWITCH"));
                        }
                        if item(ui, Icon::Home, tr("หน้าหลัก", "Home"), false, None) {
                            self.go_home();
                        }
                        if item(ui, Icon::Back, tr("ย้อนกลับ", "Back"), false, None) {
                            self.run_action("", |s| adb::send_key(&s, "KEYCODE_BACK"));
                        }
                    });
                });
                if hovered.is_some() {
                    self.hint = hovered;
                }
            });
    }

    fn loading(&mut self, ui: &mut egui::Ui, area: egui::Rect, phase: Phase, progress: f32, status: &str, serial: Option<String>) {
        let secs = self.boot_started.elapsed().as_secs();
        let window_missing = phase == Phase::Ready && self.ready_since.map_or(false, |t| t.elapsed() > Duration::from_secs(6));
        ui.vertical_centered(|ui| {
            ui.add_space(area.height() * 0.36);
            ui.label(h(&self.cfg.name, 20.0, NIGHT_TEXT));
            ui.add_space(14.0);

            if phase == Phase::Failed {
                ui.label(t(status, 13.0, DANGER_SOFT));
            } else {
                let (bar, _) = ui.allocate_exact_size(vec2(260.0, 4.0), Sense::hover());
                ui.painter().rect_filled(bar, 2.0, NIGHT_LINE);
                let mut fill = bar;
                fill.set_width(bar.width() * progress.clamp(0.0, 1.0));
                ui.painter().rect_filled(fill, 2.0, ACCENT);
                ui.add_space(12.0);
                ui.label(t(trf!("{status}  {secs} วินาที", "{status}  {secs}s"), 12.5, NIGHT_MUTED));
            }

            if phase == Phase::Failed || window_missing {
                ui.add_space(16.0);
                if window_missing {
                    ui.label(t(tr("ไม่พบหน้าจอของเครื่อง", "Can't find the device screen"), 13.0, NIGHT_TEXT));
                    ui.add_space(8.0);
                }
                if button(ui, tr("เปิดเครื่องใหม่", "Restart device"), None, Kind::Primary, true).clicked() {
                    self.spawn_boot(false, serial);
                }
            }
        });
    }
}

pub fn run(name: String, cold: bool) -> eframe::Result<()> {
    let title = player_title(&name);
    if let Some(existing) = win32_embed::find_window_by_title(&title) {
        win32_embed::focus_window(existing);
        return Ok(());
    }
    let Some(cfg) = adb::list_avds().into_iter().find(|a| a.name == name) else {
        return Ok(());
    };

    let (w, hgt) = (cfg.width.max(1) as f32, cfg.height.max(1) as f32);
    let size = if w >= hgt {
        [1100.0, 1100.0 * hgt / w + TAB_BAR_H]
    } else {
        [(820.0 - TAB_BAR_H) * w / hgt, 820.0]
    };
    let options = eframe::NativeOptions {
        vsync: false,
        viewport: egui::ViewportBuilder::default()
            .with_title(&title)
            .with_icon(Arc::new(window_icon()))
            .with_inner_size(size)
            .with_min_inner_size([480.0, 320.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native(
        &title,
        options,
        Box::new(move |cc| {
            setup_theme(&cc.egui_ctx);
            Ok(Box::new(Player::new(&cc.egui_ctx, cfg, cold)))
        }),
    )
}
