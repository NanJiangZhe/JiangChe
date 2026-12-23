//! Windows installation helpers: registry tracking, legacy portable data migration,
//! Desktop/Start Menu COM shortcuts, locked-file checks, and safe uninstall.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize, IPersistFile,
};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_DWORD, REG_SZ, RegCloseKey, RegCreateKeyExW,
    RegDeleteTreeW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::core::{HSTRING, Interface, PCWSTR};

pub const APP_VERSION: &str = "5.2.1";
pub const APP_BUILD: &str = "2026-12-31b";
pub const APP_DISPLAY_NAME: &str = "JiangChe";
pub const APP_FOLDER_NAME: &str = "JiangChe";
pub const APP_EXE_NAME: &str = "JiangChe.exe";
pub const ENGINE_EXE_NAME: &str = "JiangCheEngine.exe";
pub const PUBLISHER: &str = "JiangChe Contributors";
const REG_APP_KEY: &str = r"Software\JiangChe";
const REG_UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\JiangChe";

pub fn read_existing_install_dir() -> Option<PathBuf> {
    reg_read_string(REG_APP_KEY, "InstallDir")
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
}

pub fn read_existing_version() -> Option<String> {
    reg_read_string(REG_APP_KEY, "Version").filter(|s| !s.is_empty())
}

pub fn default_install_dir() -> PathBuf {
    if let Some(existing) = read_existing_install_dir() {
        return existing;
    }
    if Path::new(r"D:\").is_dir() {
        return PathBuf::from(r"D:\JiangChe");
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        return PathBuf::from(local).join("Programs").join(APP_FOLDER_NAME);
    }
    PathBuf::from(r"C:\JiangChe")
}

pub fn documents_data_dir() -> Option<PathBuf> {
    let profile = std::env::var_os("USERPROFILE")?;
    Some(
        PathBuf::from(profile)
            .join("Documents")
            .join(APP_FOLDER_NAME)
            .join("data"),
    )
}

pub fn is_upgrade_dir(dir: &Path) -> bool {
    dir.join(APP_EXE_NAME).is_file() || dir.join("bin").join(ENGINE_EXE_NAME).is_file()
}

pub fn normalize_picked_dir(picked: &Path) -> PathBuf {
    if is_upgrade_dir(picked) {
        return picked.to_path_buf();
    }
    if let Some(name) = picked.file_name().and_then(|n| n.to_str())
        && name.eq_ignore_ascii_case(APP_FOLDER_NAME)
    {
        return picked.to_path_buf();
    }
    picked.join(APP_FOLDER_NAME)
}

pub fn ensure_not_drive_root(dir: &Path) -> PathBuf {
    if dir.parent().is_none() {
        dir.join(APP_FOLDER_NAME)
    } else {
        dir.to_path_buf()
    }
}

pub fn check_not_locked(dir: &Path) -> Result<(), String> {
    for rel in [APP_EXE_NAME, r"bin\JiangCheEngine.exe"] {
        let p = dir.join(rel);
        if p.is_file() {
            match fs::OpenOptions::new().write(true).open(&p) {
                Ok(_) => {}
                Err(e) if e.raw_os_error() == Some(32) || e.raw_os_error() == Some(5) => {
                    return Err(format!(
                        "{rel} is currently running. Please close JiangChe and retry."
                    ));
                }
                Err(_) => {}
            }
        }
    }
    Ok(())
}

pub fn migrate_legacy_data(install_dir: &Path) -> Result<u64, String> {
    let legacy = install_dir.join("data");
    if !legacy.is_dir() {
        return Ok(0);
    }
    let Some(target) = documents_data_dir() else {
        return Ok(0);
    };
    copy_missing_recursive(&legacy, &target)
}

pub fn copy_missing_recursive(src: &Path, dst: &Path) -> Result<u64, String> {
    fs::create_dir_all(dst)
        .map_err(|e| format!("Failed to create migration folder {}: {e}", dst.display()))?;
    let mut copied = 0u64;
    let entries =
        fs::read_dir(src).map_err(|e| format!("Failed to read legacy data folder {}: {e}", src.display()))?;
    for entry in entries.flatten() {
        let src_path = entry.path();
        let name = entry.file_name();
        let dst_path = dst.join(&name);
        if src_path.is_dir() {
            copied += copy_missing_recursive(&src_path, &dst_path)?;
        } else if src_path.is_file() && !dst_path.exists() {
            fs::copy(&src_path, &dst_path)
                .map_err(|e| format!("Failed to migrate {}: {e}", src_path.display()))?;
            copied += 1;
        }
    }
    Ok(copied)
}

pub fn copy_uninstaller_stub(self_exe: &Path, dest: &Path) -> io::Result<u64> {
    if let Ok(Some(trailer)) = crate::payload::read_trailer(self_exe) {
        let mut src = File::open(self_exe)?;
        let mut out = File::create(dest)?;
        let mut limited = (&mut src).take(trailer.offset);
        return io::copy(&mut limited, &mut out);
    }
    fs::copy(self_exe, dest)
}

pub fn register_installation(install_dir: &Path, estimated_kb: u32) -> Result<(), String> {
    let exe_path = install_dir.join(APP_EXE_NAME);
    let uninstaller_dest = install_dir.join("Uninstall.exe");
    if let Ok(self_exe) = std::env::current_exe()
        && self_exe != uninstaller_dest
    {
        let _ = copy_uninstaller_stub(&self_exe, &uninstaller_dest);
    }

    reg_write_string(REG_APP_KEY, "InstallDir", &install_dir.to_string_lossy())?;
    reg_write_string(REG_APP_KEY, "Version", APP_VERSION)?;
    reg_write_string(REG_APP_KEY, "Build", APP_BUILD)?;

    let uninstall_cmd = format!("\"{}\" --uninstall", uninstaller_dest.display());
    reg_write_string(REG_UNINSTALL_KEY, "DisplayName", APP_DISPLAY_NAME)?;
    reg_write_string(
        REG_UNINSTALL_KEY,
        "DisplayVersion",
        &format!("{APP_VERSION} ({APP_BUILD})"),
    )?;
    reg_write_string(REG_UNINSTALL_KEY, "Publisher", PUBLISHER)?;
    reg_write_string(
        REG_UNINSTALL_KEY,
        "InstallLocation",
        &install_dir.to_string_lossy(),
    )?;
    reg_write_string(
        REG_UNINSTALL_KEY,
        "DisplayIcon",
        &format!("{},0", exe_path.display()),
    )?;
    reg_write_string(REG_UNINSTALL_KEY, "UninstallString", &uninstall_cmd)?;
    reg_write_dword(REG_UNINSTALL_KEY, "NoModify", 1)?;
    reg_write_dword(REG_UNINSTALL_KEY, "NoRepair", 1)?;
    reg_write_dword(REG_UNINSTALL_KEY, "EstimatedSize", estimated_kb)?;
    Ok(())
}

pub fn create_shortcuts(
    install_dir: &Path,
    desktop: bool,
    start_menu: bool,
) -> Result<(), String> {
    let exe_path = install_dir.join(APP_EXE_NAME);
    let profile = std::env::var_os("USERPROFILE").map(PathBuf::from);
    let appdata = std::env::var_os("APPDATA").map(PathBuf::from);

    if desktop && let Some(ref home) = profile {
        let lnk = home.join("Desktop").join(format!("{APP_DISPLAY_NAME}.lnk"));
        create_lnk(&lnk, &exe_path, "", install_dir, "Launch JiangChe")?;
    }

    if start_menu && let Some(ref roaming) = appdata {
        let menu_dir = roaming
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join(APP_DISPLAY_NAME);
        fs::create_dir_all(&menu_dir)
            .map_err(|e| format!("Failed to create Start Menu folder: {e}"))?;
        let app_lnk = menu_dir.join(format!("{APP_DISPLAY_NAME}.lnk"));
        create_lnk(&app_lnk, &exe_path, "", install_dir, "Launch JiangChe")?;
        let uninst_exe = install_dir.join("Uninstall.exe");
        if uninst_exe.is_file() {
            let uninst_lnk = menu_dir.join(format!("Uninstall {APP_DISPLAY_NAME}.lnk"));
            create_lnk(
                &uninst_lnk,
                &uninst_exe,
                "--uninstall",
                install_dir,
                "Uninstall JiangChe (saves preserved by default)",
            )?;
        }
    }
    Ok(())
}

pub fn remove_shortcuts() {
    if let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
        let _ = fs::remove_file(home.join("Desktop").join(format!("{APP_DISPLAY_NAME}.lnk")));
    }
    if let Some(roaming) = std::env::var_os("APPDATA").map(PathBuf::from) {
        let menu_dir = roaming
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join(APP_DISPLAY_NAME);
        let _ = fs::remove_dir_all(menu_dir);
    }
}

pub fn perform_uninstall(install_dir: &Path, keep_saves: bool) -> Result<(), String> {
    check_not_locked(install_dir)?;
    remove_shortcuts();

    let entries = [
        APP_EXE_NAME,
        "jiangche.png",
        "bindings.ini",
        "vcruntime140.dll",
        "vcruntime140_1.dll",
        "README.txt",
        "CHANGELOG.txt",
        "bin",
        "mods",
        "presets",
    ];
    for name in entries {
        let p = install_dir.join(name);
        if p.is_dir() {
            let _ = fs::remove_dir_all(&p);
        } else if p.is_file() {
            let _ = fs::remove_file(&p);
        }
    }

    if !keep_saves {
        let portable_data = install_dir.join("data");
        if portable_data.is_dir() {
            let _ = fs::remove_dir_all(portable_data);
        }
        if let Some(doc_data) = documents_data_dir()
            && doc_data.is_dir()
        {
            let _ = fs::remove_dir_all(doc_data);
        }
    }

    unsafe {
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(REG_APP_KEY));
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(REG_UNINSTALL_KEY));
    }
    Ok(())
}

fn create_lnk(
    lnk_path: &Path,
    target: &Path,
    args: &str,
    work_dir: &Path,
    desc: &str,
) -> Result<(), String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let res = (|| -> windows::core::Result<()> {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&HSTRING::from(target.as_os_str()))?;
            if !args.is_empty() {
                link.SetArguments(&HSTRING::from(args))?;
            }
            link.SetWorkingDirectory(&HSTRING::from(work_dir.as_os_str()))?;
            link.SetDescription(&HSTRING::from(desc))?;
            let persist: IPersistFile = link.cast()?;
            persist.Save(&HSTRING::from(lnk_path.as_os_str()), true)?;
            Ok(())
        })();
        CoUninitialize();
        res.map_err(|e| format!("Failed to create shortcut {}: {e}", lnk_path.display()))
    }
}

fn reg_write_string(subkey: &str, name: &str, value: &str) -> Result<(), String> {
    let subkey_h = HSTRING::from(subkey);
    let name_h = HSTRING::from(name);
    let mut wide: Vec<u16> = value.encode_utf16().collect();
    wide.push(0);
    let bytes: &[u8] =
        unsafe { std::slice::from_raw_parts(wide.as_ptr().cast::<u8>(), wide.len() * 2) };
    unsafe {
        let mut hkey = Default::default();
        let st = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            &subkey_h,
            Some(0),
            PCWSTR::null(),
            Default::default(),
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        );
        if st != ERROR_SUCCESS {
            return Err(format!("Registry create failed: {subkey} ({st:?})"));
        }
        let st = RegSetValueExW(hkey, &name_h, Some(0), REG_SZ, Some(bytes));
        let _ = RegCloseKey(hkey);
        if st != ERROR_SUCCESS {
            return Err(format!("Registry write failed: {name} ({st:?})"));
        }
    }
    Ok(())
}

fn reg_write_dword(subkey: &str, name: &str, value: u32) -> Result<(), String> {
    let subkey_h = HSTRING::from(subkey);
    let name_h = HSTRING::from(name);
    let bytes = value.to_le_bytes();
    unsafe {
        let mut hkey = Default::default();
        let st = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            &subkey_h,
            Some(0),
            PCWSTR::null(),
            Default::default(),
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        );
        if st != ERROR_SUCCESS {
            return Err(format!("Registry create failed: {subkey} ({st:?})"));
        }
        let st = RegSetValueExW(hkey, &name_h, Some(0), REG_DWORD, Some(&bytes));
        let _ = RegCloseKey(hkey);
        if st != ERROR_SUCCESS {
            return Err(format!("Registry write failed: {name} ({st:?})"));
        }
    }
    Ok(())
}

fn reg_read_string(subkey: &str, name: &str) -> Option<String> {
    let subkey_h = HSTRING::from(subkey);
    let name_h = HSTRING::from(name);
    unsafe {
        let mut hkey = Default::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, &subkey_h, Some(0), KEY_READ, &mut hkey) != ERROR_SUCCESS
        {
            return None;
        }
        let mut buf = vec![0u8; 2048];
        let mut len = buf.len() as u32;
        let mut kind = Default::default();
        let st = RegQueryValueExW(
            hkey,
            &name_h,
            None,
            Some(&mut kind),
            Some(buf.as_mut_ptr()),
            Some(&mut len),
        );
        let _ = RegCloseKey(hkey);
        if st != ERROR_SUCCESS || kind != REG_SZ {
            return None;
        }
        let u16_slice = std::slice::from_raw_parts(buf.as_ptr().cast::<u16>(), (len / 2) as usize);
        let end = u16_slice
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(u16_slice.len());
        Some(String::from_utf16_lossy(&u16_slice[..end]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_missing_recursive_migrates_without_overwriting() {
        let src = tempfile::tempdir().expect("src");
        let dst = tempfile::tempdir().expect("dst");
        fs::create_dir_all(src.path().join("saves")).expect("mkdir");
        fs::write(src.path().join("saves/slot1.sav"), b"old_slot1").expect("w1");
        fs::write(src.path().join("saves/slot2.sav"), b"old_slot2").expect("w2");

        fs::create_dir_all(dst.path().join("saves")).expect("mkdir");
        fs::write(dst.path().join("saves/slot1.sav"), b"newer_slot1").expect("w3");

        let copied = copy_missing_recursive(src.path(), dst.path()).expect("migrate");
        assert_eq!(copied, 1);
        assert_eq!(
            fs::read(dst.path().join("saves/slot1.sav")).expect("r1"),
            b"newer_slot1"
        );
        assert_eq!(
            fs::read(dst.path().join("saves/slot2.sav")).expect("r2"),
            b"old_slot2"
        );
    }

    #[test]
    fn copy_uninstaller_stub_strips_payload_and_trailer() {
        let tmp = tempfile::tempdir().expect("tmp");
        let setup_path = tmp.path().join("Setup.exe");
        let dest_path = tmp.path().join("Uninstall.exe");

        let stub_bytes = b"MZ_FAKE_STUB_CONTENT_1234567890";
        let payload_bytes = b"FAKE_COMPRESSED_ZSTD_PAYLOAD_DATA";
        let trailer = crate::payload::Trailer {
            offset: stub_bytes.len() as u64,
            len: payload_bytes.len() as u64,
            sha256_prefix: [1, 2, 3, 4, 5, 6, 7, 8],
        };
        let mut full = Vec::new();
        full.extend_from_slice(stub_bytes);
        full.extend_from_slice(payload_bytes);
        full.extend_from_slice(&trailer.to_bytes());
        fs::write(&setup_path, &full).expect("write setup");

        let written = copy_uninstaller_stub(&setup_path, &dest_path).expect("copy stub");
        assert_eq!(written, stub_bytes.len() as u64);
        assert_eq!(fs::read(&dest_path).expect("read uninstall"), stub_bytes);
    }

    #[test]
    fn normalize_picked_dir_appends_app_folder_safely() {
        assert_eq!(
            normalize_picked_dir(Path::new(r"E:\")),
            PathBuf::from(r"E:\JiangChe")
        );
        assert_eq!(
            normalize_picked_dir(Path::new(r"E:\Games")),
            PathBuf::from(r"E:\Games\JiangChe")
        );
        assert_eq!(
            normalize_picked_dir(Path::new(r"E:\JiangChe")),
            PathBuf::from(r"E:\JiangChe")
        );
        assert_eq!(
            ensure_not_drive_root(Path::new(r"E:\")),
            PathBuf::from(r"E:\JiangChe")
        );
        assert_eq!(
            ensure_not_drive_root(Path::new(r"E:\Custom")),
            PathBuf::from(r"E:\Custom")
        );

        let tmp = tempfile::tempdir().expect("tmp");
        let existing = tmp.path().join("MyInstall");
        fs::create_dir_all(&existing).expect("mkdir");
        fs::write(existing.join(APP_EXE_NAME), b"exe").expect("write exe");
        assert_eq!(normalize_picked_dir(&existing), existing);
    }
}
