use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/app.rc");
    println!("cargo:rerun-if-changed=assets/app_icon.ico");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();

    if target_env == "gnu" {
        let res = out_dir.join("app_icon.o");
        let status = Command::new("windres")
            .args(["assets/app.rc", "-O", "coff", "-o"])
            .arg(&res)
            .status();
        if let Ok(s) = status {
            if s.success() {
                println!("cargo:rustc-link-arg={}", res.display());
            }
        }
    } else if target_env == "msvc" {
        let res = out_dir.join("app_icon.res");
        let status = Command::new("rc.exe")
            .args(["/nologo", "/fo"])
            .arg(&res)
            .arg("assets/app.rc")
            .status();
        if let Ok(s) = status {
            if s.success() {
                println!("cargo:rustc-link-arg={}", res.display());
            }
        }
    }
}
