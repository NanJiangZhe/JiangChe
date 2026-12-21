//! Streaming zstd + tar overlay payload reader with 32-byte `JCVIINST` trailer
//! and SHA-256 verification.

use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use sha2::{Digest, Sha256};

pub const TRAILER_MAGIC: &[u8; 8] = b"JCVIINST";
pub const TRAILER_LEN: u64 = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Trailer {
    pub offset: u64,
    pub len: u64,
    pub sha256_prefix: [u8; 8],
}

impl Trailer {
    pub fn parse(buf: &[u8]) -> Option<Self> {
        if buf.len() != TRAILER_LEN as usize {
            return None;
        }
        if &buf[0..8] != TRAILER_MAGIC {
            return None;
        }
        let offset = u64::from_le_bytes(buf[8..16].try_into().ok()?);
        let len = u64::from_le_bytes(buf[16..24].try_into().ok()?);
        let mut sha256_prefix = [0u8; 8];
        sha256_prefix.copy_from_slice(&buf[24..32]);
        Some(Self {
            offset,
            len,
            sha256_prefix,
        })
    }

    #[cfg(test)]
    pub fn to_bytes(self) -> [u8; TRAILER_LEN as usize] {
        let mut out = [0u8; TRAILER_LEN as usize];
        out[0..8].copy_from_slice(TRAILER_MAGIC);
        out[8..16].copy_from_slice(&self.offset.to_le_bytes());
        out[16..24].copy_from_slice(&self.len.to_le_bytes());
        out[24..32].copy_from_slice(&self.sha256_prefix);
        out
    }
}

pub fn read_trailer(exe_path: &Path) -> Result<Option<Trailer>, String> {
    let mut file = File::open(exe_path).map_err(|e| format!("Failed to open installer: {e}"))?;
    let total = file
        .metadata()
        .map_err(|e| format!("Failed to read installer metadata: {e}"))?
        .len();
    if total < TRAILER_LEN {
        return Ok(None);
    }
    file.seek(SeekFrom::End(-(TRAILER_LEN as i64)))
        .map_err(|e| format!("Failed to seek payload trailer: {e}"))?;
    let mut buf = [0u8; TRAILER_LEN as usize];
    file.read_exact(&mut buf)
        .map_err(|e| format!("Failed to read payload trailer: {e}"))?;
    let Some(trailer) = Trailer::parse(&buf) else {
        return Ok(None);
    };
    let end = trailer
        .offset
        .checked_add(trailer.len)
        .ok_or_else(|| "Payload offset overflow".to_string())?;
    if end + TRAILER_LEN != total || trailer.len == 0 {
        return Err(format!(
            "Invalid payload bounds: offset={} len={} file_len={}",
            trailer.offset, trailer.len, total
        ));
    }
    Ok(Some(trailer))
}

#[derive(Debug, Clone, Default)]
pub struct VerifyReport {
    pub payload_len: u64,
    pub sha256_hex_prefix: String,
    pub file_count: u64,
    pub total_uncompressed: u64,
}

struct HashProgressReader<R> {
    inner: R,
    remaining: u64,
    read_so_far: Arc<AtomicU64>,
    hasher: Sha256,
}

impl<R: Read> HashProgressReader<R> {
    fn new(inner: R, len: u64, read_so_far: Arc<AtomicU64>) -> Self {
        Self {
            inner,
            remaining: len,
            read_so_far,
            hasher: Sha256::new(),
        }
    }

    fn drain_remaining(&mut self) -> io::Result<()> {
        let mut buf = [0u8; 64 * 1024];
        while self.remaining > 0 {
            let want = (self.remaining as usize).min(buf.len());
            let n = self.inner.read(&mut buf[..want])?;
            if n == 0 {
                break;
            }
            self.hasher.update(&buf[..n]);
            self.remaining -= n as u64;
            self.read_so_far.fetch_add(n as u64, Ordering::Relaxed);
        }
        Ok(())
    }

    fn finalize_prefix(self) -> [u8; 8] {
        let digest = self.hasher.finalize();
        let mut prefix = [0u8; 8];
        prefix.copy_from_slice(&digest[..8]);
        prefix
    }
}

impl<R: Read> Read for HashProgressReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.remaining == 0 {
            return Ok(0);
        }
        let max = (self.remaining as usize).min(buf.len());
        let n = self.inner.read(&mut buf[..max])?;
        if n > 0 {
            self.hasher.update(&buf[..n]);
            self.remaining -= n as u64;
            self.read_so_far.fetch_add(n as u64, Ordering::Relaxed);
        }
        Ok(n)
    }
}

fn hex_8(bytes: &[u8; 8]) -> String {
    let mut s = String::with_capacity(16);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

pub fn verify_payload(exe_path: &Path) -> Result<VerifyReport, String> {
    let trailer = read_trailer(exe_path)?
        .ok_or_else(|| "Embedded payload not found (missing JCVIINST trailer)".to_string())?;
    let mut file = File::open(exe_path).map_err(|e| format!("Failed to open installer: {e}"))?;
    file.seek(SeekFrom::Start(trailer.offset))
        .map_err(|e| format!("Failed to seek payload: {e}"))?;

    let bytes_read = Arc::new(AtomicU64::new(0));
    let hashing = HashProgressReader::new(file, trailer.len, bytes_read);
    let decoder = zstd::stream::read::Decoder::new(hashing)
        .map_err(|e| format!("Failed to initialize zstd decoder: {e}"))?;
    let mut archive = tar::Archive::new(decoder);

    let mut file_count = 0u64;
    let mut total_uncompressed = 0u64;
    let entries = archive
        .entries()
        .map_err(|e| format!("Failed to read tar entries: {e}"))?;
    for entry in entries {
        let mut entry = entry.map_err(|e| format!("Corrupt archive entry: {e}"))?;
        let raw_path = entry
            .path()
            .map_err(|e| format!("Failed to decode entry path: {e}"))?
            .into_owned();
        let _ = sanitize_rel_path(&raw_path)?;
        if entry.header().entry_type().is_file() {
            file_count += 1;
            total_uncompressed += entry.size();
            io::copy(&mut entry, &mut io::sink())
                .map_err(|e| format!("Stream verify failed ({}): {e}", raw_path.display()))?;
        }
    }

    let mut hashing = archive.into_inner().finish().into_inner();
    hashing
        .drain_remaining()
        .map_err(|e| format!("Failed to drain payload stream: {e}"))?;
    let actual_prefix = hashing.finalize_prefix();
    if actual_prefix != trailer.sha256_prefix {
        return Err(format!(
            "SHA-256 mismatch: expected {}, got {}",
            hex_8(&trailer.sha256_prefix),
            hex_8(&actual_prefix)
        ));
    }

    Ok(VerifyReport {
        payload_len: trailer.len,
        sha256_hex_prefix: hex_8(&actual_prefix),
        file_count,
        total_uncompressed,
    })
}

pub fn sanitize_rel_path(path: &Path) -> Result<PathBuf, String> {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!("Rejected unsafe path entry: {}", path.display()));
            }
        }
    }
    if out.as_os_str().is_empty() {
        return Err("Rejected empty path entry".to_string());
    }
    Ok(out)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WriteDecision {
    Write(PathBuf),
    SkipPreserved,
}

pub fn decide_target(rel_path: &Path, dest_root: &Path) -> WriteDecision {
    let lower = rel_path.to_string_lossy().replace('\\', "/").to_ascii_lowercase();

    if lower == "data"
        || lower.starts_with("data/")
        || lower == "engine-home"
        || lower.starts_with("engine-home/")
        || lower.ends_with(".log")
        || lower.ends_with(".dmp")
        || lower.ends_with(".bak")
    {
        return WriteDecision::SkipPreserved;
    }

    let dest = dest_root.join(rel_path);

    if lower.ends_with(".ini") && dest.exists() {
        return WriteDecision::SkipPreserved;
    }

    if lower.starts_with("music/") && dest.exists() {
        return WriteDecision::SkipPreserved;
    }

    if (lower.starts_with("mods/") || lower == "bin/dxgi.dll.disabled")
        && lower.ends_with(".disabled")
    {
        let orig = rel_path.to_string_lossy();
        let active_rel_str = &orig[..orig.len() - ".disabled".len()];
        let active_rel = PathBuf::from(active_rel_str);
        if dest_root.join(&active_rel).is_file() {
            return WriteDecision::Write(active_rel);
        }
    }

    WriteDecision::Write(rel_path.to_path_buf())
}

#[derive(Debug, Clone, Default)]
pub struct ExtractReport {
    pub files_written: u64,
    pub files_preserved: u64,
    pub mods_updated_inplace: u64,
    pub sha256_hex_prefix: String,
}

#[derive(Debug, Clone)]
pub struct ProgressUpdate {
    pub fraction: f32,
    pub current_file: String,
}

pub fn extract_payload(
    exe_path: &Path,
    dest_root: &Path,
    mut on_progress: impl FnMut(ProgressUpdate),
) -> Result<ExtractReport, String> {
    let trailer = read_trailer(exe_path)?
        .ok_or_else(|| "Embedded payload not found (use an official Setup build)".to_string())?;
    fs::create_dir_all(dest_root)
        .map_err(|e| format!("Failed to create folder {}: {e}", dest_root.display()))?;

    let mut file = File::open(exe_path).map_err(|e| format!("Failed to open installer: {e}"))?;
    file.seek(SeekFrom::Start(trailer.offset))
        .map_err(|e| format!("Failed to seek payload: {e}"))?;

    let bytes_read = Arc::new(AtomicU64::new(0));
    let hashing = HashProgressReader::new(file, trailer.len, Arc::clone(&bytes_read));
    let decoder = zstd::stream::read::Decoder::new(hashing)
        .map_err(|e| format!("Failed to initialize zstd decoder: {e}"))?;
    let mut archive = tar::Archive::new(decoder);

    let mut report = ExtractReport::default();
    let entries = archive
        .entries()
        .map_err(|e| format!("Failed to read installer archive: {e}"))?;

    for entry in entries {
        let mut entry = entry.map_err(|e| format!("Failed to read archive entry: {e}"))?;
        let raw_path = entry
            .path()
            .map_err(|e| format!("Failed to decode file path: {e}"))?
            .into_owned();
        let rel = sanitize_rel_path(&raw_path)?;

        if entry.header().entry_type().is_dir() {
            let dir_path = dest_root.join(&rel);
            fs::create_dir_all(&dir_path)
                .map_err(|e| format!("Failed to create directory {}: {e}", dir_path.display()))?;
            continue;
        }
        if !entry.header().entry_type().is_file() {
            continue;
        }

        match decide_target(&rel, dest_root) {
            WriteDecision::SkipPreserved => {
                report.files_preserved += 1;
                io::copy(&mut entry, &mut io::sink())
                    .map_err(|e| format!("Failed skipping {}: {e}", rel.display()))?;
            }
            WriteDecision::Write(target_rel) => {
                if target_rel != rel {
                    report.mods_updated_inplace += 1;
                }
                let out_path = dest_root.join(&target_rel);
                if let Some(parent) = out_path.parent() {
                    fs::create_dir_all(parent)
                        .map_err(|e| format!("Failed to create parent dir {}: {e}", parent.display()))?;
                }
                let mut out_file = File::create(&out_path).map_err(|e| {
                    if e.raw_os_error() == Some(32) || e.raw_os_error() == Some(5) {
                        format!(
                            "Cannot overwrite {} (file may be in use; please close JiangChe and retry): {e}",
                            out_path.display()
                        )
                    } else {
                        format!("Failed to write {}: {e}", out_path.display())
                    }
                })?;
                io::copy(&mut entry, &mut out_file)
                    .map_err(|e| format!("Failed to write {}: {e}", out_path.display()))?;
                report.files_written += 1;
            }
        }

        let read_now = bytes_read.load(Ordering::Relaxed);
        let f = if trailer.len == 0 {
            0.98
        } else {
            (read_now as f64 / trailer.len as f64).clamp(0.0, 0.98) as f32
        };
        on_progress(ProgressUpdate {
            fraction: f,
            current_file: rel.to_string_lossy().to_string(),
        });
    }

    let mut hashing = archive.into_inner().finish().into_inner();
    hashing
        .drain_remaining()
        .map_err(|e| format!("Failed reading checksum trailer: {e}"))?;
    let actual_prefix = hashing.finalize_prefix();
    if actual_prefix != trailer.sha256_prefix {
        return Err(format!(
            "Integrity check failed (SHA-256 mismatch): expected {}, got {}",
            hex_8(&trailer.sha256_prefix),
            hex_8(&actual_prefix)
        ));
    }
    report.sha256_hex_prefix = hex_8(&actual_prefix);
    on_progress(ProgressUpdate {
        fraction: 1.0,
        current_file: "Verified".to_string(),
    });
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trailer_roundtrips_and_rejects_bad_magic() {
        let orig = Trailer {
            offset: 123_456,
            len: 789_012,
            sha256_prefix: [0xaa, 0xbb, 0xcc, 0xdd, 0x11, 0x22, 0x33, 0x44],
        };
        let bytes = orig.to_bytes();
        assert_eq!(Trailer::parse(&bytes), Some(orig));

        let mut bad = bytes;
        bad[0] = b'X';
        assert_eq!(Trailer::parse(&bad), None);
        assert_eq!(Trailer::parse(&bytes[..16]), None);
    }

    #[test]
    fn sanitize_rejects_traversal_and_absolute_paths() {
        assert!(sanitize_rel_path(Path::new("bin/JiangCheEngine.exe")).is_ok());
        assert!(sanitize_rel_path(Path::new("./presets/locations.tsv")).is_ok());
        assert!(sanitize_rel_path(Path::new("../evil.exe")).is_err());
        assert!(sanitize_rel_path(Path::new("bin/../../evil.exe")).is_err());
        assert!(sanitize_rel_path(Path::new("/etc/passwd")).is_err());
    }

    #[test]
    fn safe_overwrite_preserves_data_ini_and_music() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = tmp.path();

        assert_eq!(
            decide_target(Path::new("data/save01.sav"), root),
            WriteDecision::SkipPreserved
        );
        assert_eq!(
            decide_target(Path::new("engine-home/foo"), root),
            WriteDecision::SkipPreserved
        );
        assert_eq!(
            decide_target(Path::new("bin/debug.log"), root),
            WriteDecision::SkipPreserved
        );

        assert_eq!(
            decide_target(Path::new("bindings.ini"), root),
            WriteDecision::Write(PathBuf::from("bindings.ini"))
        );
        fs::write(root.join("bindings.ini"), b"custom").expect("write ini");
        assert_eq!(
            decide_target(Path::new("bindings.ini"), root),
            WriteDecision::SkipPreserved
        );

        fs::create_dir_all(root.join("music")).expect("mkdir music");
        fs::write(root.join("music/00-custom.mp3"), b"mp3").expect("write mp3");
        assert_eq!(
            decide_target(Path::new("music/00-custom.mp3"), root),
            WriteDecision::SkipPreserved
        );
        assert_eq!(
            decide_target(Path::new("music/01-new.mp3"), root),
            WriteDecision::Write(PathBuf::from("music/01-new.mp3"))
        );
    }

    #[test]
    fn disabled_mod_updates_enabled_counterpart_in_place() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = tmp.path();
        fs::create_dir_all(root.join("mods")).expect("mkdir mods");

        assert_eq!(
            decide_target(Path::new("mods/ghst-trainer.dll.disabled"), root),
            WriteDecision::Write(PathBuf::from("mods/ghst-trainer.dll.disabled"))
        );

        fs::write(root.join("mods/ghst-trainer.dll"), b"old").expect("write active");
        assert_eq!(
            decide_target(Path::new("mods/ghst-trainer.dll.disabled"), root),
            WriteDecision::Write(PathBuf::from("mods/ghst-trainer.dll"))
        );
    }

    #[test]
    fn disabled_dxgi_updates_enabled_menyoo_in_place() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = tmp.path();
        fs::create_dir_all(root.join("bin")).expect("mkdir bin");

        assert_eq!(
            decide_target(Path::new("bin/dxgi.dll.disabled"), root),
            WriteDecision::Write(PathBuf::from("bin/dxgi.dll.disabled"))
        );

        fs::write(root.join("bin/dxgi.dll"), b"old_menyoo").expect("write dxgi");
        assert_eq!(
            decide_target(Path::new("bin/dxgi.dll.disabled"), root),
            WriteDecision::Write(PathBuf::from("bin/dxgi.dll"))
        );
    }
}
