//! `.ico` parsing and the two ways to emit it as Win32 resources:
//!
//! * Link time: `build.rs` converts `.ico` into `.res` so the linker embeds it directly in the
//!   exe resource section -- this is the real icon source read by Explorer, the taskbar, and the
//!   title bar.
//! * Runtime: `icon::patch_exe` uses `UpdateResource` to patch an already-built exe (for old
//!   packages).
//!
//! Both paths write `RT_ICON` entries from the ICO directory, so parsing lives here. Uses `std`
//! only and is pulled directly into `build.rs` via `#[path]`.

/// Metadata and raw payload for one icon entry (PNG or 32-bit BMP, copied verbatim).
pub struct Entry<'a> {
    /// Width and height (square); 256 is stored as 0 in the ICO directory.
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
/// MOVEABLE | DISCARDABLE, matching what rc.exe writes for `RT_ICON`.
const MEMORY_FLAGS: u16 = 0x1010;
/// Icon groups are pure data, so rc.exe also sets PURE (0x20).
const MEMORY_FLAGS_PURE: u16 = 0x1030;

/// Read every entry from `.ico`. Returns `None` on any out-of-bounds input and never panics,
/// since this runs at build time.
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

/// `GRPICONDIR`: lists the sizes in this icon group for Explorer, with resource IDs 1..=N.
pub fn group(entries: &[Entry<'_>]) -> Vec<u8> {
    let mut out = Vec::with_capacity(6 + entries.len() * 14);
    out.extend_from_slice(&0u16.to_le_bytes()); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // type: icon
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    for (index, entry) in entries.iter().enumerate() {
        out.push(entry.size); // width (256 stored as 0)
        out.push(entry.size); // height
        out.push(0); // palette
        out.push(0); // reserved
        out.extend_from_slice(&entry.planes.to_le_bytes());
        out.extend_from_slice(&entry.bits.to_le_bytes());
        out.extend_from_slice(&(entry.data.len() as u32).to_le_bytes());
        out.extend_from_slice(&((index + 1) as u16).to_le_bytes()); // matching RT_ICON resource ID
    }
    out
}

/// Build a linker-ready `.res`: one `RT_ICON` per size plus one `RT_GROUP_ICON` (ID 1).
///
/// The file must begin with an empty dummy resource (size 0, type 0, name 0) so the linker
/// recognizes it as a resource file rather than an empty object file. The byte layout matches
/// rc.exe field for field.
pub fn res(entries: &[Entry<'_>]) -> Vec<u8> {
    let mut out = Vec::new();
    block(&mut out, 0, 0, &[], 0x0000, 0x0000);
    for (index, entry) in entries.iter().enumerate() {
        block(&mut out, RT_ICON, (index + 1) as u16, entry.data, MEMORY_FLAGS, LANGUAGE);
    }
    block(&mut out, RT_GROUP_ICON, 1, &group(entries), MEMORY_FLAGS_PURE, LANGUAGE);
    out
}

/// Build a `.res` containing the icon plus standard PE `VS_VERSION_INFO` version/copyright data.
pub fn res_with_version(entries: &[Entry<'_>], version_blob: &[u8]) -> Vec<u8> {
    let mut out = res(entries);
    if !version_blob.is_empty() {
        block(&mut out, RT_VERSION, 1, version_blob, MEMORY_FLAGS_PURE, LANGUAGE_ZH_CN);
    }
    out
}

/// Construct Windows PE `VS_VERSION_INFO` (UTF-16LE, Simplified Chinese `080404b0`).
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

/// One resource block: `DataSize` / `HeaderSize` / type / name / fixed fields / data (4-byte aligned).
///
/// Note that `HeaderSize` includes the leading 8 bytes (`DataSize` + `HeaderSize` itself); this
/// matches rc.exe's output -- omitting those 8 bytes causes the linker to misread the block.
fn block(out: &mut Vec<u8>, kind: u16, name: u16, data: &[u8], flags: u16, language: u16) {
    let mut header = Vec::with_capacity(32);
    ordinal(&mut header, kind);
    ordinal(&mut header, name);
    // Following fields must start on a 4-byte boundary (type + name is 4 or 8 bytes, usually aligned).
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

/// Write a resource ID in `0xFFFF + WORD` ordinal form (not a string name).
fn ordinal(out: &mut Vec<u8>, id: u16) {
    out.extend_from_slice(&0xFFFFu16.to_le_bytes());
    out.extend_from_slice(&id.to_le_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<u8> {
        // Two entries: 16 px and 256 px (recorded as 0 in the directory) with placeholder payloads.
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
        let entries = entries(&ico).expect("directory should parse");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].size, 16);
        assert_eq!(entries[0].data, b"AAAA");
        assert_eq!(entries[1].size, 0, "256 is stored as 0 in the directory");
        assert_eq!(entries[1].data, b"BBBBBB");
    }

    #[test]
    fn a_broken_ico_is_rejected_instead_of_panicking() {
        assert!(entries(b"").is_none());
        assert!(entries(b"\x00\x00\x01\x00\x05\x00").is_none(), "entry count exceeds file length");
        let mut ico = sample();
        ico.truncate(40);
        assert!(entries(&ico).is_none(), "payload is truncated");
    }

    /// `.res` header fields must line up: leading empty resource and consistent DataSize/HeaderSize.
    /// This layout matches rc.exe output; a bad layout silently prevents Explorer from reading icons.
    #[test]
    fn the_resource_file_is_well_formed() {
        let ico = sample();
        let entries = entries(&ico).unwrap();
        let res = super::res(&entries);
        // First block must be the empty resource: data length 0, type 0, name 0, HeaderSize 32.
        assert_eq!(&res[0..4], &[0, 0, 0, 0], "empty resource has zero data length");
        assert_eq!(u32::from_le_bytes(res[4..8].try_into().unwrap()), 32);
        assert_eq!(&res[8..16], &[0xFF, 0xFF, 0, 0, 0xFF, 0xFF, 0, 0]);

        let mut at = 0;
        let mut blocks = 0;
        while at < res.len() {
            let size = u32::from_le_bytes(res[at..at + 4].try_into().unwrap()) as usize;
            let header = u32::from_le_bytes(res[at + 4..at + 8].try_into().unwrap()) as usize;
            assert_eq!(header, 32, "header is always 32 bytes");
            // Type uses ordinal form and must be empty, icon, or icon group.
            assert_eq!(&res[at + 8..at + 10], &[0xFF, 0xFF]);
            let kind = u16::from_le_bytes(res[at + 10..at + 12].try_into().unwrap());
            assert!(kind == 0 || kind == RT_ICON || kind == RT_GROUP_ICON, "unexpected resource type {kind}");
            let mut next = at + header + size; // HeaderSize includes the 8-byte prefix
            while next % 4 != 0 {
                next += 1;
            }
            assert!(next <= res.len(), "resource block out of bounds");
            blocks += 1;
            at = next;
        }
        assert_eq!(at, res.len(), "last block should end exactly at EOF");
        assert_eq!(blocks, entries.len() + 2, "empty resource + one per size + one icon group");
    }

    #[test]
    fn the_group_lists_every_entry_with_its_id() {
        let ico = sample();
        let entries = entries(&ico).unwrap();
        let group = group(&entries);
        assert_eq!(u16::from_le_bytes(group[4..6].try_into().unwrap()), 2);
        assert_eq!(group[6], 16);
        assert_eq!(u16::from_le_bytes(group[6 + 12..6 + 14].try_into().unwrap()), 1);
        assert_eq!(group[20], 0, "256 width/height is stored as 0");
        assert_eq!(u16::from_le_bytes(group[20 + 12..20 + 14].try_into().unwrap()), 2);
    }
}
