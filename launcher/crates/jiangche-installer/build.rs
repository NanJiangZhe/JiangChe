//! Embed the JiangChe icon, PE version info, and asInvoker manifest into Setup.exe.

#[path = "../jiangche-launcher/src/ico_res.rs"]
mod ico_res;

use std::path::PathBuf;

const ICON_PATH: &str = "../jiangche-launcher/assets/icon.ico";

fn build_res() -> Option<PathBuf> {
    println!("cargo:rerun-if-changed={ICON_PATH}");
    println!("cargo:rerun-if-changed=../jiangche-launcher/src/ico_res.rs");
    let ico = std::fs::read(ICON_PATH).ok()?;
    let entries = ico_res::entries(&ico)?;
    let version = ico_res::build_version_info(
        [5, 2, 1, 0],
        &[
            ("CompanyName", "JiangChe"),
            ("FileDescription", "JiangChe Setup"),
            ("FileVersion", "5.2.1.0"),
            ("InternalName", "jiangche-installer"),
            ("LegalCopyright", "Copyright 2026 JiangChe Contributors"),
            ("OriginalFilename", "JiangChe-Setup-v5.2.1.exe"),
            ("ProductName", "JiangChe Setup"),
            ("ProductVersion", "5.2.1"),
            ("Comments", "JiangChe v5.2.1 (2026-12-31b) Standalone Installer"),
        ],
    );
    let resource = ico_res::res_with_version(&entries, &version);
    let out = PathBuf::from(std::env::var_os("OUT_DIR")?).join("installer-icon.res");
    std::fs::write(&out, resource).ok()?;
    Some(out)
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg-bins=/MANIFESTUAC:level='asInvoker' uiAccess='false'");
        if let Some(path) = build_res() {
            println!("cargo:rustc-link-arg-bins={}", path.display());
        } else {
            println!("cargo:warning=launcher icon.ico missing, installer will have no icon");
        }
    }
}
