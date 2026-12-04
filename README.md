# NexusDroid (`AOSP-Play`)

**Open-source, ad-free native Rust Android 15 emulator manager & player for Windows.**  
Built on top of Google's official AOSP Android Emulator (WHPX + Host GPU Vulkan/GLAsyncSwap) with a clean MuMu-style desktop interface, Fast Boot snapshots, Thai/English UI, and the ultra-lightweight **NexusHome** launcher (~12 KB).

---

## Features / จุดเด่น
- **100% Open Source & Ad-Free** — No ads, no bloatware, no telemetry, no local HTTP server or browser wrapper.
- **Native Rust Desktop App (~4.5 MB)** — Built with `eframe`/`egui` + Win32 API (`SetParent` + `ShowWindowAsync`), embeds the GPU-accelerated Android screen cleanly and hides the emulator's floating Qt toolbar.
- **Fast Boot & Low Overhead** — `FastSnapshotV1,Vulkan,GLAsyncSwap`, disables unused virtual hardware (GPS, GSM modem, SD card, extra sensors), and runs safe user-0 app debloating + `cached_apps_freezer`.
- **Multi-Instance Manager** — Create/configure multiple Android 15 + Google Play devices (CPU cores, RAM, resolution, DPI, refresh rate 60–144 Hz, GPU renderer).
- **Player Toolbar & Fullscreen** — Open-app tabs, `F11` borderless fullscreen, rotate screen, volume, screenshot, screen recording (`.mp4`), drag/pick `.apk` installer, and TH/EN language toggle.
- **NexusHome (`nexus-home/`)** — Optional ~12 KB pure-app-grid Android Home Launcher (no widgets, no search bar, no app drawer — every installed app sits cleanly on the Home screen).

---

## Quick Install (Windows 10/11)

### Requirements
- Windows 10/11 (64-bit) with **Virtualization (VT-x / AMD-V)** and **Windows Hypervisor Platform (WHPX)** enabled
- **JDK 17+** (installed automatically via `winget` if missing)
- **Rust** (`cargo`) if building from source — or download `AOSP-Play.exe` from GitHub Releases

### 1-Step Setup
```powershell
git clone https://github.com/SupaCode08/nexusdroid.git
cd nexusdroid
powershell -ExecutionPolicy Bypass -File .\install.ps1
```
*(Optional: specify install drive with `-InstallDir D:\Android` or `-InstallDir C:\Android`)*

---

## Build from Source
```powershell
cargo test
cargo build --release
# Output: target\release\aosp-play.exe
```

### Build Optional `NexusHome.apk` (Pure App-Grid Launcher)
Source code is in [`nexus-home/`](nexus-home/):
- `nexus-home/AndroidManifest.xml`
- `nexus-home/src/com/nexusdroid/home/MainActivity.java`

---

## Keyboard Shortcuts (Player Window)
- **`F11`** — Toggle borderless Fullscreen
- **`Esc`** — Exit Fullscreen

## Environment Variables (Optional)
NexusDroid auto-detects paths in this order:
1. `ANDROID_HOME` / `ANDROID_SDK_ROOT` → falls back to `D:\Android\sdk` → `%LOCALAPPDATA%\Android\Sdk`
2. `ANDROID_AVD_HOME` → falls back to `D:\Android\avd` → `%USERPROFILE%\.android\avd`
3. `NEXUSDROID_MEDIA_DIR` → falls back to `<SDK parent>\screenshots`

---

## License
[MIT](LICENSE)
