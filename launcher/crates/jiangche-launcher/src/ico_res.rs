//! `.ico` 的解析，以及把它写成 Win32 资源文件的两种形态：
//!
//! * 链接期：`build.rs` 把 `.ico` 转成 `.res`，由链接器直接塞进 exe 的资源节——这是图标
//!   真正的来源，资源管理器/任务栏/标题栏都读它。
//! * 运行期：`icon::patch_exe` 用 `UpdateResource` 给已经编译好的 exe 补一份，修旧包用。
//!
//! 两处都得按 ICO 目录逐条写 `RT_ICON`，所以目录解析放在这里共用。只用 `std`，
//! `build.rs` 通过 `#[path]` 直接编进去。

/// 一个图标条目的元信息 + 原始数据（PNG 或 32 位 BMP，原样搬运）。
pub struct Entry<'a> {
    /// 宽高（方形）；ICO 里 256 记作 0。
    pub size: u8,
    pub planes: u16,
    pub bits: u16,
    pub data: &'a [u8],
}

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const RT_VERSION: u16 = 16;
const LANGUAGE: u16 = 0x0409;
const LANGUAGE_ZH_CN: u16 = 0x0804;
/// MOVEABLE | DISCARDABLE，和 rc.exe 给 `RT_ICON` 写的一致。
const MEMORY_FLAGS: u16 = 0x1010;
/// 图标组是纯数据，rc.exe 多置一个 PURE（0x20）。
const MEMORY_FLAGS_PURE: u16 = 0x1030;

/// 读出 `.ico` 的每个条目。任何越界都返回 `None`，绝不 panic——这个函数在构建期跑。
pub fn entries(ico: &[u8]) -> Option<Vec<Entry<'_>>> {
    if ico.len() < 6 || ico[0..2] != [0, 0] || ico[2..4] != [1, 0] {
        return None;
    }
    let count = u16::from_le_bytes(ico[4..6].try_into().ok()?) as usize;
    if count == 0 || ico.len() < 6 + count * 16 {
        return None;
    }
    let mut out = Vec::with_capacity(count);
    for index in 0..count {
        let at = 6 + index * 16;
        let size = ico[at];
        let planes = u16::from_le_bytes(ico[at + 4..at + 6].try_into().ok()?);
        let bits = u16::from_le_bytes(ico[at + 6..at + 8].try_into().ok()?);
        let length = u32::from_le_bytes(ico[at + 8..at + 12].try_into().ok()?) as usize;
        let offset = u32::from_le_bytes(ico[at + 12..at + 16].try_into().ok()?) as usize;
        let data = ico.get(offset..offset.checked_add(length)?)?;
        out.push(Entry { size, planes, bits, data });
    }
    Some(out)
}

/// `GRPICONDIR`：资源管理器读的「这一组里有哪些尺寸」，资源号按 1..=N 编排。
pub fn group(entries: &[Entry<'_>]) -> Vec<u8> {
    let mut out = Vec::with_capacity(6 + entries.len() * 14);
    out.extend_from_slice(&0u16.to_le_bytes()); // 保留
    out.extend_from_slice(&1u16.to_le_bytes()); // 类型：图标
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    for (index, entry) in entries.iter().enumerate() {
        out.push(entry.size); // 宽（256 记 0）
        out.push(entry.size); // 高
        out.push(0); // 调色板
        out.push(0); // 保留
        out.extend_from_slice(&entry.planes.to_le_bytes());
        out.extend_from_slice(&entry.bits.to_le_bytes());
        out.extend_from_slice(&(entry.data.len() as u32).to_le_bytes());
        out.extend_from_slice(&((index + 1) as u16).to_le_bytes()); // 对应 RT_ICON 的资源号
    }
    out
}

/// 生成链接器吃的 `.res`：每个尺寸一条 `RT_ICON`，外加一条 `RT_GROUP_ICON`（编号 1）。
///
/// 文件必须以一条「空资源」开头（数据 0、类型 0、名 0）：链接器靠它认出这是资源文件，
/// 而不是一个空的目标文件。字节布局与 rc.exe 的输出逐字段对齐。
pub fn res(entries: &[Entry<'_>]) -> Vec<u8> {
    let mut out = Vec::new();
    block(&mut out, 0, 0, &[], 0x0000, 0x0000);
    for (index, entry) in entries.iter().enumerate() {
        block(&mut out, RT_ICON, (index + 1) as u16, entry.data, MEMORY_FLAGS, LANGUAGE);
    }
    block(&mut out, RT_GROUP_ICON, 1, &group(entries), MEMORY_FLAGS_PURE, LANGUAGE);
    out
}

/// 生成包含图标 + 标准 PE `VS_VERSION_INFO` 版本/版权信息的 `.res`。
pub fn res_with_version(entries: &[Entry<'_>], version_blob: &[u8]) -> Vec<u8> {
    let mut out = res(entries);
    if !version_blob.is_empty() {
        block(&mut out, RT_VERSION, 1, version_blob, MEMORY_FLAGS_PURE, LANGUAGE_ZH_CN);
    }
    out
}

/// 构造 Windows PE `VS_VERSION_INFO`（UTF-16LE，简体中文 `080404b0`）。
pub fn build_version_info(ver: [u16; 4], fields: &[(&str, &str)]) -> Vec<u8> {
    fn align4(buf: &mut Vec<u8>) {
        while buf.len() % 4 != 0 {
            buf.push(0);
        }
    }
    fn push_utf16_nul(buf: &mut Vec<u8>, s: &str) {
        for u in s.encode_utf16() {
            buf.extend_from_slice(&u.to_le_bytes());
        }
        buf.extend_from_slice(&0u16.to_le_bytes());
    }
    fn node(key: &str, w_type: u16, value: &[u8], value_len_units: u16, children: &[Vec<u8>]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&0u16.to_le_bytes()); // wLength placeholder
        out.extend_from_slice(&value_len_units.to_le_bytes());
        out.extend_from_slice(&w_type.to_le_bytes());
        push_utf16_nul(&mut out, key);
        if !value.is_empty() || !children.is_empty() {
            align4(&mut out);
        }
        out.extend_from_slice(value);
        if !children.is_empty() {
            align4(&mut out);
        }
        for (i, child) in children.iter().enumerate() {
            out.extend_from_slice(child);
            if i + 1 < children.len() {
                align4(&mut out);
            }
        }
        let len = out.len() as u16;
        out[0..2].copy_from_slice(&len.to_le_bytes());
        out
    }

    let mut fixed = Vec::with_capacity(52);
    let file_ver_ms = ((ver[0] as u32) << 16) | (ver[1] as u32);
    let file_ver_ls = ((ver[2] as u32) << 16) | (ver[3] as u32);
    for word in [
        0xFEEF_04BDu32, // dwSignature
        0x0001_0000,    // dwStrucVersion
        file_ver_ms,    // dwFileVersionMS
        file_ver_ls,    // dwFileVersionLS
        file_ver_ms,    // dwProductVersionMS
        file_ver_ls,    // dwProductVersionLS
        0x0000_003F,    // dwFileFlagsMask
        0x0000_0000,    // dwFileFlags
        0x0004_0004,    // dwFileOS (VOS_NT_WINDOWS32)
        0x0000_0001,    // dwFileType (VFT_APP)
        0x0000_0000,    // dwFileSubtype
        0x0000_0000,    // dwFileDateMS
        0x0000_0000,    // dwFileDateLS
    ] {
        fixed.extend_from_slice(&word.to_le_bytes());
    }

    let string_entries: Vec<Vec<u8>> = fields
        .iter()
        .map(|(k, v)| {
            let mut val = Vec::new();
            push_utf16_nul(&mut val, v);
            let units = (val.len() / 2) as u16;
            node(k, 1, &val, units, &[])
        })
        .collect();
    let string_table = node("080404b0", 1, &[], 0, &string_entries);
    let string_file_info = node("StringFileInfo", 1, &[], 0, &[string_table]);

    let translation_val = [0x04u8, 0x08, 0xB0, 0x04]; // 0x0804 (zh-CN), 0x04B0 (1200 UTF-16)
    let translation = node("Translation", 0, &translation_val, 4, &[]);
    let var_file_info = node("VarFileInfo", 1, &[], 0, &[translation]);

    node(
        "VS_VERSION_INFO",
        0,
        &fixed,
        fixed.len() as u16,
        &[string_file_info, var_file_info],
    )
}

/// 一个资源块：`DataSize` / `HeaderSize` / 类型 / 名 / 若干定长字段 / 数据（4 字节对齐）。
///
/// 注意 `HeaderSize` 把前面的 8 字节（`DataSize` + `HeaderSize` 自己）也算进去了——这是
/// rc.exe 的实际写法，少了 8 字节链接器会读歪。
fn block(out: &mut Vec<u8>, kind: u16, name: u16, data: &[u8], flags: u16, language: u16) {
    let mut header = Vec::with_capacity(32);
    ordinal(&mut header, kind);
    ordinal(&mut header, name);
    // 后续字段必须从 4 字节边界开始（类型+名一共 4 或 8 字节，通常是齐的）。
    while header.len() % 4 != 0 {
        header.push(0);
    }
    header.extend_from_slice(&0u32.to_le_bytes()); // DataVersion
    header.extend_from_slice(&flags.to_le_bytes());
    header.extend_from_slice(&language.to_le_bytes());
    header.extend_from_slice(&0u32.to_le_bytes()); // Version
    header.extend_from_slice(&0u32.to_le_bytes()); // Characteristics

    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&((header.len() + 8) as u32).to_le_bytes());
    out.extend_from_slice(&header);
    out.extend_from_slice(data);
    while out.len() % 4 != 0 {
        out.push(0);
    }
}

/// 资源号用 `0xFFFF + WORD` 的序数写法（不是名字字符串）。
fn ordinal(out: &mut Vec<u8>, id: u16) {
    out.extend_from_slice(&0xFFFFu16.to_le_bytes());
    out.extend_from_slice(&id.to_le_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<u8> {
        // 两个条目：16 像素和 256（目录里记 0），数据是占位字节，只为验证目录解析。
        let frames: [(&[u8], u8); 2] = [(&b"AAAA"[..], 16), (&b"BBBBBB"[..], 0)];
        let mut ico = vec![0, 0, 1, 0, frames.len() as u8, 0];
        let mut offset = (6 + 16 * frames.len()) as u32;
        for (data, size) in frames {
            ico.extend_from_slice(&[size, size, 0, 0]);
            ico.extend_from_slice(&1u16.to_le_bytes());
            ico.extend_from_slice(&32u16.to_le_bytes());
            ico.extend_from_slice(&(data.len() as u32).to_le_bytes());
            ico.extend_from_slice(&offset.to_le_bytes());
            offset += data.len() as u32;
        }
        for (data, _) in frames {
            ico.extend_from_slice(data);
        }
        ico
    }

    #[test]
    fn the_directory_is_read_back_in_order() {
        let ico = sample();
        let entries = entries(&ico).expect("目录应当能读出来");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].size, 16);
        assert_eq!(entries[0].data, b"AAAA");
        assert_eq!(entries[1].size, 0, "256 在目录里记 0");
        assert_eq!(entries[1].data, b"BBBBBB");
    }

    #[test]
    fn a_broken_ico_is_rejected_instead_of_panicking() {
        assert!(entries(b"").is_none());
        assert!(entries(b"\x00\x00\x01\x00\x05\x00").is_none(), "条目数超出文件长度");
        let mut ico = sample();
        ico.truncate(40);
        assert!(entries(&ico).is_none(), "数据被截断");
    }

    /// `.res` 的头部字段要能对得上：开头是空资源、每块的 DataSize/HeaderSize 与实际长度一致。
    /// 这个布局是照着 rc.exe 的输出比出来的，写歪了链接器不报错、资源管理器却读不到图标。
    #[test]
    fn the_resource_file_is_well_formed() {
        let ico = sample();
        let entries = entries(&ico).unwrap();
        let res = super::res(&entries);
        // 第一条必须是「空资源」：数据长度 0、类型 0、名 0、HeaderSize 32。
        assert_eq!(&res[0..4], &[0, 0, 0, 0], "空资源的数据长度为 0");
        assert_eq!(u32::from_le_bytes(res[4..8].try_into().unwrap()), 32);
        assert_eq!(&res[8..16], &[0xFF, 0xFF, 0, 0, 0xFF, 0xFF, 0, 0]);

        let mut at = 0;
        let mut blocks = 0;
        while at < res.len() {
            let size = u32::from_le_bytes(res[at..at + 4].try_into().unwrap()) as usize;
            let header = u32::from_le_bytes(res[at + 4..at + 8].try_into().unwrap()) as usize;
            assert_eq!(header, 32, "头部固定 32 字节");
            // 类型用序数写法，且只能是图标或图标组。
            assert_eq!(&res[at + 8..at + 10], &[0xFF, 0xFF]);
            let kind = u16::from_le_bytes(res[at + 10..at + 12].try_into().unwrap());
            assert!(kind == 0 || kind == RT_ICON || kind == RT_GROUP_ICON, "意外的资源类型 {kind}");
            let mut next = at + header + size; // HeaderSize 含 8 字节前缀
            while next % 4 != 0 {
                next += 1;
            }
            assert!(next <= res.len(), "资源块越界");
            blocks += 1;
            at = next;
        }
        assert_eq!(at, res.len(), "最后一块的末尾应当正好是文件末尾");
        assert_eq!(blocks, entries.len() + 2, "空资源 + 每个尺寸一条 + 一条图标组");
    }

    #[test]
    fn the_group_lists_every_entry_with_its_id() {
        let ico = sample();
        let entries = entries(&ico).unwrap();
        let group = group(&entries);
        assert_eq!(u16::from_le_bytes(group[4..6].try_into().unwrap()), 2);
        assert_eq!(group[6], 16);
        assert_eq!(u16::from_le_bytes(group[6 + 12..6 + 14].try_into().unwrap()), 1);
        assert_eq!(group[20], 0, "256 宽高记 0");
        assert_eq!(u16::from_le_bytes(group[20 + 12..20 + 14].try_into().unwrap()), 2);
    }
}
