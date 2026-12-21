//! The virtual Xbox pad: a gamepad Windows sees as one more controller, which
//! the emulator reads with XInput as it would a real one.
//!
//! ViGEmBus does the driver work. This talks to it directly — the bus device's
//! own control codes, `ViGEm/km/BusShared.h`'s protocol — rather than through
//! `vigemclient.dll`, which a machine with the driver installed does not
//! always have (the driver ships alone). Nothing here is installed: the pad
//! appears when this starts and goes when it stops.

use std::ffi::{c_void, OsStr};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW,
    SetupDiGetDeviceInterfaceDetailW, DIGCF_DEVICEINTERFACE, DIGCF_PRESENT, SP_DEVICE_INTERFACE_DATA,
    SP_DEVICE_INTERFACE_DETAIL_DATA_W,
};
use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::IO::DeviceIoControl;

use crate::bindings::Report;

// --- the bus ---------------------------------------------------------------

/// `GUID_DEVINTERFACE_BUSENUM_VIGEM`: {96E42B22-F5E9-42F8-B043-ED0F932F014F}.
const BUS_GUID: windows_sys::core::GUID = windows_sys::core::GUID {
    data1: 0x96E4_2B22,
    data2: 0xF5E9,
    data3: 0x42F8,
    data4: [0xB0, 0x43, 0xED, 0x0F, 0x93, 0x2F, 0x01, 0x4F],
};

/// `CTL_CODE(FILE_DEVICE_BUS_EXTENDER, n, METHOD_BUFFERED, FILE_WRITE_DATA)`.
const fn ctl_code(number: u32) -> u32 {
    const FILE_DEVICE_BUS_EXTENDER: u32 = 0x0000_002A;
    const METHOD_BUFFERED: u32 = 0;
    const FILE_WRITE_DATA: u32 = 2;
    (FILE_DEVICE_BUS_EXTENDER << 16) | (FILE_WRITE_DATA << 14) | (number << 2) | METHOD_BUFFERED
}

/// `IOCTL_VIGEM_BASE + n`, as `BusShared.h` numbers them.
const IOCTL_PLUGIN_TARGET: u32 = ctl_code(0x801);
const IOCTL_UNPLUG_TARGET: u32 = ctl_code(0x802);
const IOCTL_CHECK_VERSION: u32 = ctl_code(0x803);
const IOCTL_WAIT_DEVICE_READY: u32 = ctl_code(0x804);
const IOCTL_XUSB_SUBMIT_REPORT: u32 = ctl_code(0xA01);

/// The version the bus was compiled with (`VIGEM_COMMON_VERSION`).
const COMMON_VERSION: u32 = 0x0001;

/// `VIGEM_TARGET_TYPE`: the Xbox 360 pad (`Xbox360Wired`).
const TARGET_X360: i32 = 0;

/// The bus device's `CreateFile`: no buffering and write-through, and
/// overlapped, as the client library opens it (the bus expects these).
const FLAGS: u32 = FILE_ATTRIBUTE_NORMAL | FILE_FLAG_OVERLAPPED | 0x2000_0000 | 0x4000_0000;

/// `VIGEM_PLUGIN_TARGET`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct PluginTarget {
    size: u32,
    serial: u32,
    kind: i32,
    vendor: u16,
    product: u16,
}

/// `VIGEM_WAIT_DEVICE_READY`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct WaitReady {
    size: u32,
    serial: u32,
}

/// `VIGEM_CHECK_VERSION`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CheckVersion {
    size: u32,
    version: u32,
}

/// `XUSB_SUBMIT_REPORT`: the header then the report, in one buffer.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct SubmitReport {
    size: u32,
    serial: u32,
    report: XusbReport,
}

/// Xbox 360 pad's report: the buttons as one word, the triggers 0 to 255, the
/// sticks -32768 to 32767.
#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq)]
struct XusbReport {
    buttons: u16,
    left_trigger: u8,
    right_trigger: u8,
    left_x: i16,
    left_y: i16,
    right_x: i16,
    right_y: i16,
}

/// XUSB's button bits (`XINPUT_GAMEPAD_*`), in the pad's own order.
const BUTTON_BITS: [u16; 14] = [
    0x1000, // A
    0x2000, // B
    0x4000, // X
    0x8000, // Y
    0x0100, // LB
    0x0200, // RB
    0x0040, // LS
    0x0080, // RS
    0x0010, // Menu (Start)
    0x0020, // View (Back)
    0x0001, // DpadUp
    0x0002, // DpadDown
    0x0004, // DpadLeft
    0x0008, // DpadRight
];

/// A stick as the report's -32768 to 32767 (the report counts up positive too).
fn stick(v: f32) -> i16 {
    (v.clamp(-1.0, 1.0) * 32767.0).round() as i16
}

fn trigger(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

impl From<&Report> for XusbReport {
    fn from(r: &Report) -> Self {
        let mut buttons = 0u16;
        for (i, bit) in BUTTON_BITS.iter().enumerate() {
            if r.buttons & (1 << i) != 0 {
                buttons |= bit;
            }
        }
        XusbReport {
            buttons,
            left_trigger: trigger(r.left_trigger),
            right_trigger: trigger(r.right_trigger),
            left_x: stick(r.left_x),
            // The report's y grows downwards, the pad's up positive.
            left_y: stick(-r.left_y),
            right_x: stick(r.right_x),
            right_y: stick(-r.right_y),
        }
    }
}

/// Why there is no pad, in a line for the player.
#[derive(Clone, Debug)]
pub struct Refused(pub String);

/// The bus's device paths, from the setup API.
fn device_paths() -> Result<Vec<Vec<u16>>, Refused> {
    let mut paths = Vec::new();
    unsafe {
        let set = SetupDiGetClassDevsW(
            &BUS_GUID,
            std::ptr::null(),
            std::ptr::null_mut(),
            (DIGCF_PRESENT | DIGCF_DEVICEINTERFACE) as u32,
        );
        // The setup API hands out a pointer-shaped handle, not a HANDLE:
        // INVALID_HANDLE_VALUE as one is -1.
        if set == 0 || set == -1 {
            return Err(Refused("the setup API would not look for ViGEmBus".into()));
        }
        let mut data: SP_DEVICE_INTERFACE_DATA = std::mem::zeroed();
        data.cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32;
        let mut index = 0u32;
        while SetupDiEnumDeviceInterfaces(set, std::ptr::null_mut(), &BUS_GUID, index, &mut data) != 0 {
            index += 1;
            let mut needed = 0u32;
            SetupDiGetDeviceInterfaceDetailW(set, &data, std::ptr::null_mut(), 0, &mut needed, std::ptr::null_mut());
            if needed == 0 {
                continue;
            }
            let mut buf = vec![0u8; needed as usize];
            let detail = buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
            (*detail).cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            if SetupDiGetDeviceInterfaceDetailW(set, &data, detail, needed, &mut needed, std::ptr::null_mut()) == 0 {
                continue;
            }
            // The path is the struct's flexible array: its UTF-16 characters
            // start right after its size field.
            let chars = (detail as *const u16).add(2);
            let mut len = 0;
            while *chars.add(len) != 0 {
                len += 1;
            }
            paths.push(std::slice::from_raw_parts(chars, len).to_vec());
        }
        SetupDiDestroyDeviceInfoList(set);
    }
    Ok(paths)
}

/// One control request on the bus, waited for.
fn ioctl(device: HANDLE, code: u32, input: &[u8]) -> bool {
    let mut returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            device,
            code,
            input.as_ptr() as *const c_void,
            input.len() as u32,
            std::ptr::null_mut(),
            0,
            &mut returned,
            std::ptr::null_mut(),
        )
    };
    ok != 0
}

/// The bytes of one of the header structs, for [`ioctl`].
fn bytes_of<T>(value: &T) -> &[u8] {
    unsafe { std::slice::from_raw_parts(value as *const T as *const u8, std::mem::size_of::<T>()) }
}

/// Whether the bus answered [`IOCTL_CHECK_VERSION`] as this build's version.
fn check(device: HANDLE) -> bool {
    let v = CheckVersion {
        size: std::mem::size_of::<CheckVersion>() as u32,
        version: COMMON_VERSION,
    };
    ioctl(device, IOCTL_CHECK_VERSION, bytes_of(&v))
}

/// Opens the first bus device that takes this build.
fn open_bus() -> Result<HANDLE, Refused> {
    let paths = device_paths()?;
    if paths.is_empty() {
        return Err(Refused(
            "ViGEmBus's device is not there: the driver is not installed, or not started".into(),
        ));
    }
    for path in paths {
        let mut w = path;
        w.push(0);
        let device = unsafe {
            CreateFileW(
                w.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                std::ptr::null_mut(),
                OPEN_EXISTING,
                FLAGS,
                std::ptr::null_mut(),
            )
        };
        if device == INVALID_HANDLE_VALUE {
            continue;
        }
        if check(device) {
            return Ok(device);
        }
        unsafe { CloseHandle(device) };
    }
    Err(Refused(
        "ViGEmBus answered, but not with this build's version (1): update the driver to 1.17 or newer".into(),
    ))
}

/// The pad, once made.
pub struct Pad {
    device: HANDLE,
    serial: u32,
    /// The last reading sent.
    last: XusbReport,
    /// Whether the pad is plugged (it is unplugged when this drops).
    plugged: AtomicBool,
}

// The pad is read and written from the one thread that polls the keys: the
// bus handle is a device open to this process, and its requests are made and
// waited for there.
unsafe impl Send for Pad {}

impl Pad {
    /// Makes the virtual pad and plugs it in.
    pub fn connect() -> Result<Pad, Refused> {
        let device = open_bus()?;
        // The serial is the slot the bus gives: the first one it takes.
        for serial in 1..=4u32 {
            let plugin = PluginTarget {
                size: std::mem::size_of::<PluginTarget>() as u32,
                serial,
                kind: TARGET_X360,
                vendor: 0,
                product: 0,
            };
            if !ioctl(device, IOCTL_PLUGIN_TARGET, bytes_of(&plugin)) {
                continue;
            }
            // The driver reports the pad ready once the bus has made the
            // device; drivers before 1.17 keep the plugin request itself
            // pending instead, so a failure here is not a failure.
            let ready = WaitReady {
                size: std::mem::size_of::<WaitReady>() as u32,
                serial,
            };
            ioctl(device, IOCTL_WAIT_DEVICE_READY, bytes_of(&ready));
            return Ok(Pad {
                device,
                serial,
                last: XusbReport::default(),
                plugged: AtomicBool::new(true),
            });
        }
        unsafe { CloseHandle(device) };
        Err(Refused("every pad ViGEmBus can hold is taken".into()))
    }

    /// The slot the bus gave the pad, for the log.
    pub fn serial(&self) -> u32 {
        self.serial
    }

    /// Sends one reading, unless it is the last one sent.
    pub fn send(&mut self, report: &Report) {
        let next = XusbReport::from(report);
        if next == self.last {
            // Nothing changed: the pad already says this, and a report per
            // frame would be 60 a second of bus traffic for nothing.
            return;
        }
        let submit = SubmitReport {
            size: std::mem::size_of::<SubmitReport>() as u32,
            serial: self.serial,
            report: next,
        };
        ioctl(self.device, IOCTL_XUSB_SUBMIT_REPORT, bytes_of(&submit));
        self.last = next;
    }
}

impl Drop for Pad {
    fn drop(&mut self) {
        let unplug = PluginTarget {
            size: std::mem::size_of::<PluginTarget>() as u32,
            serial: self.serial,
            kind: TARGET_X360,
            vendor: 0,
            product: 0,
        };
        ioctl(self.device, IOCTL_UNPLUG_TARGET, bytes_of(&unplug));
        self.plugged.store(false, Relaxed);
        unsafe { CloseHandle(self.device) };
    }
}

/// Whether the driver's file is on the machine at all (for the first line of
/// the log, before the bus is asked).
pub fn driver_present() -> bool {
    let system = std::env::var_os("SystemRoot").unwrap_or_else(|| OsStr::new(r"C:\Windows").to_owned());
    std::path::Path::new(&system).join(r"System32\drivers\ViGEmBus.sys").exists()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_report_is_the_pad_the_way_xinput_reads_it() {
        let r = Report {
            buttons: (1 << 0) | (1 << 3) | (1 << 10),
            left_trigger: 1.0,
            right_trigger: 0.0,
            left_x: 1.0,
            left_y: 1.0,
            right_x: -1.0,
            right_y: -1.0,
        };
        let x = XusbReport::from(&r);
        assert_eq!(x.buttons, 0x1000 | 0x8000 | 0x0001, "A, Y, DpadUp");
        assert_eq!(x.left_trigger, 255);
        assert_eq!(x.right_trigger, 0);
        assert_eq!(x.left_x, 32767);
        assert_eq!(x.left_y, -32767, "up is positive here, negative in the report");
        assert_eq!(x.right_x, -32767);
        assert_eq!(x.right_y, 32767);
    }

    #[test]
    fn sticks_and_triggers_round_without_overflow() {
        assert_eq!(stick(2.0), 32767);
        assert_eq!(stick(-2.0), -32767);
        assert_eq!(stick(0.0), 0);
        assert_eq!(trigger(-1.0), 0);
        assert_eq!(trigger(3.0), 255);
        let x = XusbReport::from(&Report::default());
        assert_eq!(x.buttons, 0);
        assert_eq!(x.right_y, 0);
    }

    #[test]
    fn the_control_codes_are_the_bus_headers() {
        // CTL_CODE(0x2A, 0x801, METHOD_BUFFERED, FILE_WRITE_DATA) and its
        // neighbours, as `BusShared.h` numbers them.
        assert_eq!(IOCTL_PLUGIN_TARGET, 0x002A_A004);
        assert_eq!(IOCTL_CHECK_VERSION, 0x002A_A00C);
        assert_eq!(IOCTL_XUSB_SUBMIT_REPORT, 0x002A_A804);
    }

    #[test]
    fn the_report_buffer_is_the_headers_layout() {
        assert_eq!(std::mem::size_of::<SubmitReport>(), 20, "4 + 4 + 12");
        assert_eq!(std::mem::size_of::<XusbReport>(), 12);
        assert_eq!(std::mem::size_of::<PluginTarget>(), 16);
        assert_eq!(std::mem::size_of::<WaitReady>(), 8);
        assert_eq!(std::mem::size_of::<CheckVersion>(), 8);
    }
}
