//! Applies an NVIDIA driver profile setting for the engine via NVAPI DRS.
//!
//! Sets `0x001ABC0F` (Experimental shader heap VA reservation) from the driver default
//! (512 MB on DX12) to 1 GB (`0x40000000`), bound to the engine executable.
//! Translated console shaders make the shader heap much larger than native PC games, so the
//! default 512 MB VA quota can trigger device loss and crashes.
//!
//! `TARGET_EXE` is the process actually calling D3D12 (NVIDIA profiles match by exe name).

use std::ffi::c_void;

/// `NvAPI_Status::NVAPI_OK`.
const OK: i32 = 0;

/// `0x001ABC0F`: shader heap VA space quota (bytes, multiple of 64 KB).
pub const SETTING_SHADER_HEAP_VA: u32 = 0x001A_BC0F;
/// Default: driver-chosen (512 MB on DX12, 256 MB on DX11).
pub const SHADER_HEAP_DEFAULT: u32 = 0x0000_0000;
/// Community recommended value: 1 GB.
pub const SHADER_HEAP_1GB: u32 = 0x4000_0000;
/// Larger tier for systems with ample VRAM/VA headroom.
pub const SHADER_HEAP_2GB: u32 = 0x8000_0000;
/// DX12 default (512 MB), shown in the UI for comparison.
pub const SHADER_HEAP_DX12_DEFAULT: u32 = 0x2000_0000;

/// Target process name matched by the NVIDIA driver profile.
pub const TARGET_EXE: &str = "JiangCheVI.exe";

/// `NVDRS_SETTING_UNION`: sized for the largest member (`NVDRS_BINARY_SETTING`, 4100 bytes).
/// Sizing it to a DWORD causes the driver to reject the struct with -9 (incompatible version).
#[repr(C)]
#[derive(Clone, Copy)]
struct SettingValue {
    /// `u32PredefinedValue` / `u32CurrentValue`
    dword: u32,
    /// Remaining bytes of `NVDRS_BINARY_SETTING` (unused for DWORD settings).
    rest: [u8; BINARY_SETTING_LEN - 4],
}

/// Size of `NVDRS_BINARY_SETTING`: `valueLength` (4) + `valueData[4096]`.
const BINARY_SETTING_LEN: usize = 4 + 4096;

impl Default for SettingValue {
    fn default() -> Self {
        SettingValue {
            dword: 0,
            rest: [0; BINARY_SETTING_LEN - 4],
        }
    }
}

/// `NVDRS_SETTING`: matches `_NVDRS_SETTING_V1` in `nvapi.h`.
#[repr(C)]
struct Setting {
    version: u32,
    setting_name: [u16; NAME_LEN],
    setting_id: u32,
    setting_type: u32,
    setting_location: u32,
    is_current_predefined: u32,
    is_predefined_valid: u32,
    predefined_value: SettingValue,
    current_value: SettingValue,
}

/// `NVAPI_UNICODE_STRING_MAX`: 2048 UTF-16 code units.
const NAME_LEN: usize = 2048;
/// `NVDRS_SETTING_TYPE::NVDRS_DWORD_TYPE`.
const DWORD_TYPE: u32 = 0;
/// `NVDRS_SETTING_LOCATION::NVDRS_CURRENT_PROFILE_LOCATION`.
const CURRENT_PROFILE_LOCATION: u32 = 0;

impl Setting {
    fn dword(id: u32, value: u32) -> Setting {
        Setting {
            // MAKE_NVAPI_VERSION(NVDRS_SETTING, 1): struct size | (1 << 16).
            version: (std::mem::size_of::<Setting>() as u32) | (1 << 16),
            setting_name: [0; NAME_LEN],
            setting_id: id,
            setting_type: DWORD_TYPE,
            setting_location: CURRENT_PROFILE_LOCATION,
            is_current_predefined: 0,
            is_predefined_valid: 0,
            predefined_value: SettingValue::default(),
            current_value: SettingValue {
                dword: value,
                ..SettingValue::default()
            },
        }
    }
}

/// `NVDRS_PROFILE`: matches `NvApiDriverSettings.h`.
#[repr(C)]
struct ProfileInfo {
    version: u32,
    profile_name: [u16; NAME_LEN],
    gpu_support: u32,
    is_predefined: u32,
    num_of_apps: u32,
    num_of_settings: u32,
}

/// `NVDRS_APPLICATION_V4`: matches `nvapi.h` (adds `commandLine` vs V3; omitting it returns -9).
#[repr(C)]
struct Application {
    version: u32,
    is_predefined: u32,
    app_name: [u16; NAME_LEN],
    user_friendly_name: [u16; NAME_LEN],
    launcher: [u16; NAME_LEN],
    file_in_folder: [u16; NAME_LEN],
    /// `isMetro:1, isCommandLine:1, reserved:30`
    flags: u32,
    command_line: [u16; NAME_LEN],
}

impl Application {
    /// Constructs an empty `NVDRS_APPLICATION_V4`.
    fn new() -> Application {
        Application {
            version: (std::mem::size_of::<Application>() as u32) | (4 << 16),
            is_predefined: 0,
            app_name: [0; NAME_LEN],
            user_friendly_name: [0; NAME_LEN],
            launcher: [0; NAME_LEN],
            file_in_folder: [0; NAME_LEN],
            flags: 0,
            command_line: [0; NAME_LEN],
        }
    }

    fn for_exe() -> Application {
        let mut app = Application::new();
        wide(TARGET_EXE, &mut app.app_name);
        wide("larp (GTA VI)", &mut app.user_friendly_name);
        app
    }
}


fn wide(name: &str, into: &mut [u16; NAME_LEN]) {
    for (i, unit) in name.encode_utf16().take(NAME_LEN - 1).enumerate() {
        into[i] = unit;
    }
}

/// Entry point into NVAPI: resolves function pointers via `nvapi_QueryInterface`.
struct Nvapi {
    lib: *mut c_void,
    query: unsafe extern "C" fn(u32) -> *mut c_void,
}

// Driver function table is static; handles are used on the calling thread only.
unsafe impl Send for Nvapi {}
unsafe impl Sync for Nvapi {}

/// NVAPI function IDs for `NvAPI_QueryInterface` (from `nvapi.h`).
const ID_INITIALIZE: u32 = 0x0150_E828;
const ID_DRS_CREATE_SESSION: u32 = 0x0694_D52E;
const ID_DRS_DESTROY_SESSION: u32 = 0xDAD9_CFF8;
const ID_DRS_LOAD_SETTINGS: u32 = 0x375D_BD6B;
const ID_DRS_SAVE_SETTINGS: u32 = 0xFCBC_7E14;
const ID_DRS_GET_BASE_PROFILE: u32 = 0xDA84_66A0;
const ID_DRS_SET_SETTING: u32 = 0x577D_D202;
const ID_DRS_GET_SETTING: u32 = 0x73BF_8338;
const ID_DRS_CREATE_PROFILE: u32 = 0xCC17_6068;
const ID_DRS_FIND_PROFILE_BY_NAME: u32 = 0x7E4A_9A0B;
const ID_DRS_GET_PROFILE_INFO: u32 = 0x61CD_6FD6;
const ID_DRS_FIND_APPLICATION_BY_NAME: u32 = 0xEEE5_66B2;
const ID_DRS_CREATE_APPLICATION: u32 = 0x4347_A9DE;


type FnInit = unsafe extern "C" fn() -> i32;
type FnCreateSession = unsafe extern "C" fn(*mut *mut c_void) -> i32;
type FnDestroySession = unsafe extern "C" fn(*mut c_void) -> i32;
type FnLoad = unsafe extern "C" fn(*mut c_void) -> i32;
type FnSave = unsafe extern "C" fn(*mut c_void) -> i32;
type FnGetBase = unsafe extern "C" fn(*mut c_void, *mut *mut c_void) -> i32;
type FnSetSetting = unsafe extern "C" fn(*mut c_void, *mut c_void, *const Setting) -> i32;
type FnGetSetting = unsafe extern "C" fn(*mut c_void, *mut c_void, u32, *mut Setting) -> i32;
type FnCreateProfile = unsafe extern "C" fn(*mut c_void, *const ProfileInfo, *mut *mut c_void) -> i32;
type FnFindProfile = unsafe extern "C" fn(*mut c_void, *const u16, *mut *mut c_void) -> i32;
type FnGetProfileInfo = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut ProfileInfo) -> i32;
type FnCreateApplication = unsafe extern "C" fn(*mut c_void, *mut c_void, *const Application) -> i32;
type FnFindApplication = unsafe extern "C" fn(*mut c_void, *const u16, *mut *mut c_void, *mut Application) -> i32;

impl Nvapi {
    /// Loads and initializes `nvapi64.dll` (returns an error on non-NVIDIA systems).
    fn open() -> Result<Nvapi, String> {
        use windows::core::PCWSTR;
        use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
        let name: Vec<u16> = "nvapi64.dll\0".encode_utf16().collect();
        let lib = unsafe { LoadLibraryW(PCWSTR(name.as_ptr())) };
        let lib = match lib {
            Ok(handle) => handle,
            Err(_) => return Err("nvapi64.dll not found (non-NVIDIA GPU)".to_string()),
        };
        let lib = lib.0 as *mut c_void;
        let entry = b"nvapi_QueryInterface\0";
        let module = windows::Win32::Foundation::HMODULE(lib);
        let query = unsafe { GetProcAddress(module, windows::core::PCSTR(entry.as_ptr())) };
        let query = match query {
            Some(f) => f as *mut c_void,
            None => return Err("nvapi_QueryInterface not found in nvapi64.dll".to_string()),
        };
        if query.is_null() {
            return Err("nvapi_QueryInterface not found in nvapi64.dll".to_string());
        }
        let query: unsafe extern "C" fn(u32) -> *mut c_void = unsafe { std::mem::transmute(query) };
        let init = unsafe { query(ID_INITIALIZE) };
        if init.is_null() {
            return Err("Failed to resolve NvAPI_Initialize".to_string());
        }
        let init: FnInit = unsafe { std::mem::transmute(init) };
        let status = unsafe { init() };
        if status != OK {
            return Err(format!("NvAPI_Initialize returned {status}"));
        }
        Ok(Nvapi { lib, query })
    }

    fn get<T>(&self, id: u32) -> Result<T, String> {
        let p = unsafe { (self.query)(id) };
        if p.is_null() {
            return Err(format!("NVAPI did not export {id:#010x}"));
        }
        Ok(unsafe { std::mem::transmute_copy::<*mut c_void, T>(&p) })
    }
}

impl Drop for Nvapi {
    fn drop(&mut self) {
        // Do not unload: driver function pointers may still be referenced after the session.
        let _ = self.lib;
    }
}

/// Result of applying the driver setting (for UI and logging).
#[derive(Clone, Debug, PartialEq)]
pub struct Applied {
    /// Profile modified (`TARGET_EXE` or the base profile).
    pub profile: String,
    /// Value written.
    pub value: u32,
    /// Value read back from the driver (should match `value`).
    pub read_back: u32,
}

/// Writes the shader heap VA quota to the engine's NVIDIA driver profile and saves it.
///
/// Creates the profile if missing (equivalent to NVIDIA Profile Inspector).
pub fn set_shader_heap(value: u32) -> Result<Applied, String> {
    if value != 0 && value % 0x1_0000 != 0 {
        return Err(format!("{value:#x} is not a multiple of 64 KB"));
    }
    let nv = Nvapi::open()?;
    let create_session: FnCreateSession = nv.get(ID_DRS_CREATE_SESSION)?;
    let destroy: FnDestroySession = nv.get(ID_DRS_DESTROY_SESSION)?;
    let load: FnLoad = nv.get(ID_DRS_LOAD_SETTINGS)?;
    let save: FnSave = nv.get(ID_DRS_SAVE_SETTINGS)?;
    let get_base: FnGetBase = nv.get(ID_DRS_GET_BASE_PROFILE)?;
    let set_setting: FnSetSetting = nv.get(ID_DRS_SET_SETTING)?;

    let mut session: *mut c_void = std::ptr::null_mut();
    let status = unsafe { create_session(&mut session) };
    if status != OK {
        return Err(format!("NvAPI_DRS_CreateSession returned {status}"));
    }
    let result = (|| -> Result<Applied, String> {
        let status = unsafe { load(session) };
        if status != OK {
            return Err(format!("NvAPI_DRS_LoadSettings returned {status}"));
        }
        let (profile_handle, name) = match find_or_make_larp_profile(&nv, session) {
            Ok(pair) => pair,
            Err(_) => {
                // Fall back to the base profile if a dedicated profile cannot be created.
                let mut base: *mut c_void = std::ptr::null_mut();
                let status = unsafe { get_base(session, &mut base) };
                if status != OK {
                    return Err(format!("NvAPI_DRS_GetBaseProfile returned {status}"));
                }
                (base, "Base profile (global)".to_string())
            }
        };
        // `0x001ABC0F` is an experimental setting omitted from the standard table (GetSetting returns -160).
        // Write it directly using the header layout, matching Profile Inspector.
        let mut setting = Setting::dword(SETTING_SHADER_HEAP_VA, value);
        setting.current_value.dword = value;
        let status = unsafe { set_setting(session, profile_handle, &setting) };
        if status != OK {
            return Err(format!("NvAPI_DRS_SetSetting returned {status}"));
        }
        let status = unsafe { save(session) };
        if status != OK {
            return Err(match status {
                // -175: writing the driver profile store requires administrator privileges.
                -175 => "Administrator privileges required to save NVIDIA driver settings; launch the executable directly".to_string(),
                other => format!("NvAPI_DRS_SaveSettings returned {other}"),
            });
        }
        let read_back = read_setting(&nv, session, profile_handle).unwrap_or(0);
        Ok(Applied {
            profile: name,
            value,
            read_back,
        })
    })();
    unsafe { destroy(session) };
    result
}

/// Finds or creates the driver profile bound to `TARGET_EXE`.
///
/// Matches NVIDIA Profile Inspector order: check `DRS_FindApplicationByName` first, then create.
fn find_or_make_larp_profile(nv: &Nvapi, session: *mut c_void) -> Result<(*mut c_void, String), String> {
    let find_app: FnFindApplication = nv.get(ID_DRS_FIND_APPLICATION_BY_NAME)?;
    let create_app: FnCreateApplication = nv.get(ID_DRS_CREATE_APPLICATION)?;
    let find_profile: FnFindProfile = nv.get(ID_DRS_FIND_PROFILE_BY_NAME)?;
    let create_profile: FnCreateProfile = nv.get(ID_DRS_CREATE_PROFILE)?;
    let get_info: FnGetProfileInfo = nv.get(ID_DRS_GET_PROFILE_INFO)?;

    let mut wanted: [u16; NAME_LEN] = [0; NAME_LEN];
    wide(TARGET_EXE, &mut wanted);

    // 1) Reuse any existing profile that already owns `TARGET_EXE`.
    let mut profile: *mut c_void = std::ptr::null_mut();
    let mut found = Application::new();
    let status = unsafe { find_app(session, wanted.as_ptr(), &mut profile, &mut found) };
    if status == OK && !profile.is_null() {
        return Ok((profile, TARGET_EXE.to_string()));
    }

    // 2) Otherwise look up a profile with the same name.
    let status = unsafe { find_profile(session, wanted.as_ptr(), &mut profile) };
    if status == OK && !profile.is_null() {
        // Profile exists without the exe attached: add it so the profile matches the process.
        let app = Application::for_exe();
        let status = unsafe { create_app(session, profile, &app) };
        // -2 = already present, treat as success.
        if status != OK && status != -2 {
            return Err(format!("NvAPI_DRS_CreateApplication returned {status}"));
        }
        return Ok((profile, TARGET_EXE.to_string()));
    }

    // 3) Neither exists: create the profile and attach `TARGET_EXE`.
    let mut info = ProfileInfo {
        version: (std::mem::size_of::<ProfileInfo>() as u32) | (1 << 16),
        profile_name: [0; NAME_LEN],
        gpu_support: 0,
        is_predefined: 0,
        num_of_apps: 0,
        num_of_settings: 0,
    };
    wide(TARGET_EXE, &mut info.profile_name);
    let status = unsafe { create_profile(session, &info, &mut profile) };
    if status != OK || profile.is_null() {
        return Err(format!("NvAPI_DRS_CreateProfile returned {status}"));
    }
    let app = Application::for_exe();
    let status = unsafe { create_app(session, profile, &app) };
    if status != OK {
        return Err(format!("NvAPI_DRS_CreateApplication returned {status}"));
    }
    // Read back once to confirm the driver accepted the profile.
    let mut back = ProfileInfo {
        version: (std::mem::size_of::<ProfileInfo>() as u32) | (1 << 16),
        profile_name: [0; NAME_LEN],
        gpu_support: 0,
        is_predefined: 0,
        num_of_apps: 0,
        num_of_settings: 0,
    };
    let status = unsafe { get_info(session, profile, &mut back) };
    if status != OK {
        return Err(format!("NvAPI_DRS_GetProfileInfo returned {status}"));
    }
    Ok((profile, TARGET_EXE.to_string()))
}

/// Reads back the written setting to confirm it took effect.
fn read_setting(nv: &Nvapi, session: *mut c_void, profile: *mut c_void) -> Option<u32> {
    let get: FnGetSetting = nv.get(ID_DRS_GET_SETTING).ok()?;
    let mut setting = Setting::dword(SETTING_SHADER_HEAP_VA, 0);
    let status = unsafe { get(session, profile, SETTING_SHADER_HEAP_VA, &mut setting) };
    (status == OK).then_some(setting.current_value.dword)
}

/// Checks whether `nvapi64.dll` is present on this machine.
pub fn present() -> bool {
    let system = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    std::path::Path::new(&system).join("System32").join("nvapi64.dll").is_file()
}

/// Human-readable label for a shader heap VA value.
pub fn label(value: u32) -> &'static str {
    match value {
        SHADER_HEAP_DEFAULT => "Driver default (DX12 512 MB)",
        SHADER_HEAP_DX12_DEFAULT => "512 MB (DX12 default)",
        SHADER_HEAP_1GB => "1 GB",
        SHADER_HEAP_2GB => "2 GB",
        _ => "Custom",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_setting_is_the_one_the_profile_inspector_writes() {
        assert_eq!(SETTING_SHADER_HEAP_VA, 0x001A_BC0F, "the id Profile Inspector shows");
        assert_eq!(SHADER_HEAP_1GB, 1024 * 1024 * 1024);
        assert_eq!(SHADER_HEAP_DX12_DEFAULT, 512 * 1024 * 1024);
        assert_eq!(SHADER_HEAP_2GB % 0x1_0000, 0);
    }

    #[test]
    fn the_setting_layout_is_the_headers() {
        // version (4) + name (4096) + id/type/location/flags (20) + two 4100-byte unions.
        // The union cannot be sized to a DWORD alone (that causes error -9).
        assert_eq!(std::mem::size_of::<SettingValue>(), 4100);
        assert_eq!(std::mem::size_of::<Setting>(), 4 + 4096 + 20 + 2 * 4100, "12320, as the header's sizeof");
        assert_eq!(std::mem::align_of::<Setting>(), 4);
        let s = Setting::dword(SETTING_SHADER_HEAP_VA, SHADER_HEAP_1GB);
        assert_eq!(s.version & 0xffff, std::mem::size_of::<Setting>() as u32, "the size in the low bits");
        assert_eq!(s.version >> 16, 1, "the version in the high bits");
        assert_eq!(s.setting_type, 0, "NVDRS_DWORD_TYPE");
        assert_eq!(s.current_value.dword, SHADER_HEAP_1GB);
        assert_eq!(s.predefined_value.dword, 0);
    }

    #[test]
    fn the_application_layout_is_v4() {
        // version (4) + isPredefined (4) + four 4096-byte names + flags (4) + commandLine (4096).
        assert_eq!(std::mem::size_of::<Application>(), 4 + 4 + 4 * 4096 + 4 + 4096);
        let a = Application::for_exe();
        assert_eq!(a.version & 0xffff, std::mem::size_of::<Application>() as u32);
        assert_eq!(a.version >> 16, 4, "V4");
        assert_eq!(a.flags, 0, "not a Metro app, no command line");
    }

    #[test]
    fn a_size_that_is_not_a_whole_64_k_is_refused() {
        let e = set_shader_heap(1234).unwrap_err();
        assert!(e.contains("64 KB"), "{e}");
    }

    #[test]
    fn the_labels_say_what_the_values_mean() {
        assert_eq!(label(SHADER_HEAP_1GB), "1 GB");
        assert_eq!(label(SHADER_HEAP_DEFAULT), "Driver default (DX12 512 MB)");
    }

    #[test]
    fn the_profile_name_is_the_process_name() {
        assert_eq!(TARGET_EXE, "JiangCheVI.exe");
        let mut buf = [0u16; NAME_LEN];
        wide(TARGET_EXE, &mut buf);
        let want: Vec<u16> = "JiangCheVI.exe".encode_utf16().collect();
        assert_eq!(&buf[..want.len()], &want[..]);
        assert_eq!(buf[want.len()], 0, "the name ends with a 0");
    }
}
