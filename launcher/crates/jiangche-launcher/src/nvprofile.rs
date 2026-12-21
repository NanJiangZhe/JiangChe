//! NVIDIA Driver Profile (NVAPI DRS) helper.
//!
//! Creates/updates a dedicated NVIDIA profile for `jiangchevi.exe` with
//! Resizable BAR enabled (`0x000F00BA / 0x000F00BB / 0x000F00FF`) and ensures
//! the global NVIDIA shader disk cache cap (`0x00AC8497`) is at least 10 GB
//! (without ever downgrading users who already selected a larger cap or
//! Unlimited `0xFFFFFFFF`).
//!
//! Everything is loaded dynamically from `nvapi64.dll` and fails silently on
//! non-NVIDIA GPUs or non-elevated accounts where DRS save returns access
//! denied, so game launch is never blocked.

use std::ffi::c_void;
use std::mem::size_of;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::core::{PCWSTR, s};

const NVAPI_OK: i32 = 0;
const NVAPI_PROFILE_NOT_FOUND: i32 = -163;
const NVAPI_EXECUTABLE_ALREADY_IN_USE: i32 = -167;

// NVAPI QueryInterface function IDs (verified against NVAPI SDK / DRS).
const ID_INITIALIZE: u32 = 0x0150_E828;
const ID_DRS_CREATE_SESSION: u32 = 0x0694_D52E;
const ID_DRS_LOAD_SETTINGS: u32 = 0x375D_BD6B;
const ID_DRS_SAVE_SETTINGS: u32 = 0xFCBC_7E14;
const ID_DRS_DESTROY_SESSION: u32 = 0xDAD9_CFF8;
const ID_DRS_GET_BASE_PROFILE: u32 = 0xDA84_66A0;
const ID_DRS_FIND_PROFILE_BY_NAME: u32 = 0x7E4A_9A0B;
const ID_DRS_CREATE_PROFILE: u32 = 0xCC17_6068;
const ID_DRS_CREATE_APPLICATION: u32 = 0x4347_A9DE;
const ID_DRS_GET_SETTING: u32 = 0x73BF_8338;
const ID_DRS_SET_SETTING: u32 = 0x577D_D202;

// NVIDIA DRS setting IDs.
const SETTING_RBAR_FEATURE: u32 = 0x000F_00BA;
const SETTING_RBAR_OPTIONS: u32 = 0x000F_00BB;
const SETTING_RBAR_SIZE_LIMIT: u32 = 0x000F_00FF;
const SETTING_SHADER_CACHE_MAX_SIZE: u32 = 0x00AC_8497;

const RBAR_ENABLED: u32 = 1;
const RBAR_SIZE_LIMIT_1GB: u32 = 0x4000_0000;
/// 10 GB in MiB — keeps the driver shader cache from thrashing on GTA VI.
const SHADER_CACHE_MIN_MIB: u32 = 10_240;
const SHADER_CACHE_UNLIMITED: u32 = 0xFFFF_FFFF;

const NVDRS_DWORD_TYPE: u32 = 0;
const NVDRS_UNICODE_MAX: usize = 2048;
/// Union size of `NVDRS_SETTING_VALUES` (`u32 length` + `[u8; 4096]`).
const NVDRS_VALUE_UNION_BYTES: usize = 4100;

const PROFILE_NAME: &str = "JiangChe GTA VI";
const ENGINE_EXE_NAME: &str = "jiangchevi.exe";

const fn nvapi_version(struct_bytes: usize, version: u32) -> u32 {
    (struct_bytes as u32) | (version << 16)
}

#[repr(C)]
struct NvDrsProfileV1 {
    version: u32,
    profile_name: [u16; NVDRS_UNICODE_MAX],
    gpu_support: u32,
    is_predefined: u32,
    num_of_apps: u32,
    num_of_settings: u32,
}

#[repr(C)]
struct NvDrsApplicationV1 {
    version: u32,
    is_predefined: u32,
    app_name: [u16; NVDRS_UNICODE_MAX],
    user_friendly_name: [u16; NVDRS_UNICODE_MAX],
    launcher: [u16; NVDRS_UNICODE_MAX],
}

#[repr(C)]
struct NvDrsSettingV1 {
    version: u32,
    setting_name: [u16; NVDRS_UNICODE_MAX],
    setting_id: u32,
    setting_type: u32,
    setting_location: u32,
    is_current_predefined: u32,
    is_predefined_valid: u32,
    predefined_value: [u8; NVDRS_VALUE_UNION_BYTES],
    current_value: [u8; NVDRS_VALUE_UNION_BYTES],
}

fn write_utf16(dst: &mut [u16; NVDRS_UNICODE_MAX], text: &str) {
    dst.fill(0);
    for (slot, unit) in dst.iter_mut().zip(text.encode_utf16()).take(NVDRS_UNICODE_MAX - 1) {
        *slot = unit;
    }
}

fn read_u32_le(buf: &[u8; NVDRS_VALUE_UNION_BYTES]) -> u32 {
    u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]])
}

fn write_u32_le(buf: &mut [u8; NVDRS_VALUE_UNION_BYTES], v: u32) {
    buf.fill(0);
    buf[..4].copy_from_slice(&v.to_le_bytes());
}

type QueryInterfaceFn = unsafe extern "C" fn(u32) -> *const c_void;
type InitFn = unsafe extern "C" fn() -> i32;
type CreateSessionFn = unsafe extern "C" fn(*mut *mut c_void) -> i32;
type SessionOnlyFn = unsafe extern "C" fn(*mut c_void) -> i32;
type GetBaseProfileFn = unsafe extern "C" fn(*mut c_void, *mut *mut c_void) -> i32;
type FindProfileByNameFn =
    unsafe extern "C" fn(*mut c_void, *mut u16, *mut *mut c_void) -> i32;
type CreateProfileFn =
    unsafe extern "C" fn(*mut c_void, *mut NvDrsProfileV1, *mut *mut c_void) -> i32;
type CreateAppFn =
    unsafe extern "C" fn(*mut c_void, *mut c_void, *mut NvDrsApplicationV1) -> i32;
type GetSettingFn =
    unsafe extern "C" fn(*mut c_void, *mut c_void, u32, *mut NvDrsSettingV1) -> i32;
type SetSettingFn =
    unsafe extern "C" fn(*mut c_void, *mut c_void, *mut NvDrsSettingV1) -> i32;

/// Spawns a one-shot background thread (once per launcher session) to configure
/// the NVIDIA DRS profile for `jiangchevi.exe` (ReBAR ON + >=10 GB global shader
/// cache). Safe no-op on AMD/Intel or if NVIDIA DRS denies write access.
pub fn ensure_nvidia_profile_async() {
    static RAN: AtomicBool = AtomicBool::new(false);
    if RAN.swap(true, Ordering::Relaxed) {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("nvprofile".into())
        .spawn(|| {
            let _ = apply_nvidia_profile();
        });
}

fn apply_nvidia_profile() -> Result<bool, i32> {
    unsafe {
        let dll_wide: Vec<u16> = "nvapi64.dll\0".encode_utf16().collect();
        let module = LoadLibraryW(PCWSTR(dll_wide.as_ptr())).map_err(|_| -1)?;
        let qi_ptr = GetProcAddress(module, s!("nvapi_QueryInterface")).ok_or(-2)?;
        let qi: QueryInterfaceFn = std::mem::transmute(qi_ptr);

        macro_rules! load_fn {
            ($id:expr, $ty:ty) => {{
                let p = qi($id);
                if p.is_null() {
                    return Err(-3);
                }
                std::mem::transmute::<*const c_void, $ty>(p)
            }};
        }

        let nv_init = load_fn!(ID_INITIALIZE, InitFn);
        let drs_create = load_fn!(ID_DRS_CREATE_SESSION, CreateSessionFn);
        let drs_load = load_fn!(ID_DRS_LOAD_SETTINGS, SessionOnlyFn);
        let drs_save = load_fn!(ID_DRS_SAVE_SETTINGS, SessionOnlyFn);
        let drs_destroy = load_fn!(ID_DRS_DESTROY_SESSION, SessionOnlyFn);
        let drs_base = load_fn!(ID_DRS_GET_BASE_PROFILE, GetBaseProfileFn);
        let drs_find = load_fn!(ID_DRS_FIND_PROFILE_BY_NAME, FindProfileByNameFn);
        let drs_create_prof = load_fn!(ID_DRS_CREATE_PROFILE, CreateProfileFn);
        let drs_create_app = load_fn!(ID_DRS_CREATE_APPLICATION, CreateAppFn);
        let drs_get = load_fn!(ID_DRS_GET_SETTING, GetSettingFn);
        let drs_set = load_fn!(ID_DRS_SET_SETTING, SetSettingFn);

        let st = nv_init();
        if st != NVAPI_OK {
            return Err(st);
        }

        let mut session: *mut c_void = std::ptr::null_mut();
        let st = drs_create(&mut session);
        if st != NVAPI_OK || session.is_null() {
            return Err(st);
        }

        struct SessionGuard(*mut c_void, SessionOnlyFn);
        impl Drop for SessionGuard {
            fn drop(&mut self) {
                unsafe {
                    let _ = (self.1)(self.0);
                }
            }
        }
        let _guard = SessionGuard(session, drs_destroy);

        let st = drs_load(session);
        if st != NVAPI_OK {
            return Err(st);
        }

        let mut dirty = false;

        // 1. Find or create dedicated profile for JiangChe GTA VI.
        let mut prof_name_buf = [0u16; NVDRS_UNICODE_MAX];
        write_utf16(&mut prof_name_buf, PROFILE_NAME);
        let mut profile: *mut c_void = std::ptr::null_mut();
        let find_st = drs_find(session, prof_name_buf.as_mut_ptr(), &mut profile);
        if find_st == NVAPI_PROFILE_NOT_FOUND || profile.is_null() {
            let mut info = Box::new(NvDrsProfileV1 {
                version: nvapi_version(size_of::<NvDrsProfileV1>(), 1),
                profile_name: prof_name_buf,
                gpu_support: 1, // GeForce
                is_predefined: 0,
                num_of_apps: 0,
                num_of_settings: 0,
            });
            let st = drs_create_prof(session, info.as_mut(), &mut profile);
            if st != NVAPI_OK || profile.is_null() {
                return Err(st);
            }
            dirty = true;
        } else if find_st != NVAPI_OK {
            return Err(find_st);
        }

        // 2. Bind `jiangchevi.exe` to the profile (ignore if already bound).
        let mut app = Box::new(NvDrsApplicationV1 {
            version: nvapi_version(size_of::<NvDrsApplicationV1>(), 1),
            is_predefined: 0,
            app_name: [0u16; NVDRS_UNICODE_MAX],
            user_friendly_name: [0u16; NVDRS_UNICODE_MAX],
            launcher: [0u16; NVDRS_UNICODE_MAX],
        });
        write_utf16(&mut app.app_name, ENGINE_EXE_NAME);
        write_utf16(&mut app.user_friendly_name, PROFILE_NAME);
        let app_st = drs_create_app(session, profile, app.as_mut());
        if app_st == NVAPI_OK {
            dirty = true;
        } else if app_st != NVAPI_EXECUTABLE_ALREADY_IN_USE {
            // Non-fatal: still try to apply profile settings.
        }

        // 3. Apply Resizable BAR settings to the dedicated profile.
        let mut setting = Box::new(NvDrsSettingV1 {
            version: nvapi_version(size_of::<NvDrsSettingV1>(), 1),
            setting_name: [0u16; NVDRS_UNICODE_MAX],
            setting_id: 0,
            setting_type: NVDRS_DWORD_TYPE,
            setting_location: 0,
            is_current_predefined: 0,
            is_predefined_valid: 0,
            predefined_value: [0u8; NVDRS_VALUE_UNION_BYTES],
            current_value: [0u8; NVDRS_VALUE_UNION_BYTES],
        });

        for &(id, want) in &[
            (SETTING_RBAR_FEATURE, RBAR_ENABLED),
            (SETTING_RBAR_OPTIONS, RBAR_ENABLED),
            (SETTING_RBAR_SIZE_LIMIT, RBAR_SIZE_LIMIT_1GB),
        ] {
            setting.version = nvapi_version(size_of::<NvDrsSettingV1>(), 1);
            setting.setting_id = id;
            setting.setting_type = NVDRS_DWORD_TYPE;
            let cur_matches = drs_get(session, profile, id, setting.as_mut()) == NVAPI_OK
                && read_u32_le(&setting.current_value) == want;
            if !cur_matches {
                setting.version = nvapi_version(size_of::<NvDrsSettingV1>(), 1);
                setting.setting_name.fill(0);
                setting.setting_id = id;
                setting.setting_type = NVDRS_DWORD_TYPE;
                setting.setting_location = 0;
                setting.is_current_predefined = 0;
                setting.is_predefined_valid = 0;
                write_u32_le(&mut setting.current_value, want);
                if drs_set(session, profile, setting.as_mut()) == NVAPI_OK {
                    dirty = true;
                }
            }
        }

        // 4. Ensure Global Shader Cache cap is >= 10 GB (never downgrade Unlimited or larger).
        let mut base_profile: *mut c_void = std::ptr::null_mut();
        if drs_base(session, &mut base_profile) == NVAPI_OK && !base_profile.is_null() {
            setting.version = nvapi_version(size_of::<NvDrsSettingV1>(), 1);
            setting.setting_id = SETTING_SHADER_CACHE_MAX_SIZE;
            setting.setting_type = NVDRS_DWORD_TYPE;
            let cur = if drs_get(session, base_profile, SETTING_SHADER_CACHE_MAX_SIZE, setting.as_mut())
                == NVAPI_OK
            {
                read_u32_le(&setting.current_value)
            } else {
                0
            };
            if cur != SHADER_CACHE_UNLIMITED && cur < SHADER_CACHE_MIN_MIB {
                setting.version = nvapi_version(size_of::<NvDrsSettingV1>(), 1);
                setting.setting_name.fill(0);
                setting.setting_id = SETTING_SHADER_CACHE_MAX_SIZE;
                setting.setting_type = NVDRS_DWORD_TYPE;
                setting.setting_location = 0;
                setting.is_current_predefined = 0;
                setting.is_predefined_valid = 0;
                write_u32_le(&mut setting.current_value, SHADER_CACHE_MIN_MIB);
                if drs_set(session, base_profile, setting.as_mut()) == NVAPI_OK {
                    dirty = true;
                }
            }
        }

        if dirty {
            let save_st = drs_save(session);
            if save_st != NVAPI_OK {
                return Err(save_st);
            }
        }
        Ok(dirty)
    }
}
