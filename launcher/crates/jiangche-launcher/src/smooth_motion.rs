//! NVIDIA Smooth Motion (the driver's own frame generation, RTX 40 and 50 series) for
//! `victory.exe` only, through the driver's settings API (NVAPI DRS).
//!
//! The setting and call ids are the ones NVIDIA Profile Inspector uses
//! (Orbmu2k/nvidiaProfileInspector: `CustomSettingNames.xml`, `Native/NVAPI/NvapiDrsWrapper.cs`):
//! `0xB0D384C0` "Smooth Motion - Enable" (0 off, 1 on) and `0xB0CC0875` "Smooth Motion - Enabled
//! APIs" (1: Direct3D 12). They are written into the driver profile that holds `victory.exe`, made
//! when none does. Nothing else in the driver's settings is touched.
//!
//! The driver inserts a generated picture between two of the game's: twice the pictures shown,
//! the same responsiveness (only the game's own frames take input).

use std::ffi::c_void;

use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::core::{PCSTR, w};

/// The executable the setting is for.
pub const EXE: &str = "JiangCheVI.exe";
/// The driver profile made when no profile holds the executable yet.
pub const PROFILE: &str = "JiangChe VI (JiangCheVI.exe)";

/// The larp engine executable whose NVIDIA driver profile carries the shader heap.
pub const LARP_EXE: &str = "JiangCheVI.exe";
/// Matches `larp nv-profile`'s own profile name so launcher and engine share one profile.
pub const SHADER_HEAP_PROFILE: &str = "Larp (shader heap)";
/// NVIDIA DRS setting ID for D3D12 shader heap size in bytes (DWORD).
pub const SHADER_HEAP_SETTING: u32 = 0x001A_BC0F;

const SM_ENABLE: u32 = 0xB0D3_84C0;
const SM_APIS: u32 = 0xB0CC_0875;
const APIS_DX12: u32 = 1;

const OK: i32 = 0;
const EXECUTABLE_NOT_FOUND: i32 = -166;
const PROFILE_NOT_FOUND: i32 = -163;
const SETTING_NOT_FOUND: i32 = -160;

const UNICODE_MAX: usize = 2048;
const VALUE_BYTES: usize = 4100;

#[repr(C)]
struct Profile {
    version: u32,
    name: [u16; UNICODE_MAX],
    gpu_support: u32,
    is_predefined: u32,
    num_of_apps: u32,
    num_of_settings: u32,
}

#[repr(C)]
struct Application {
    version: u32,
    is_predefined: u32,
    app_name: [u16; UNICODE_MAX],
    user_friendly_name: [u16; UNICODE_MAX],
    launcher: [u16; UNICODE_MAX],
    file_in_folder: [u16; UNICODE_MAX],
    bits: u32,
    command_line: [u16; UNICODE_MAX],
}

#[repr(C)]
struct Setting {
    version: u32,
    name: [u16; UNICODE_MAX],
    id: u32,
    kind: u32,
    location: u32,
    is_current_predefined: u32,
    is_predefined_valid: u32,
    predefined_value: [u8; VALUE_BYTES],
    current_value: [u8; VALUE_BYTES],
}

// NVAPI's structure versions: the size in the low 16 bits, the version above.
const PROFILE_VER: u32 = size_of::<Profile>() as u32 | (1 << 16);
const APPLICATION_VER: u32 = size_of::<Application>() as u32 | (4 << 16);
const SETTING_VER: u32 = size_of::<Setting>() as u32 | (1 << 16);

type Session = *mut c_void;
type Handle = *mut c_void;
type QueryInterface = unsafe extern "C" fn(u32) -> *mut c_void;
type NoArgs = unsafe extern "C" fn() -> i32;
type CreateSession = unsafe extern "C" fn(*mut Session) -> i32;
type OnSession = unsafe extern "C" fn(Session) -> i32;
type FindApp = unsafe extern "C" fn(Session, *const u16, *mut Handle, *mut Application) -> i32;
type FindProfile = unsafe extern "C" fn(Session, *const u16, *mut Handle) -> i32;
type CreateProfile = unsafe extern "C" fn(Session, *mut Profile, *mut Handle) -> i32;
type CreateApp = unsafe extern "C" fn(Session, Handle, *mut Application) -> i32;
type SetSetting = unsafe extern "C" fn(Session, Handle, *mut Setting, u32, u32) -> i32;
type GetSetting = unsafe extern "C" fn(Session, Handle, u32, *mut Setting, *mut u32) -> i32;

/// A zeroed value of a plain-data NVAPI structure, on the heap (they run to 20 KB).
fn zeroed<T>() -> Box<T> {
    // SAFETY: every NVAPI structure here is integers and integer arrays, for which all-zero bytes
    // are a valid value.
    unsafe { Box::new(std::mem::zeroed()) }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn put(into: &mut [u16; UNICODE_MAX], text: &str) {
    for (to, from) in into
        .iter_mut()
        .zip(text.encode_utf16().take(UNICODE_MAX - 1))
    {
        *to = from;
    }
}

fn check(status: i32, what: &str) -> Result<(), String> {
    if status == OK {
        Ok(())
    } else {
        Err(format!("NVAPI {what}: status {status}"))
    }
}

/// The NVAPI entry points, from the driver's own `nvapi64.dll`.
struct Nvapi {
    query: QueryInterface,
}

impl Nvapi {
    fn load() -> Result<Self, String> {
        // SAFETY: a static wide name; a missing DLL is an error, not UB.
        let module = unsafe { LoadLibraryW(w!("nvapi64.dll")) }
            .map_err(|_| "nvapi64.dll not found (no NVIDIA driver)".to_string())?;
        // SAFETY: a valid module and a static NUL-terminated name.
        let query =
            unsafe { GetProcAddress(module, PCSTR(c"nvapi_QueryInterface".as_ptr().cast())) }
                .ok_or("nvapi_QueryInterface not found")?;
        // SAFETY: nvapi_QueryInterface takes one u32 and returns a pointer (cdecl).
        let query: QueryInterface = unsafe { std::mem::transmute(query) };
        Ok(Nvapi { query })
    }

    /// The function `id` (or `fallback`, the older id of the same call) as a `F`.
    fn function<F: Copy>(&self, id: u32, fallback: u32) -> Result<F, String> {
        // SAFETY: QueryInterface only looks the id up.
        let mut found = unsafe { (self.query)(id) };
        if found.is_null() && fallback != 0 {
            // SAFETY: as above.
            found = unsafe { (self.query)(fallback) };
        }
        if found.is_null() {
            return Err(format!("NVAPI function 0x{id:08X} not found"));
        }
        assert_eq!(size_of::<F>(), size_of::<*mut c_void>());
        // SAFETY: `F` is the function pointer type NVAPI documents for that id.
        Ok(unsafe { std::mem::transmute_copy(&found) })
    }

    fn open(&self) -> Result<Session, String> {
        // SAFETY: the calls' documented signatures; the session pointer is ours.
        unsafe {
            check(self.function::<NoArgs>(0x0150_E828, 0)?(), "Initialize")?;
            let mut session: Session = std::ptr::null_mut();
            check(
                self.function::<CreateSession>(0x0694_D52E, 0)?(&mut session),
                "CreateSession",
            )?;
            check(
                self.function::<OnSession>(0x375D_BD6B, 0)?(session),
                "LoadSettings",
            )?;
            Ok(session)
        }
    }

    fn close(&self, session: Session) {
        if let Ok(destroy) = self.function::<OnSession>(0xDAD9_CFF8, 0) {
            // SAFETY: a session `open` made.
            unsafe { destroy(session) };
        }
    }

    /// The profile that holds `exe_name`, if one does.
    fn profile_of_exe(&self, session: Session, exe_name: &str) -> Result<Option<Handle>, String> {
        let name = wide(exe_name);
        let mut profile: Handle = std::ptr::null_mut();
        let mut info = zeroed::<Application>();
        info.version = APPLICATION_VER;
        // SAFETY: an open session, a NUL-terminated name, out pointers ours.
        let status = unsafe {
            self.function::<FindApp>(0xEEE5_66B2, 0)?(
                session,
                name.as_ptr(),
                &mut profile,
                &mut *info,
            )
        };
        match status {
            OK => Ok(Some(profile)),
            EXECUTABLE_NOT_FOUND => Ok(None),
            other => check(other, "FindApplicationByName").map(|()| None),
        }
    }

    /// The profile that holds `victory.exe`, if one does.
    fn profile_of(&self, session: Session) -> Result<Option<Handle>, String> {
        self.profile_of_exe(session, EXE)
    }

    /// Finds or creates a driver profile and attaches `exe_name` to it.
    fn ensure_profile_for(
        &self,
        session: Session,
        exe_name: &str,
        profile_name: &str,
    ) -> Result<(Handle, String), String> {
        if let Some(profile) = self.profile_of_exe(session, exe_name)? {
            return Ok((profile, String::new()));
        }
        let mut made = String::new();
        let name = wide(profile_name);
        let mut profile: Handle = std::ptr::null_mut();
        // SAFETY: an open session, a NUL-terminated name, an out pointer ours.
        let found = unsafe {
            self.function::<FindProfile>(0x7E4A_9A0B, 0)?(session, name.as_ptr(), &mut profile)
        };
        if found == PROFILE_NOT_FOUND {
            let mut info = zeroed::<Profile>();
            info.version = PROFILE_VER;
            put(&mut info.name, profile_name);
            info.gpu_support = 1; // GeForce
            // SAFETY: as above, with a filled profile description.
            check(
                unsafe {
                    self.function::<CreateProfile>(0xCC17_6068, 0)?(
                        session,
                        &mut *info,
                        &mut profile,
                    )
                },
                "CreateProfile",
            )?;
            made.push_str("profile made; ");
        } else {
            check(found, "FindProfileByName")?;
        }
        let mut app = zeroed::<Application>();
        app.version = APPLICATION_VER;
        put(&mut app.app_name, exe_name);
        // SAFETY: an open session, a profile of it, a filled application description.
        check(
            unsafe { self.function::<CreateApp>(0x4347_A9DE, 0)?(session, profile, &mut *app) },
            "CreateApplication",
        )?;
        made.push_str(&format!("{exe_name} added; "));
        Ok((profile, made))
    }

    fn get_dword(&self, session: Session, profile: Handle, id: u32) -> Result<Option<u32>, String> {
        let mut setting = dword_setting(id, 0);
        let mut extra = 0u32;
        // SAFETY: an open session, a profile of it, out pointers ours.
        let status = unsafe {
            self.function::<GetSetting>(0xEA99_498D, 0x73BF_8338)?(
                session,
                profile,
                id,
                &mut *setting,
                &mut extra,
            )
        };
        if status == SETTING_NOT_FOUND {
            return Ok(None);
        }
        check(status, "GetSetting")?;
        Ok(Some(u32::from_le_bytes(
            setting.current_value[..4].try_into().expect("4 bytes"),
        )))
    }
}

fn dword_setting(id: u32, value: u32) -> Box<Setting> {
    let mut setting = zeroed::<Setting>();
    setting.version = SETTING_VER;
    setting.id = id;
    setting.kind = 0; // DWORD
    setting.current_value[..4].copy_from_slice(&value.to_le_bytes());
    setting
}

/// Whether Smooth Motion is on for `victory.exe`: `None` when no profile holds it or the setting
/// is not set there (the driver's default, off).
pub fn get() -> Result<Option<bool>, String> {
    let nvapi = Nvapi::load()?;
    let session = nvapi.open()?;
    let result = (|| {
        let Some(profile) = nvapi.profile_of(session)? else {
            return Ok(None);
        };
        let mut setting = dword_setting(SM_ENABLE, 0);
        let mut extra = 0u32;
        // SAFETY: an open session, a profile of it, out pointers ours.
        let status = unsafe {
            nvapi.function::<GetSetting>(0xEA99_498D, 0x73BF_8338)?(
                session,
                profile,
                SM_ENABLE,
                &mut *setting,
                &mut extra,
            )
        };
        if status == SETTING_NOT_FOUND {
            return Ok(None);
        }
        check(status, "GetSetting")?;
        let value = u32::from_le_bytes(setting.current_value[..4].try_into().expect("4 bytes"));
        Ok(Some(value != 0))
    })();
    nvapi.close(session);
    result
}

/// Turns Smooth Motion on or off for `victory.exe`, making its profile first if none holds it.
pub fn set(on: bool) -> Result<String, String> {
    let nvapi = Nvapi::load()?;
    let session = nvapi.open()?;
    let result = (|| {
        let mut made = String::new();
        let profile = match nvapi.profile_of(session)? {
            Some(profile) => profile,
            None => {
                let name = wide(PROFILE);
                let mut profile: Handle = std::ptr::null_mut();
                // SAFETY: an open session, a NUL-terminated name, an out pointer ours.
                let found = unsafe {
                    nvapi.function::<FindProfile>(0x7E4A_9A0B, 0)?(
                        session,
                        name.as_ptr(),
                        &mut profile,
                    )
                };
                if found == PROFILE_NOT_FOUND {
                    let mut info = zeroed::<Profile>();
                    info.version = PROFILE_VER;
                    put(&mut info.name, PROFILE);
                    info.gpu_support = 1; // GeForce
                    // SAFETY: as above, with a filled profile description.
                    check(
                        unsafe {
                            nvapi.function::<CreateProfile>(0xCC17_6068, 0)?(
                                session,
                                &mut *info,
                                &mut profile,
                            )
                        },
                        "CreateProfile",
                    )?;
                    made.push_str("profile made; ");
                } else {
                    check(found, "FindProfileByName")?;
                }
                let mut app = zeroed::<Application>();
                app.version = APPLICATION_VER;
                put(&mut app.app_name, EXE);
                // SAFETY: an open session, a profile of it, a filled application description.
                check(
                    unsafe {
                        nvapi.function::<CreateApp>(0x4347_A9DE, 0)?(session, profile, &mut *app)
                    },
                    "CreateApplication",
                )?;
                made.push_str("victory.exe added; ");
                profile
            }
        };
        let write = nvapi.function::<SetSetting>(0x8A2C_F5F5, 0x577D_D202)?;
        let mut enable = dword_setting(SM_ENABLE, u32::from(on));
        // SAFETY: an open session, a profile of it, a filled setting.
        check(
            unsafe { write(session, profile, &mut *enable, 0, 0) },
            "SetSetting(enable)",
        )?;
        if on {
            let mut apis = dword_setting(SM_APIS, APIS_DX12);
            // SAFETY: as above.
            check(
                unsafe { write(session, profile, &mut *apis, 0, 0) },
                "SetSetting(apis)",
            )?;
        }
        // SAFETY: an open session.
        check(
            unsafe { nvapi.function::<OnSession>(0xFCBC_7E14, 0)?(session) },
            "SaveSettings",
        )?;
        Ok(format!(
            "{made}Smooth Motion {}",
            if on { "on" } else { "off" }
        ))
    })();
    nvapi.close(session);
    result
}

/// Writes `on` into the driver unless it holds it already. Returns what was done, for the log.
pub fn sync(on: bool) -> Result<Option<String>, String> {
    if get()?.unwrap_or(false) == on {
        return Ok(None);
    }
    set(on).map(Some)
}

/// Returns the recommended NVIDIA shader heap limit (MiB) based on VRAM size:
/// - <= 10 GB (6 GB / 8 GB GPUs, e.g. 3070 / 4060): `1024` MiB;
/// - 12 - 20 GB (12 GB / 16 GB GPUs, e.g. 4070 / 4080 / 5080): `2048` MiB;
/// - >= 22 GB (24 GB / 32 GB flagships, e.g. 3090 / 4090 / 5090): `4096` MiB;
/// - Unknown VRAM (0): `None`.
pub fn recommended_shader_heap_mb(vram_bytes: u64) -> Option<u32> {
    let mb = vram_bytes / (1024 * 1024);
    if mb == 0 {
        None
    } else if mb <= 10_239 {
        Some(1024)
    } else if mb <= 21_504 {
        Some(2048)
    } else {
        Some(4096)
    }
}

/// Converts MiB to the NVIDIA DRS DWORD byte value: `0x001ABC0F` is a 32-bit unsigned int,
/// and 4096 MiB (`2^32`) overflows `u32` by 1 byte, so cap at 1 MiB page-aligned `0xFFF0_0000` (4095 MiB) to prevent wrapping to zero.
pub fn shader_heap_bytes_of(mb: u32) -> Option<u32> {
    if mb == 0 {
        None
    } else if mb >= 4096 {
        Some(0xFFF0_0000)
    } else {
        mb.checked_shl(20)
    }
}

/// Reads the current shader heap size (MiB) in the NVIDIA driver profile for `larp.exe` (falling back to `victory.exe`).
/// Returns `Ok(None)` when unset (uses the driver default of 512 MiB).
pub fn get_shader_heap_mb() -> Result<Option<u32>, String> {
    let nvapi = Nvapi::load()?;
    let session = nvapi.open()?;
    let result = (|| {
        for exe in [LARP_EXE, EXE] {
            if let Some(profile) = nvapi.profile_of_exe(session, exe)?
                && let Some(bytes) = nvapi.get_dword(session, profile, SHADER_HEAP_SETTING)?
                && bytes > 0
            {
                let mb = bytes >> 20;
                return Ok(Some(if mb >= 4095 { 4096 } else { mb }));
            }
        }
        Ok(None)
    })();
    nvapi.close(session);
    result
}

/// Some tweaking tools or older Profile Inspector builds mark `nvdrsdb0.bin`/`nvdrsdb1.bin` read-only,
/// causing `NvAPI_DRS_SaveSettings` to return `-175` even when elevated; clear read-only before writing.
fn clear_nv_drs_readonly() {
    let dir = std::path::Path::new(r"C:\ProgramData\NVIDIA Corporation\Drs");
    for name in ["nvdrsdb0.bin", "nvdrsdb1.bin", "nvdrssel.bin"] {
        let p = dir.join(name);
        if let Ok(meta) = std::fs::metadata(&p) {
            let mut perms = meta.permissions();
            if perms.readonly() {
                perms.set_readonly(false);
                let _ = std::fs::set_permissions(&p, perms);
            }
        }
    }
}

/// Sets the NVIDIA shader heap (`0x001ABC0F`) to `mb` MiB for `larp.exe` (and `victory.exe` if its profile exists).
pub fn set_shader_heap_mb(mb: u32) -> Result<String, String> {
    clear_nv_drs_readonly();
    let bytes = shader_heap_bytes_of(mb)
        .ok_or_else(|| format!("invalid shader heap size: {mb} MiB"))?;
    let nvapi = Nvapi::load()?;
    let session = nvapi.open()?;
    let result = (|| {
        let (profile, made) = nvapi.ensure_profile_for(session, LARP_EXE, SHADER_HEAP_PROFILE)?;
        let write = nvapi.function::<SetSetting>(0x8A2C_F5F5, 0x577D_D202)?;
        let mut setting = dword_setting(SHADER_HEAP_SETTING, bytes);
        // SAFETY: an open session, a profile of it, a filled setting.
        check(
            unsafe { write(session, profile, &mut *setting, 0, 0) },
            "SetSetting(shader_heap)",
        )?;
        // If `victory.exe` has its own driver profile, mirror the limit to cover both launch paths.
        if let Some(v_profile) = nvapi.profile_of_exe(session, EXE)?
            && v_profile != profile
        {
            let mut v_setting = dword_setting(SHADER_HEAP_SETTING, bytes);
            let _ = unsafe { write(session, v_profile, &mut *v_setting, 0, 0) };
        }
        // SAFETY: an open session.
        check(
            unsafe { nvapi.function::<OnSession>(0xFCBC_7E14, 0)?(session) },
            "SaveSettings",
        )?;
        Ok(format!("{made}NVIDIA shader heap set to {mb} MiB"))
    })();
    nvapi.close(session);
    result
}

/// Automatically sets the NVIDIA shader heap based on local VRAM (1024 MiB for <= 8 GB, 2048 MiB for 12-16 GB+);
/// skips writing if the driver is already at or above the target.
/// On success, also writes `bin\shader-heap.txt` so the `victory.exe` shim does not re-prompt for elevation.
pub fn sync_shader_heap(
    vram_bytes: u64,
    bin_dir: Option<&std::path::Path>,
) -> Result<Option<String>, String> {
    let Some(want) = recommended_shader_heap_mb(vram_bytes) else {
        return Ok(None);
    };
    let current = get_shader_heap_mb()?;
    if current.is_some_and(|cur| cur >= want) {
        if let Some(dir) = bin_dir {
            let marker = dir.join("shader-heap.txt");
            if !marker.is_file() {
                let _ = std::fs::write(marker, want.to_string());
            }
        }
        return Ok(None);
    }
    let msg = set_shader_heap_mb(want)?;
    if let Some(dir) = bin_dir {
        let _ = std::fs::write(dir.join("shader-heap.txt"), want.to_string());
    }
    Ok(Some(format!(
        "{msg} (tuned for {} GB VRAM to prevent 0x887A0005 device lost)",
        crate::specs::round_gb(vram_bytes)
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The sizes NVAPI checks through the version words; the same as Profile Inspector's.
    #[test]
    fn the_structures_have_nvapis_sizes() {
        assert_eq!(size_of::<Profile>(), 4116);
        assert_eq!(size_of::<Application>(), 20492);
        assert_eq!(size_of::<Setting>(), 12320);
    }

    /// Reads the driver only (no write); skipped where there is no NVIDIA driver.
    #[test]
    fn reading_the_driver_works_where_there_is_one() {
        if Nvapi::load().is_err() {
            return;
        }
        get().expect("read the Smooth Motion setting");
        get_shader_heap_mb().expect("read the NVIDIA shader heap setting");
    }

    #[test]
    fn shader_heap_scales_with_vram_tier() {
        assert_eq!(recommended_shader_heap_mb(0), None);
        assert_eq!(recommended_shader_heap_mb(6u64 << 30), Some(1024));
        // 8 GB GPUs often report ~8017 MiB via DXGI
        assert_eq!(recommended_shader_heap_mb(8017u64 << 20), Some(1024));
        assert_eq!(recommended_shader_heap_mb(8u64 << 30), Some(1024));
        assert_eq!(recommended_shader_heap_mb(12u64 << 30), Some(2048));
        assert_eq!(recommended_shader_heap_mb(16u64 << 30), Some(2048));
        assert_eq!(recommended_shader_heap_mb(24u64 << 30), Some(4096));
        assert_eq!(recommended_shader_heap_mb(32u64 << 30), Some(4096));
        assert_eq!(shader_heap_bytes_of(1024), Some(0x4000_0000));
        assert_eq!(shader_heap_bytes_of(2048), Some(0x8000_0000));
        assert_eq!(shader_heap_bytes_of(4096), Some(0xFFF0_0000));
    }
}
