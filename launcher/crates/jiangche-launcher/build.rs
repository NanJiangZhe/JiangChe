//! Embed the launcher icon, version resource, and build commit.

#[path = "src/ico_res.rs"]
mod ico_res;

use std::path::{Path, PathBuf};
use std::process::Command;

fn git(args: &[&str]) -> Option<String> {
    let output = Command::new("git").args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?;
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

fn watch(path: &Path) {
    if path.exists() {
        println!("cargo:rerun-if-changed={}", path.display());
    }
}

fn icon_resource() -> Option<PathBuf> {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=src/ico_res.rs");
    let ico = std::fs::read("assets/icon.ico").ok()?;
    let entries = ico_res::entries(&ico)?;
    let version = ico_res::build_version_info(
        [5, 2, 2, 0],
        &[
            ("CompanyName", "JiangChe"),
            ("FileDescription", "JiangChe Desktop Launcher"),
            ("FileVersion", "5.2.2.0"),
            ("InternalName", "jiangche-launcher"),
            ("LegalCopyright", "Copyright 2026 JiangChe Contributors"),
            ("OriginalFilename", "JiangChe.exe"),
            ("ProductName", "JiangChe"),
            ("ProductVersion", "5.2.2"),
            ("Comments", "JiangChe Desktop Launcher"),
        ],
    );
    let resource = ico_res::res_with_version(&entries, &version);
    let out = PathBuf::from(std::env::var_os("OUT_DIR")?).join("launcher-icon.res");
    std::fs::write(&out, resource).ok()?;
    Some(out)
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=JIANGCHE_NO_UAC_MANIFEST");
    println!("cargo:rerun-if-env-changed=PROFILE");

    // Embed requireAdministrator UAC manifest by default so release EXEs always elevate,
    // even if JIANGCHE_NO_UAC_MANIFEST is set in the shell environment.
    // Non-release test builds can opt out via JIANGCHE_NO_UAC_MANIFEST=1.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let is_release = std::env::var("PROFILE").as_deref() == Ok("release");
        let skip_uac =
            !is_release && std::env::var("JIANGCHE_NO_UAC_MANIFEST").as_deref() == Ok("1");
        if !skip_uac {
            println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
            println!(
                "cargo:rustc-link-arg-bins=/MANIFESTUAC:level='requireAdministrator' uiAccess='false'"
            );
        }
        match icon_resource() {
            Some(path) => println!("cargo:rustc-link-arg-bins={}", path.display()),
            None => println!("cargo:warning=assets/icon.ico could not be read, the exe will have no icon"),
        }
    }

    let commit = git(&["rev-parse", "--short=8", "HEAD"])
        .unwrap_or_else(|| "unknown".to_string());
    println!("cargo:rustc-env=JIANGCHE_VI_GIT_COMMIT={commit}");
    if let Some(git_dir) = git(&["rev-parse", "--git-dir"]).map(PathBuf::from) {
        watch(&git_dir.join("HEAD"));
    }
    if let Some(common) = git(&["rev-parse", "--git-common-dir"]).map(PathBuf::from) {
        watch(&common.join("packed-refs"));
        if let Some(branch) = git(&["symbolic-ref", "-q", "HEAD"]) {
            watch(&common.join(branch));
        }
    }
}