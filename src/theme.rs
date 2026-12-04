use crate::icons::{draw_icon, Icon};
use eframe::egui::{self, pos2, text::LayoutJob, vec2, Color32, FontFamily, FontId, Sense, Stroke, TextFormat};
use std::fs;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard};

// Dashboard chrome (light)
pub const PAPER: Color32 = Color32::from_rgb(244, 245, 247);
pub const CARD: Color32 = Color32::from_rgb(255, 255, 255);
pub const LINE: Color32 = Color32::from_rgb(226, 229, 234);
pub const INK: Color32 = Color32::from_rgb(22, 25, 31);
pub const INK_2: Color32 = Color32::from_rgb(84, 92, 104);
pub const INK_3: Color32 = Color32::from_rgb(150, 156, 166);
// Player chrome (dark, so the device screen is the brightest thing)
pub const NIGHT: Color32 = Color32::from_rgb(18, 20, 24);
pub const NIGHT_2: Color32 = Color32::from_rgb(30, 33, 39);
pub const NIGHT_3: Color32 = Color32::from_rgb(40, 44, 52);
pub const NIGHT_LINE: Color32 = Color32::from_rgb(42, 46, 54);
pub const NIGHT_TEXT: Color32 = Color32::from_rgb(228, 231, 236);
pub const NIGHT_MUTED: Color32 = Color32::from_rgb(150, 157, 168);
// Semantic
pub const ACCENT: Color32 = Color32::from_rgb(43, 105, 230);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(30, 86, 200);
pub const LIVE: Color32 = Color32::from_rgb(22, 163, 74);
pub const DANGER: Color32 = Color32::from_rgb(214, 44, 72);
pub const DANGER_SOFT: Color32 = Color32::from_rgb(255, 128, 146);

pub fn semi() -> FontFamily {
    FontFamily::Name("semi".into())
}

// ---------- app icon ----------

const APP_ICON_PNG: &[u8] = include_bytes!("../assets/app_icon.png");

fn decoded_app_icon() -> (Vec<u8>, u32, u32) {
    let img = image::load_from_memory(APP_ICON_PNG)
        .expect("valid app_icon.png")
        .into_rgba8();
    let (w, h) = img.dimensions();
    (img.into_raw(), w, h)
}

pub fn window_icon() -> egui::IconData {
    let (rgba, width, height) = decoded_app_icon();
    egui::IconData { rgba, width, height }
}

pub fn app_logo_texture(ctx: &egui::Context) -> egui::TextureHandle {
    let (rgba, w, h) = decoded_app_icon();
    let color_img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
    ctx.load_texture("nexusdroid_logo", color_img, egui::TextureOptions::LINEAR)
}

// ---------- language ----------

static ENGLISH: AtomicBool = AtomicBool::new(false);

fn lang_file() -> std::path::PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let dir = std::path::PathBuf::from(local).join("NexusDroid");
        let _ = fs::create_dir_all(&dir);
        return dir.join("lang.txt");
    }
    std::path::PathBuf::from("nexusdroid-lang.txt")
}

pub fn en() -> bool {
    ENGLISH.load(Relaxed)
}

/// Picks the UI string for the current language.
pub fn tr(th: &'static str, en_text: &'static str) -> &'static str {
    if en() {
        en_text
    } else {
        th
    }
}

/// Reads the saved language. Both the dashboard and player processes call this at start.
pub fn load_lang() {
    let saved = fs::read_to_string(lang_file()).unwrap_or_default();
    ENGLISH.store(saved.trim() == "en", Relaxed);
}

pub fn set_lang(english: bool) {
    ENGLISH.store(english, Relaxed);
    let _ = fs::write(lang_file(), if english { "en" } else { "th" });
}

// ---------- text ----------

const THAI_UPPER: [char; 7] = ['\u{0E31}', '\u{0E34}', '\u{0E35}', '\u{0E36}', '\u{0E37}', '\u{0E47}', '\u{0E4D}'];
const THAI_AM: char = '\u{0E33}';

fn is_thai_tone(c: char) -> bool {
    ('\u{0E48}'..='\u{0E4C}').contains(&c)
}

/// Byte ranges of tone marks that must be raised: egui has no text shaper, so a tone
/// mark after an upper vowel (เครื่อง, ที่, ตั้ง) or before ำ (น้ำ) lands on top of it.
fn raised_marks(text: &str) -> Vec<std::ops::Range<usize>> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut out = Vec::new();
    for (i, &(at, c)) in chars.iter().enumerate() {
        let after_upper = i > 0 && THAI_UPPER.contains(&chars[i - 1].1);
        let before_am = chars.get(i + 1).map_or(false, |&(_, n)| n == THAI_AM);
        if is_thai_tone(c) && (after_upper || before_am) {
            out.push(at..at + c.len_utf8());
        }
    }
    out
}

/// Text as a layout job where stacked Thai tone marks use a raised copy of the Thai
/// font (see `setup_theme`); everything else renders normally.
pub fn text_job(text: &str, size: f32, color: Color32, bold: bool) -> LayoutJob {
    let family = if bold { semi() } else { FontFamily::Proportional };
    let hi_family = FontFamily::Name(if bold { "thai_hi_b" } else { "thai_hi" }.into());
    let base = TextFormat::simple(FontId::new(size, family), color);
    let raised = TextFormat::simple(FontId::new(size, hi_family), color);
    let mut job = LayoutJob::default();
    let mut start = 0;
    for r in raised_marks(text) {
        job.append(&text[start..r.start], 0.0, base.clone());
        job.append(&text[r.clone()], 0.0, raised.clone());
        start = r.end;
    }
    job.append(&text[start..], 0.0, base);
    job
}

/// Semibold heading text.
pub fn h(text: impl AsRef<str>, size: f32, color: Color32) -> LayoutJob {
    text_job(text.as_ref(), size, color, true)
}

/// Regular body text.
pub fn t(text: impl AsRef<str>, size: f32, color: Color32) -> LayoutJob {
    text_job(text.as_ref(), size, color, false)
}

/// Tooltip text (light popup).
pub fn tip(text: &str) -> LayoutJob {
    text_job(text, 13.0, INK, false)
}

/// A panicked worker thread must not take the UI down with it.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Title the emulator gives its window: "Android Emulator - <avd>:<port>".
/// The trailing ':' keeps Device_1 from matching Device_10.
pub fn emu_title(name: &str) -> String {
    format!("Android Emulator - {name}:")
}

pub fn player_title(name: &str) -> String {
    format!("{name} - NexusDroid")
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Primary,
    Ghost,
}

pub fn button(ui: &mut egui::Ui, label: &str, icon: Option<Icon>, kind: Kind, enabled: bool) -> egui::Response {
    let (bg, bg_hover, fg, border) = match kind {
        Kind::Primary => (ACCENT, ACCENT_HOVER, Color32::WHITE, None),
        Kind::Ghost => (CARD, PAPER, INK, Some(LINE)),
    };
    let galley = ui.fonts(|f| f.layout_job(text_job(label, 13.0, fg, true)));
    let icon_only = label.is_empty();
    let icon_w = if icon.is_some() && !icon_only { 20.0 } else { 0.0 };
    let width = if icon_only { 34.0 } else { galley.size().x + icon_w + 28.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 34.0), if enabled { Sense::click() } else { Sense::hover() });

    if ui.is_rect_visible(rect) {
        let fill = if !enabled {
            bg.gamma_multiply(0.55)
        } else if resp.hovered() {
            bg_hover
        } else {
            bg
        };
        let fgc = if enabled { fg } else { fg.gamma_multiply(0.75) };
        let p = ui.painter();
        p.rect(rect, 8.0, fill, border.map_or(Stroke::NONE, |c| Stroke::new(1.0_f32, c)));
        if resp.has_focus() {
            p.rect_stroke(rect.expand(2.0), 10.0, Stroke::new(2.0_f32, ACCENT));
        }
        if icon_only {
            if let Some(i) = icon {
                draw_icon(p, rect.center(), 15.0, i, fgc);
            }
        } else {
            let mut x = rect.min.x + 14.0;
            if let Some(i) = icon {
                draw_icon(p, pos2(x + 6.0, rect.center().y), 12.0, i, fgc);
                x += icon_w;
            }
            p.galley(pos2(x, rect.center().y - galley.size().y / 2.0), galley, fgc);
        }
    }
    resp
}

/// Flat icon button for the dark player chrome. `on` paints a pressed/toggled state.
pub fn dark_icon(ui: &mut egui::Ui, icon: Icon, size: f32, on: bool, tint: Option<Color32>) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    if ui.is_rect_visible(rect) {
        let bg = if resp.is_pointer_button_down_on() {
            NIGHT_3
        } else if resp.hovered() || on {
            NIGHT_2
        } else {
            Color32::TRANSPARENT
        };
        let p = ui.painter();
        p.rect_filled(rect, 8.0, bg);
        if resp.has_focus() {
            p.rect_stroke(rect, 8.0, Stroke::new(2.0_f32, ACCENT));
        }
        let fg = tint.unwrap_or(if resp.hovered() || on { NIGHT_TEXT } else { NIGHT_MUTED });
        draw_icon(p, rect.center(), 16.0, icon, fg);
    }
    resp
}

pub fn status_dot(ui: &mut egui::Ui, color: Color32, filled: bool) {
    let (rect, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
    if filled {
        ui.painter().circle_filled(rect.center(), 4.5, color);
    } else {
        ui.painter().circle_stroke(rect.center(), 4.0, Stroke::new(1.5_f32, color));
    }
}

pub fn card_frame() -> egui::Frame {
    egui::Frame::none()
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, LINE))
        .rounding(12.0)
        .inner_margin(egui::Margin::same(24.0))
}

pub fn paint_toast(ui: &egui::Ui, rect: egui::Rect, msg: &str, is_err: bool) {
    let galley = ui.fonts(|f| f.layout_job(text_job(msg, 13.0, Color32::WHITE, false)));
    let painter = ui.painter();
    let pad = vec2(16.0, 9.0);
    let center = pos2(rect.center().x, rect.bottom() - 32.0);
    let box_rect = egui::Rect::from_center_size(center, galley.size() + pad * 2.0);
    painter.rect_filled(box_rect, 8.0, if is_err { DANGER } else { INK });
    painter.galley(box_rect.min + pad, galley, Color32::WHITE);
}

pub fn setup_theme(ctx: &egui::Context) {
    // Latin: Inter (SIL OFL), embedded in the exe. Thai: Leelawadee UI from Windows,
    // plus a raised copy used only for stacked tone marks (see `text_job`).
    let mut fonts = egui::FontDefinitions::default();
    let builtin = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    fonts.font_data.insert("inter".into(), egui::FontData::from_static(include_bytes!("../assets/Inter-Regular.ttf")));
    fonts.font_data.insert("inter_sb".into(), egui::FontData::from_static(include_bytes!("../assets/Inter-SemiBold.ttf")));

    let raise = egui::FontTweak { y_offset_factor: -0.24, ..Default::default() };
    let mut regular = vec!["inter".to_string()];
    let mut bold = vec!["inter_sb".to_string()];
    let mut hi = Vec::new();
    let mut hi_b = Vec::new();
    for (key, path, is_bold) in [
        ("thai", r"C:\Windows\Fonts\LeelawUI.ttf", false),
        ("thai_b", r"C:\Windows\Fonts\LeelaUIb.ttf", true),
    ] {
        let Ok(bytes) = fs::read(path) else { continue };
        let hi_key = format!("{key}_hi");
        fonts.font_data.insert(hi_key.clone(), egui::FontData::from_owned(bytes.clone()).tweak(raise));
        fonts.font_data.insert(key.into(), egui::FontData::from_owned(bytes));
        if is_bold {
            bold.push(key.into());
            hi_b.push(hi_key);
        } else {
            regular.push(key.into());
            hi.push(hi_key);
        }
    }
    // Every family falls back to the regular faces and egui's built-ins, so all text resolves.
    let fallback: Vec<String> = regular.iter().cloned().chain(builtin).collect();
    let with_fallback = |first: Vec<String>| -> Vec<String> {
        let mut v = first;
        v.extend(fallback.iter().filter(|k| !v.contains(k)).cloned().collect::<Vec<_>>());
        v
    };
    let fams = [
        (FontFamily::Proportional, with_fallback(regular.clone())),
        (semi(), with_fallback(bold.clone())),
        (FontFamily::Name("thai_hi".into()), with_fallback(hi.iter().cloned().chain(regular.clone()).collect())),
        (
            FontFamily::Name("thai_hi_b".into()),
            with_fallback(hi_b.iter().chain(hi.iter()).cloned().chain(bold.clone()).collect()),
        ),
    ];
    for (family, list) in fams {
        fonts.families.insert(family, list);
    }
    ctx.set_fonts(fonts);

    let mut v = egui::Visuals::light();
    v.panel_fill = PAPER;
    v.window_fill = CARD;
    v.extreme_bg_color = CARD;
    v.selection.bg_fill = ACCENT;
    v.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
    v.hyperlink_color = ACCENT;
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.rounding = egui::Rounding::same(8.0);
    }
    v.widgets.inactive.weak_bg_fill = CARD;
    v.widgets.inactive.bg_fill = CARD;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, LINE);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, INK);
    v.widgets.hovered.weak_bg_fill = PAPER;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, INK_3);
    v.widgets.active.weak_bg_fill = PAPER;
    v.widgets.open.weak_bg_fill = PAPER;
    ctx.set_visuals(v);

    ctx.style_mut(|s| {
        s.spacing.item_spacing = vec2(8.0, 6.0);
        s.spacing.button_padding = vec2(10.0, 6.0);
        s.spacing.interact_size.y = 32.0;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raises_only_stacked_tone_marks() {
        let marks = |s: &str| raised_marks(s).into_iter().map(|r| s[r].to_string()).collect::<Vec<_>>();
        assert_eq!(marks("เครื่อง"), ["\u{0E48}"]); // ่ after ื
        assert_eq!(marks("น้ำ"), ["\u{0E49}"]); // ้ before ำ
        assert!(marks("ผู้ใช้").is_empty()); // tone without an upper vowel stays put
        assert!(marks("Device").is_empty());
    }

    #[test]
    fn emu_title_does_not_prefix_match() {
        assert!(!"Android Emulator - Device_10:5556".contains(&emu_title("Device_1")));
        assert!("Android Emulator - Device_1:5554".contains(&emu_title("Device_1")));
    }
}
