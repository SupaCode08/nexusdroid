use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};
use crate::theme::tr;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn sdk_dir() -> &'static Path {
    static SDK: OnceLock<PathBuf> = OnceLock::new();
    SDK.get_or_init(|| {
        for var in ["ANDROID_HOME", "ANDROID_SDK_ROOT"] {
            if let Ok(v) = env::var(var) {
                let p = PathBuf::from(v.trim());
                if !v.trim().is_empty() && p.exists() {
                    return p;
                }
            }
        }
        let d_sdk = PathBuf::from(r"D:\Android\sdk");
        if d_sdk.exists() {
            return d_sdk;
        }
        if let Ok(local) = env::var("LOCALAPPDATA") {
            return PathBuf::from(local).join("Android").join("Sdk");
        }
        d_sdk
    })
}

pub fn avd_dir() -> &'static Path {
    static AVD: OnceLock<PathBuf> = OnceLock::new();
    AVD.get_or_init(|| {
        if let Ok(v) = env::var("ANDROID_AVD_HOME") {
            let p = PathBuf::from(v.trim());
            if !v.trim().is_empty() {
                return p;
            }
        }
        let d_avd = PathBuf::from(r"D:\Android\avd");
        if d_avd.exists() {
            return d_avd;
        }
        if let Ok(home) = env::var("USERPROFILE") {
            return PathBuf::from(home).join(".android").join("avd");
        }
        d_avd
    })
}

pub fn screenshot_dir() -> &'static Path {
    static MEDIA: OnceLock<PathBuf> = OnceLock::new();
    MEDIA.get_or_init(|| {
        if let Ok(v) = env::var("NEXUSDROID_MEDIA_DIR") {
            let p = PathBuf::from(v.trim());
            if !v.trim().is_empty() {
                return p;
            }
        }
        if let Some(parent) = sdk_dir().parent() {
            return parent.join("screenshots");
        }
        PathBuf::from(r"D:\Android\screenshots")
    })
}

fn adb_bin() -> PathBuf {
    sdk_dir().join("platform-tools").join("adb.exe")
}

fn emu_bin() -> PathBuf {
    sdk_dir().join("emulator").join("emulator.exe")
}

fn avdmgr_bin() -> PathBuf {
    sdk_dir().join("cmdline-tools").join("latest").join("bin").join("avdmanager.bat")
}

#[derive(Clone, Debug)]
pub struct AvdConfig {
    pub name: String,
    pub cores: u32,
    pub ram_mb: u32,
    pub width: u32,
    pub height: u32,
    pub density: u32,
    pub gpu_mode: String,
    pub fast_boot: bool,
    pub refresh: u32,
}

impl Default for AvdConfig {
    fn default() -> Self {
        Self {
            name: "AOSP_15_Play".to_string(),
            cores: 4,
            ram_mb: 4096,
            width: 1280,
            height: 720,
            density: 240,
            gpu_mode: "host".to_string(),
            fast_boot: true,
            refresh: 60,
        }
    }
}

fn adb_cmd() -> Command {
    let mut cmd = Command::new(adb_bin());
    cmd.env("ANDROID_HOME", sdk_dir())
        .env("ANDROID_SDK_ROOT", sdk_dir())
        .env("ANDROID_AVD_HOME", avd_dir())
        .creation_flags(CREATE_NO_WINDOW);
    cmd
}

pub fn run_adb(args: &[&str]) -> Result<String, String> {
    let output = adb_cmd()
        .args(args)
        .output()
        .map_err(|e| format!("ADB exec error: {e}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if output.status.success() {
        Ok(stdout)
    } else {
        Err(if stderr.is_empty() { stdout } else { stderr })
    }
}

pub fn list_avds() -> Vec<AvdConfig> {
    let mut list = Vec::new();
    let Ok(entries) = fs::read_dir(avd_dir()) else {
        return list;
    };
    for entry in entries.flatten() {
        let fname = entry.file_name().to_string_lossy().to_string();
        if !fname.ends_with(".avd") {
            continue;
        }
        let name = fname.trim_end_matches(".avd").to_string();
        let cfg_path = entry.path().join("config.ini");
        list.push(load_avd_config(&name, &cfg_path));
    }
    list.sort_by(|a, b| a.name.cmp(&b.name));
    list
}

fn load_avd_config(name: &str, cfg_path: &Path) -> AvdConfig {
    let mut map = HashMap::new();
    if let Ok(content) = fs::read_to_string(cfg_path) {
        for line in content.lines() {
            if let Some((k, v)) = line.split_once('=') {
                map.insert(k.trim().to_string(), v.trim().to_string());
            }
        }
    }

    let ram_raw = map
        .get("hw.ramSize")
        .cloned()
        .unwrap_or_else(|| "8192M".to_string());
    let ram_mb = ram_raw
        .trim_end_matches(['M', 'm'])
        .parse::<u32>()
        .unwrap_or(8192);

    AvdConfig {
        name: name.to_string(),
        cores: map
            .get("hw.cpu.ncore")
            .and_then(|s| s.parse().ok())
            .unwrap_or(6),
        ram_mb,
        width: map
            .get("hw.lcd.width")
            .and_then(|s| s.parse().ok())
            .unwrap_or(1280),
        height: map
            .get("hw.lcd.height")
            .and_then(|s| s.parse().ok())
            .unwrap_or(720),
        density: map
            .get("hw.lcd.density")
            .and_then(|s| s.parse().ok())
            .unwrap_or(240),
        gpu_mode: map
            .get("hw.gpu.mode")
            .cloned()
            .unwrap_or_else(|| "host".to_string()),
        fast_boot: map
            .get("fastboot.forceFastBoot")
            .map(|v| v == "yes")
            .unwrap_or(true),
        refresh: map
            .get("hw.lcd.vsync")
            .and_then(|s| s.parse().ok())
            .unwrap_or(60),
    }
}

pub fn save_avd_config(cfg: &AvdConfig) -> Result<(), String> {
    let cfg_path = avd_dir()
        .join(format!("{}.avd", cfg.name))
        .join("config.ini");
    let content = fs::read_to_string(&cfg_path).unwrap_or_default();

    let mut overrides: HashMap<&str, String> = HashMap::new();
    overrides.insert("hw.cpu.ncore", cfg.cores.to_string());
    overrides.insert("hw.ramSize", format!("{}M", cfg.ram_mb));
    overrides.insert("vm.heapSize", "512M".to_string());
    overrides.insert("disk.dataPartition.size", "16G".to_string());
    overrides.insert("hw.lcd.width", cfg.width.to_string());
    overrides.insert("hw.lcd.height", cfg.height.to_string());
    overrides.insert("hw.lcd.density", cfg.density.to_string());
    overrides.insert("hw.gpu.enabled", "yes".to_string());
    overrides.insert("hw.gpu.mode", cfg.gpu_mode.clone());
    overrides.insert("hw.keyboard", "yes".to_string());
    overrides.insert("showDeviceFrame", "no".to_string());
    overrides.insert("skin.path", "_no_skin".to_string());
    overrides.insert("skin.name", format!("{}x{}", cfg.width, cfg.height));
    overrides.insert("skin.dynamic", "yes".to_string());
    overrides.insert("hw.camera.back", "none".to_string());
    overrides.insert("hw.camera.front", "none".to_string());
    overrides.insert("hw.lcd.vsync", cfg.refresh.to_string());
    // Hardware keys "present" -> Android draws no navigation bar / gesture pill.
    overrides.insert("hw.mainKeys", "yes".to_string());
    // Disable unused virtual hardware to cut IRQ/CPU overhead and speed up boot & snapshots.
    for key in [
        "hw.audioInput",
        "hw.gps",
        "hw.gsmModem",
        "hw.sdCard",
        "hw.accelerometer_uncalibrated",
        "hw.sensors.gyroscope_uncalibrated",
        "hw.sensors.magnetic_field",
        "hw.sensors.magnetic_field_uncalibrated",
        "hw.sensors.humidity",
        "hw.sensors.pressure",
        "hw.sensors.temperature",
        "hw.sensors.light",
        "hw.sensors.proximity",
    ] {
        overrides.insert(key, "no".to_string());
    }
    overrides.insert(
        "hw.initialOrientation",
        if cfg.width >= cfg.height {
            "landscape".into()
        } else {
            "portrait".into()
        },
    );
    overrides.insert(
        "fastboot.forceFastBoot",
        if cfg.fast_boot { "yes".into() } else { "no".into() },
    );
    overrides.insert(
        "fastboot.forceColdBoot",
        if cfg.fast_boot { "no".into() } else { "yes".into() },
    );

    let mut seen = HashMap::new();
    let mut out_lines = Vec::new();

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some((k, _)) = trimmed.split_once('=') {
            let key = k.trim();
            if let Some(val) = overrides.get(key) {
                out_lines.push(format!("{key}={val}"));
                seen.insert(key.to_string(), true);
                continue;
            }
        }
        out_lines.push(trimmed.to_string());
    }
    for (k, v) in &overrides {
        if !seen.contains_key(*k) {
            out_lines.push(format!("{k}={v}"));
        }
    }

    fs::write(&cfg_path, out_lines.join("\r\n") + "\r\n")
        .map_err(|e| format!("Failed writing config.ini: {e}"))
}

pub fn create_avd(cfg: &AvdConfig) -> Result<(), String> {
    if cfg.name.is_empty()
        || !cfg
            .name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.')
    {
        return Err(tr("ชื่อเครื่องใช้ได้เฉพาะ A-Z, 0-9, _ เท่านั้น", "Device names may only use A-Z, 0-9 and _").to_string());
    }

    let avdmgr = avdmgr_bin();
    let mut child = Command::new("cmd.exe")
        .args([
            "/c",
            &avdmgr.to_string_lossy(),
            "create",
            "avd",
            "--force",
            "--name",
            &cfg.name,
            "--package",
            "system-images;android-35;google_apis_playstore;x86_64",
            "--device",
            "pixel_7",
        ])
        .env("ANDROID_HOME", sdk_dir())
        .env("ANDROID_SDK_ROOT", sdk_dir())
        .env("ANDROID_AVD_HOME", avd_dir())
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("Create AVD failed: {e}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(b"no\r\n");
    }
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if err.is_empty() {
            "avdmanager create failed".to_string()
        } else {
            err
        });
    }

    save_avd_config(cfg)
}

pub fn find_running_devices() -> Vec<(String, String)> {
    running_devices(&mut HashMap::new())
}

/// (serial, avd name) of online emulators. `names` caches serial -> name so a
/// periodic poll costs one `adb devices` instead of one extra call per device.
pub fn running_devices(names: &mut HashMap<String, String>) -> Vec<(String, String)> {
    let Ok(out) = run_adb(&["devices"]) else {
        return Vec::new();
    };
    let serials: Vec<String> = out
        .lines()
        .skip(1)
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            match (parts.next(), parts.next()) {
                (Some(s), Some("device")) if s.starts_with("emulator-") => Some(s.to_string()),
                _ => None,
            }
        })
        .collect();
    names.retain(|k, _| serials.contains(k));
    let mut found = Vec::new();
    for serial in serials {
        if !names.contains_key(&serial) {
            let name = run_adb(&["-s", &serial, "emu", "avd", "name"])
                .ok()
                .and_then(|s| s.lines().next().map(|l| l.trim().to_string()))
                .unwrap_or_default();
            if name.is_empty() {
                continue;
            }
            names.insert(serial.clone(), name);
        }
        found.push((serial.clone(), names[&serial].clone()));
    }
    found
}

pub fn find_running_serial_for(avd_name: &str) -> Option<String> {
    for (serial, name) in find_running_devices() {
        if name == avd_name {
            return Some(serial);
        }
    }
    None
}

pub fn is_boot_completed(serial: &str) -> bool {
    run_adb(&["-s", serial, "shell", "getprop", "sys.boot_completed"])
        .map(|s| s.trim() == "1")
        .unwrap_or(false)
}

pub fn launch_emulator(cfg: &AvdConfig, cold_boot: bool) -> Result<Child, String> {
    let mut args = vec![
        "-avd".to_string(),
        cfg.name.clone(),
        "-gpu".to_string(),
        cfg.gpu_mode.clone(),
        "-no-boot-anim".to_string(),
        "-no-metrics".to_string(),
        "-feature".to_string(),
        "FastSnapshotV1,Vulkan,GLAsyncSwap".to_string(),
    ];
    if cold_boot {
        args.push("-no-snapshot-load".to_string());
        // Only rewrite config.ini on Cold Boot; rewriting on Fast Boot invalidates snapshots!
        let _ = save_avd_config(cfg);
    }

    // Launch qemu-system-x86_64.exe directly with CREATE_NO_WINDOW to prevent emulator.exe's
    // console wrapper from flashing a black CMD window on Start.
    let emu_dir = sdk_dir().join("emulator");
    let qemu_bin = emu_dir.join("qemu").join("windows-x86_64").join("qemu-system-x86_64.exe");
    let bin = if qemu_bin.exists() { qemu_bin } else { emu_bin() };

    let mut path_entries = vec![
        emu_dir.join("lib64"),
        emu_dir.join("lib64").join("qt").join("lib"),
        emu_dir.join("lib64").join("gles_swiftshader"),
        emu_dir.join("lib64").join("vulkan"),
    ];
    if let Some(existing) = env::var_os("PATH") {
        path_entries.extend(env::split_paths(&existing));
    }
    let joined_path = env::join_paths(path_entries).unwrap_or_default();

    Command::new(bin)
        .args(&args)
        .env("ANDROID_HOME", sdk_dir())
        .env("ANDROID_SDK_ROOT", sdk_dir())
        .env("ANDROID_AVD_HOME", avd_dir())
        .env("ANDROID_EMULATOR_LAUNCHER_DIR", &emu_dir)
        .env("PATH", joined_path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("Failed to start emulator: {e}"))
}

pub fn stop_emulator(serial: &str) -> Result<String, String> {
    run_adb(&["-s", serial, "emu", "kill"])
}

pub fn send_key(serial: &str, keycode: &str) -> Result<String, String> {
    run_adb(&["-s", serial, "shell", "input", "keyevent", keycode])
}

/// Safe user-facing bloat apps removed for user 0 (`pm uninstall -k --user 0`,
/// reversible with `cmd package install-existing <pkg>`). Never removes system_server
/// dependencies (devicelockcontroller, Bluetooth, NFC, Mainline APEX, Play Services).
const BLOAT: &[&str] = &[
    // Unused Google / AOSP user-facing apps
    "com.android.camera2",
    "com.google.android.apps.photos",
    "com.google.android.dialer",
    "com.google.android.apps.messaging",
    "com.google.android.contacts",
    "com.google.android.calendar",
    "com.google.android.deskclock",
    "com.google.android.apps.maps",
    "com.google.android.gm",
    "com.google.android.apps.docs",
    "com.google.android.youtube",
    "com.google.android.apps.youtube.music",
    "com.google.android.apps.wellbeing",
    "com.google.android.apps.safetyhub",
    "com.google.android.projection.gearhead",
    "com.google.android.feedback",
    "com.google.android.marvin.talkback",
    "com.google.android.marvin.talkbackoverlay",
    "com.google.android.tts",
    "com.google.android.apps.wallpaper",
    "com.google.android.apps.wallpaper.nexus",
    "com.android.wallpaper.livepicker",
    "com.google.android.apps.customization.pixel",
    "com.google.android.markup",
    "com.google.android.avatarpicker",
    "com.android.DeviceAsWebcam",
    "com.android.printspooler",
    "com.google.android.printservice.recommendation",
    "com.android.bips",
    "com.android.stk",
    "com.android.dreams.basic",
    "com.android.egg",
    "com.android.musicfx",
    "com.android.bookmarkprovider",
    "com.android.providers.partnerbookmarks",
    "com.android.traceur",
];

/// Runs after boot in one adb round trip: zero-lag animations, no fake camera cutout,
/// refresh rate, background app freezer, lower RAM footprint, and safe app debloat.
pub fn optimize(serial: &str, refresh: u32) -> Result<String, String> {
    let bloat = BLOAT.join(" ");
    let script = format!(
        "for k in window_animation_scale transition_animation_scale animator_duration_scale; do settings put global $k 0; done; \
         for o in $(cmd overlay list | grep -o '\\[x\\] [^ ]*emulation[^ ]*' | cut -c5-); do cmd overlay disable $o; done; \
         cmd overlay enable com.android.internal.systemui.navbar.threebutton >/dev/null 2>&1; \
         cmd overlay disable com.android.internal.systemui.navbar.gestural >/dev/null 2>&1; \
         am force-stop com.google.android.apps.nexuslauncher >/dev/null 2>&1; \
         settings put system peak_refresh_rate {refresh}; settings put system min_refresh_rate {refresh}; \
         settings put global wifi_scan_always_enabled 0; settings put global ble_scan_always_enabled 0; \
         settings put secure location_mode 0; \
         settings put global cached_apps_freezer enabled; \
         settings put global activity_manager_constants max_cached_processes=8; \
         if [ \"$(settings get global nexusdroid_debloat)\" != 3 ]; then \
           for p in {bloat}; do pm uninstall -k --user 0 $p >/dev/null 2>&1; done; \
           pm trim-caches 1G >/dev/null 2>&1; \
           settings put global nexusdroid_debloat 3; \
         fi"
    );
    run_adb(&["-s", serial, "shell", &script])
}

pub fn take_screenshot(serial: &str) -> Result<String, String> {
    let dir = screenshot_dir();
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let out_path = dir.join(format!("screen_{ts}.png"));
    let output = adb_cmd()
        .args(["-s", serial, "exec-out", "screencap", "-p"])
        .output()
        .map_err(|e| format!("Screencap error: {e}"))?;
    if !output.status.success() {
        return Err("Screencap failed".to_string());
    }
    fs::write(&out_path, &output.stdout).map_err(|e| format!("Write PNG failed: {e}"))?;
    Ok(format!("Saved: {}", out_path.display()))
}

#[derive(Clone, Debug, PartialEq)]
pub struct AppTab {
    pub pkg: String,
    pub label: String,
}

fn is_system_ui(pkg: &str) -> bool {
    pkg.contains("launcher")
        || pkg == "com.android.systemui"
        || pkg == "android"
        || pkg == "com.nexusdroid.home"
}

fn app_label(pkg: &str) -> String {
    let known = [
        ("com.android.chrome", "Chrome"),
        ("com.android.vending", "Play Store"),
        ("com.android.settings", "Settings"),
        ("com.google.android.documentsui", "Files"),
        ("com.android.documentsui", "Files"),
        ("com.google.android.googlequicksearchbox", "Google"),
        ("com.google.android.youtube", "YouTube"),
        ("com.google.android.gm", "Gmail"),
        ("com.google.android.apps.maps", "Maps"),
        ("com.google.android.apps.photos", "Photos"),
        ("com.android.camera2", "Camera"),
        ("com.google.android.dialer", "Phone"),
        ("com.google.android.apps.messaging", "Messages"),
        ("com.google.android.contacts", "Contacts"),
    ];
    if let Some((_, l)) = known.iter().find(|(p, _)| *p == pkg) {
        return l.to_string();
    }
    let last = pkg.rsplit('.').next().unwrap_or(pkg);
    let mut c = last.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => pkg.to_string(),
    }
}

/// Parses the combined output of recents / top activity / ps (see `app_tabs`).
/// Returns open apps in recents order and the foreground package (None = home).
pub fn parse_tabs(out: &str) -> (Vec<AppTab>, Option<String>) {
    let mut sections = out.split("---");
    let recents = sections.next().unwrap_or("");
    let top = sections.next().unwrap_or("");
    let procs: HashSet<&str> = sections.next().unwrap_or("").lines().map(str::trim).collect();
    let alive = |pkg: &str| procs.iter().any(|p| *p == pkg || p.strip_prefix(pkg).map_or(false, |r| r.starts_with(':')));

    let mut tabs: Vec<AppTab> = Vec::new();
    // Each "* Recent #N: Task{.. type=standard ..}" header is followed by its
    // "mActivityComponent=pkg/.Activity" line. Home/recents tasks are not apps.
    let mut standard = false;
    for line in recents.lines() {
        if line.contains("Recent #") {
            standard = line.contains("type=standard");
            continue;
        }
        let Some(comp) = line.split("mActivityComponent=").nth(1) else { continue };
        if !std::mem::take(&mut standard) {
            continue;
        }
        let pkg = comp.split('/').next().unwrap_or("").trim();
        if pkg.is_empty() || is_system_ui(pkg) || tabs.iter().any(|t| t.pkg == pkg) || !alive(pkg) {
            continue;
        }
        tabs.push(AppTab { pkg: pkg.to_string(), label: app_label(pkg) });
    }
    let active = top
        .split_whitespace()
        .find(|tok| tok.contains('/'))
        .and_then(|tok| tok.split('/').next())
        .map(str::to_string)
        .filter(|p| !is_system_ui(p));
    (tabs, active)
}

pub fn app_tabs(serial: &str) -> Result<(Vec<AppTab>, Option<String>), String> {
    let out = run_adb(&[
        "-s",
        serial,
        "shell",
        "dumpsys activity recents | grep -E 'Recent #|mActivityComponent='; echo ---; dumpsys activity activities 2>/dev/null | grep -m1 topResumedActivity; echo ---; ps -A -o NAME",
    ])?;
    Ok(parse_tabs(&out))
}

pub fn open_app(serial: &str, pkg: &str) -> Result<String, String> {
    run_adb(&["-s", serial, "shell", "monkey", "-p", pkg, "-c", "android.intent.category.LAUNCHER", "1"]).map(|_| String::new())
}

pub fn close_app(serial: &str, pkg: &str) -> Result<String, String> {
    // Force-stop the app AND remove its task(s) from Recents so it stays closed.
    let script = format!(
        "am force-stop {pkg}; \
         for id in $(dumpsys activity recents | awk '/Recent #/{{t=$0}} /mActivityComponent={pkg}\\//{{if (match(t, /#[0-9]+/)) print substr(t, RSTART+1, RLENGTH-1)}}'); do \
           am stack remove $id >/dev/null 2>&1; \
         done"
    );
    run_adb(&["-s", serial, "shell", &script]).map(|_| String::new())
}

pub fn rotate(serial: &str) -> Result<String, String> {
    run_adb(&["-s", serial, "emu", "rotate"]).map(|_| String::new())
}

pub fn install_apk(serial: &str, path: &str) -> Result<String, String> {
    let out = run_adb(&["-s", serial, "install", "-r", path])?;
    if out.contains("Success") {
        Ok(tr("ติดตั้งแอปแล้ว", "App installed").to_string())
    } else {
        Err(trf!("ติดตั้งไม่สำเร็จ: {out}", "Install failed: {out}"))
    }
}

const REC_REMOTE: &str = "/sdcard/nx_rec.mp4";

pub fn start_recording(serial: &str) -> Result<Child, String> {
    adb_cmd()
        .args(["-s", serial, "shell", "screenrecord", "--bit-rate", "6000000", REC_REMOTE])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| trf!("อัดหน้าจอไม่ได้: {e}", "Couldn't start recording: {e}"))
}

pub fn stop_recording(serial: &str, mut child: Child) -> Result<String, String> {
    // SIGINT lets screenrecord finalize the mp4; killing adb would leave it corrupt.
    let _ = run_adb(&["-s", serial, "shell", "pkill", "-INT", "screenrecord"]);
    let _ = child.wait();
    std::thread::sleep(std::time::Duration::from_millis(400));
    let dir = screenshot_dir();
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let ts = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    let out_path = dir.join(format!("record_{ts}.mp4"));
    let dest = out_path.to_string_lossy().to_string();
    run_adb(&["-s", serial, "pull", REC_REMOTE, &dest])?;
    let _ = run_adb(&["-s", serial, "shell", "rm", REC_REMOTE]);
    Ok(trf!("บันทึกวิดีโอแล้ว: {dest}", "Recording saved: {dest}"))
}

pub fn open_media_folder() {
    let dir = screenshot_dir();
    let _ = fs::create_dir_all(dir);
    let _ = Command::new("explorer.exe").arg(dir).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tabs_and_focus() {
        let out = "  * Recent #0: Task{3a6d #14 type=home I=com.google.android.apps.nexuslauncher/.NexusLauncherActivity}
    mActivityComponent=com.google.android.apps.nexuslauncher/.NexusLauncherActivity
  * Recent #1: Task{f434 #18 type=standard A=10146:com.android.chrome}
    mActivityComponent=com.android.chrome/org.chromium.chrome.browser.ChromeTabbedActivity
  * Recent #2: Task{8e41 #5 type=home A=1000:com.android.settings.FallbackHome}
    mActivityComponent=com.android.settings/.FallbackHome
  * Recent #3: Task{8920 #16 type=standard A=10140:com.android.vending}
    mActivityComponent=com.android.vending/.AssetBrowserActivity
  * Recent #4: Task{1 #20 type=standard A=1000:com.android.settings}
    mActivityComponent=com.android.settings/.Settings
---
  topResumedActivity=ActivityRecord{b1f0 u0 com.android.chrome/org.chromium.Main t12}
---
NAME
com.android.chrome
com.android.vending:background
system_server
";
        let (tabs, active) = parse_tabs(out);
        let pkgs: Vec<&str> = tabs.iter().map(|t| t.pkg.as_str()).collect();
        assert_eq!(pkgs, ["com.android.chrome", "com.android.vending"]); // settings not running
        assert_eq!(tabs[1].label, "Play Store");
        assert_eq!(active.as_deref(), Some("com.android.chrome"));

        let home = "---\n topResumedActivity=ActivityRecord{1 u0 com.google.android.apps.nexuslauncher/.X t1}\n---\n";
        assert_eq!(parse_tabs(home).1, None);
    }

    #[test]
    fn label_fallback() {
        assert_eq!(app_label("com.example.coolgame"), "Coolgame");
    }
}
