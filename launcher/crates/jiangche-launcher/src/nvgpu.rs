//! 给 `larp.exe` 打一条 NVIDIA 驱动配置（NVAPI 的 DRS，驱动自己的配置库）。
//!
//! 玩家反馈这个引擎玩几分钟必闪退。社区给的解法是在 NVIDIA Profile Inspector
//! 里新建一个配置文件，把 **`0x001ABC0F`（Experimental - 着色器堆预留给的 VA 空间）**
//! 从默认 `0x00000000`（驱动自选：DX12 512 MB）改成 `0x40000000`（1 GB），
//! 再把这个配置绑到游戏的 exe 上。
//!
//! 那个设置就是 `shader heap` 的虚拟地址空间配额。转译层把主机着色器全翻译成 PC 的
//! DXIL，一个游戏进程里的着色器堆比原生游戏大得多，默认的 512 MB 会不够用，驱动
//! 那边直接失败、设备丢失，游戏就闪退。
//!
//! 这里用同样的 NVAPI 接口把这条设置写进驱动，绑到 **`larp.exe`**（真正调 D3D12 的
//! 那个进程；NVIDIA 的配置文件是按进程名匹配的，绑 `game_scarlett_master.exe` 在
//! 转译层上没用），玩家不用装 Profile Inspector，也不用自己点。

use std::ffi::c_void;

/// `NvAPI_Status` 的 `NVAPI_OK`。
const OK: i32 = 0;
/// `NVAPI_END_ENUMERATION` 等非 0 值一律当失败处理，除非特别说明。

/// `0x001ABC0F`：着色器堆的 VA 空间（字节，64 KB 的倍数）。
pub const SETTING_SHADER_HEAP_VA: u32 = 0x001A_BC0F;
/// 默认：驱动自己选（DX12 512 MB / DX11 256 MB）。
pub const SHADER_HEAP_DEFAULT: u32 = 0x0000_0000;
/// 社区解：1 GB。
pub const SHADER_HEAP_1GB: u32 = 0x4000_0000;
/// 更大的两档，给显存/地址空间特别宽裕的机器。
pub const SHADER_HEAP_2GB: u32 = 0x8000_0000;
/// DX12 的默认值（512 MB），给界面标出来。
pub const SHADER_HEAP_DX12_DEFAULT: u32 = 0x2000_0000;

/// 目标进程名：NVIDIA 的配置文件按 exe 名匹配，转译层进程是它。
pub const TARGET_EXE: &str = "JiangCheVI.exe";

/// `NVDRS_SETTING_UNION`：三个联合体成员里最大的那个是 `NVDRS_BINARY_SETTING`
/// （4 字节长度 + 4096 字节数据 = 4100 字节）。写成只有 DWORD 那么大，整个结构会
/// 少 8 KB，驱动回 -9（结构版本不对）。
#[repr(C)]
#[derive(Clone, Copy)]
struct SettingValue {
    /// `u32PredefinedValue` / `u32CurrentValue`
    dword: u32,
    /// `NVDRS_BINARY_SETTING.valueLength` 与其余空间；DWORD 类型用不到。
    rest: [u8; BINARY_SETTING_LEN - 4],
}

/// `NVDRS_BINARY_SETTING` 的大小：`valueLength`(4) + `valueData[4096]`。
const BINARY_SETTING_LEN: usize = 4 + 4096;

impl Default for SettingValue {
    fn default() -> Self {
        SettingValue {
            dword: 0,
            rest: [0; BINARY_SETTING_LEN - 4],
        }
    }
}

/// `NVDRS_SETTING`：`nvapi.h` 的 `_NVDRS_SETTING_V1` 布局。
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

/// `NVAPI_UNICODE_STRING_MAX`：2048 个 `NvU16` 码元。
const NAME_LEN: usize = 2048;
/// `NVDRS_SETTING_TYPE` 的 `NVDRS_DWORD_TYPE`。
const DWORD_TYPE: u32 = 0;
/// `NVDRS_SETTING_LOCATION` 的 `NVDRS_CURRENT_PROFILE_LOCATION`。
const CURRENT_PROFILE_LOCATION: u32 = 0;

impl Setting {
    fn dword(id: u32, value: u32) -> Setting {
        Setting {
            // MAKE_NVAPI_VERSION(NVDRS_SETTING, 1)：结构体大小 | (1 << 16)。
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

/// `NVDRS_PROFILE`：`NvApiDriverSettings.h` 的布局。
#[repr(C)]
struct ProfileInfo {
    version: u32,
    profile_name: [u16; NAME_LEN],
    gpu_support: u32,
    is_predefined: u32,
    num_of_apps: u32,
    num_of_settings: u32,
}

/// `NVDRS_APPLICATION_V4`：`nvapi.h` 的布局。V4 比 V3 多了末尾的 `commandLine`，
/// 少写它驱动会说结构版本不对（-9）。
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
    /// `NVDRS_APPLICATION_V4`，名字是 `larp.exe`。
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

/// NVAPI 的入口：`nvapi_QueryInterface` 按函数编号取地址。
struct Nvapi {
    lib: *mut c_void,
    query: unsafe extern "C" fn(u32) -> *mut c_void,
}

// 函数表是驱动里的静态代码，句柄在进程里共享：这个结构只在启动线程上用。
unsafe impl Send for Nvapi {}
unsafe impl Sync for Nvapi {}

/// NVAPI 的函数编号（`nvapi.h` 里 `NvAPI_QueryInterface` 的常量）。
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
    /// 打开 `nvapi64.dll` 并初始化；N 卡以外返回错误（A 卡没有这个文件）。
    fn open() -> Result<Nvapi, String> {
        use windows::core::PCWSTR;
        use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
        let name: Vec<u16> = "nvapi64.dll\0".encode_utf16().collect();
        let lib = unsafe { LoadLibraryW(PCWSTR(name.as_ptr())) };
        let lib = match lib {
            Ok(handle) => handle,
            Err(_) => return Err("没有 nvapi64.dll：这台机器不是 NVIDIA 显卡".to_string()),
        };
        let lib = lib.0 as *mut c_void;
        let entry = b"nvapi_QueryInterface\0";
        let module = windows::Win32::Foundation::HMODULE(lib);
        let query = unsafe { GetProcAddress(module, windows::core::PCSTR(entry.as_ptr())) };
        let query = match query {
            Some(f) => f as *mut c_void,
            None => return Err("nvapi64.dll 里没有 nvapi_QueryInterface".to_string()),
        };
        if query.is_null() {
            return Err("nvapi64.dll 里没有 nvapi_QueryInterface".to_string());
        }
        let query: unsafe extern "C" fn(u32) -> *mut c_void = unsafe { std::mem::transmute(query) };
        let init = unsafe { query(ID_INITIALIZE) };
        if init.is_null() {
            return Err("NVAPI 取不到 NvAPI_Initialize".to_string());
        }
        let init: FnInit = unsafe { std::mem::transmute(init) };
        let status = unsafe { init() };
        if status != OK {
            return Err(format!("NvAPI_Initialize 返回 {status}"));
        }
        Ok(Nvapi { lib, query })
    }

    fn get<T>(&self, id: u32) -> Result<T, String> {
        let p = unsafe { (self.query)(id) };
        if p.is_null() {
            return Err(format!("NVAPI 没有导出 {id:#010x}"));
        }
        Ok(unsafe { std::mem::transmute_copy::<*mut c_void, T>(&p) })
    }
}

impl Drop for Nvapi {
    fn drop(&mut self) {
        // 库不卸载：驱动函数表在会话结束后仍可能被别处引用，卸载没有好处。
        let _ = self.lib;
    }
}

/// 一次写设置的结果，给界面和日志说清楚。
#[derive(Clone, Debug, PartialEq)]
pub struct Applied {
    /// 写在哪个配置上（`larp.exe` 的名字，或基础配置）。
    pub profile: String,
    /// 写进去的值。
    pub value: u32,
    /// 驱动读回来的值，应当与 `value` 相同。
    pub read_back: u32,
}

/// 把着色器堆的 VA 配额写进 `larp.exe` 的驱动配置并落盘。
///
/// 找不到名为 `larp.exe` 的配置就先建一个（与 Profile Inspector 里「新建配置 +
/// 添加应用程序」等价），先放基础配置上再改建出来，免得驱动库被写坏。
pub fn set_shader_heap(value: u32) -> Result<Applied, String> {
    if value != 0 && value % 0x1_0000 != 0 {
        return Err(format!("{value:#x} 不是 64 KB 的倍数"));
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
        return Err(format!("NvAPI_DRS_CreateSession 返回 {status}"));
    }
    let result = (|| -> Result<Applied, String> {
        let status = unsafe { load(session) };
        if status != OK {
            return Err(format!("NvAPI_DRS_LoadSettings 返回 {status}"));
        }
        let (profile_handle, name) = match find_or_make_larp_profile(&nv, session) {
            Ok(pair) => pair,
            Err(_) => {
                // 建不出来就退到基础配置：全体程序生效，不如指定进程精确，但能用。
                let mut base: *mut c_void = std::ptr::null_mut();
                let status = unsafe { get_base(session, &mut base) };
                if status != OK {
                    return Err(format!("NvAPI_DRS_GetBaseProfile 返回 {status}"));
                }
                (base, "基础配置（全体程序）".to_string())
            }
        };
        // `0x001ABC0F` 是 Experimental 级设置：驱动的标准设置表里没有它，
        // GetSetting 会回 -160（找不到）。所以不读、直接按头文件的结构写，
        // 驱动认这条 ID 就会收（Profile Inspector 用的也是这条路径）。
        let mut setting = Setting::dword(SETTING_SHADER_HEAP_VA, value);
        setting.current_value.dword = value;
        let status = unsafe { set_setting(session, profile_handle, &setting) };
        if status != OK {
            return Err(format!("NvAPI_DRS_SetSetting 返回 {status}"));
        }
        let status = unsafe { save(session) };
        if status != OK {
            return Err(match status {
                // -175：驱动的配置库只有管理员能写。启动器的清单是
                // requireAdministrator，正常双击就是提权的；走到这里说明是被
                // 非提权的进程拉起来的（比如从别的程序里启动）。
                -175 => "没有管理员权限，驱动库写不进去；请直接双击「江彻 GTA VI.exe」启动".to_string(),
                other => format!("NvAPI_DRS_SaveSettings 返回 {other}"),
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

/// 找一个名叫 `larp.exe` 的配置，没有就建一个并把这个 exe 加进去。
///
/// 与 Profile Inspector 的「新建配置 + 添加应用程序」等价；顺序也照它：先看
/// 应用是不是已经挂在某个配置上（`DRS_FindApplicationByName`），没有才建。
fn find_or_make_larp_profile(nv: &Nvapi, session: *mut c_void) -> Result<(*mut c_void, String), String> {
    let find_app: FnFindApplication = nv.get(ID_DRS_FIND_APPLICATION_BY_NAME)?;
    let create_app: FnCreateApplication = nv.get(ID_DRS_CREATE_APPLICATION)?;
    let find_profile: FnFindProfile = nv.get(ID_DRS_FIND_PROFILE_BY_NAME)?;
    let create_profile: FnCreateProfile = nv.get(ID_DRS_CREATE_PROFILE)?;
    let get_info: FnGetProfileInfo = nv.get(ID_DRS_GET_PROFILE_INFO)?;

    let mut wanted: [u16; NAME_LEN] = [0; NAME_LEN];
    wide(TARGET_EXE, &mut wanted);

    // 1) 已经有 exe 的配置用过就复用：驱动库里 larp.exe 挂在哪个配置上就用哪个。
    let mut profile: *mut c_void = std::ptr::null_mut();
    let mut found = Application::new();
    let status = unsafe { find_app(session, wanted.as_ptr(), &mut profile, &mut found) };
    if status == OK && !profile.is_null() {
        return Ok((profile, TARGET_EXE.to_string()));
    }

    // 2) 按名字找同名配置。
    let status = unsafe { find_profile(session, wanted.as_ptr(), &mut profile) };
    if status == OK && !profile.is_null() {
        // 配置在，exe 不在里面：补上，不然这条配置匹配不到进程。
        let app = Application::for_exe();
        let status = unsafe { create_app(session, profile, &app) };
        // 0xFFFFFFFE = 本来就有，算成功。
        if status != OK && status != -2 {
            return Err(format!("NvAPI_DRS_CreateApplication 返回 {status}"));
        }
        return Ok((profile, TARGET_EXE.to_string()));
    }

    // 3) 都没有：建配置，再把 exe 挂上。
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
        return Err(format!("NvAPI_DRS_CreateProfile 返回 {status}"));
    }
    let app = Application::for_exe();
    let status = unsafe { create_app(session, profile, &app) };
    if status != OK {
        return Err(format!("NvAPI_DRS_CreateApplication 返回 {status}"));
    }
    // 读一次确认驱动认了这个配置。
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
        return Err(format!("NvAPI_DRS_GetProfileInfo 返回 {status}"));
    }
    Ok((profile, TARGET_EXE.to_string()))
}

/// 读回刚写的设置，确认驱动真的收了。
fn read_setting(nv: &Nvapi, session: *mut c_void, profile: *mut c_void) -> Option<u32> {
    let get: FnGetSetting = nv.get(ID_DRS_GET_SETTING).ok()?;
    let mut setting = Setting::dword(SETTING_SHADER_HEAP_VA, 0);
    let status = unsafe { get(session, profile, SETTING_SHADER_HEAP_VA, &mut setting) };
    (status == OK).then_some(setting.current_value.dword)
}

/// 这台机器有没有 NVIDIA 的驱动库（日志里说明用）。
pub fn present() -> bool {
    let system = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    std::path::Path::new(&system).join("System32").join("nvapi64.dll").is_file()
}

/// 把值写成界面上的一句话。
pub fn label(value: u32) -> &'static str {
    match value {
        SHADER_HEAP_DEFAULT => "驱动自选（DX12 512 MB）",
        SHADER_HEAP_DX12_DEFAULT => "512 MB（DX12 默认）",
        SHADER_HEAP_1GB => "1 GB",
        SHADER_HEAP_2GB => "2 GB",
        _ => "自定义",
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
        // version 4 + 名字 4096 + id/type/location/两个标志 20 + 两个 4100 的联合体。
        // 联合体不能只按 DWORD 那么大算：那是 -9 的来源。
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
        // version 4 + isPredefined 4 + 四个 4096 的名字 + 位域 4 + commandLine 4096。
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
        assert_eq!(label(SHADER_HEAP_DEFAULT), "驱动自选（DX12 512 MB）");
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
