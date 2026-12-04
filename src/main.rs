#![windows_subsystem = "windows"]

/// `format!` in the current UI language: `trf!("ไทย {x}", "English {x}", args...)`.
macro_rules! trf {
    ($th:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        if crate::theme::en() { format!($en $(, $arg)*) } else { format!($th $(, $arg)*) }
    };
}

mod adb;
mod dashboard;
mod icons;
mod player;
mod theme;
mod win32_embed;

/// `AOSP-Play.exe` opens the device dashboard.
/// `AOSP-Play.exe --player <avd> [--cold]` opens one device in its own window.
fn main() -> eframe::Result<()> {
    theme::load_lang();
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--player") {
        let name = args.get(i + 1).cloned().unwrap_or_default();
        let cold = args.iter().any(|a| a == "--cold");
        return player::run(name, cold);
    }
    dashboard::run()
}
