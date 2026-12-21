//! Experimental DLSS 5 neural rendering (external ReShade64 + RenoDX / AMD Addon).
//!
//! - Open-source runtime (`ReShade64.dll`, `renodx-dlss5-Chs.addon64`, `dlssnr_amd.addon64`,
//!   `reshade-shaders\`) lives in `<launcher dir>\bin\dlss5\`.
//! - The proprietary model `nvngx_dlssnr.dll` is not bundled; users download or import it to
//!   `<launcher dir>\data\dlss5\nvngx_dlssnr.dll` (kept permanently, never removed on exit).
//! - Before launch, generates `bin\ReShade.ini` with local absolute paths and temporarily hard-links
//!   `nvngx_dlssnr.dll` into `bin\`, `bin\dlss5\`, and the matching GPU addon directory, loading
//!   `ReShade64.dll` via `LARP_RESHADE_DLL` before engine D3D12 device creation (no `dxgi.dll`
//!   replacement, no Menyoo conflict). Only temporary links and `ReShade.ini` are cleaned on exit.

use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const MIN_MODEL_BYTES: u64 = 10 * 1024 * 1024;

pub const MODEL_URLS: [&str; 2] = [
    "https://hf-mirror.com/Bandukids/DLSS-Runtimes/resolve/main/nvngx_dlssnr.dll",
    "https://huggingface.co/Bandukids/DLSS-Runtimes/resolve/main/nvngx_dlssnr.dll",
];

#[derive(Debug, Default)]
pub struct State {
    pub progress: Option<String>,
    pub notice: Option<(String, bool)>,
    rx: Option<Receiver<Event>>,
    cancel: Option<Arc<AtomicBool>>,
}

enum Event {
    Progress(String),
    Done(Result<String, String>),
}

impl State {
    pub fn busy(&self) -> bool {
        self.rx.is_some()
    }

    pub fn can_cancel(&self) -> bool {
        self.cancel.is_some()
    }

    pub fn poll(&mut self) {
        let Some(rx) = &self.rx else {
            return;
        };
        let mut finished = false;
        while let Ok(ev) = rx.try_recv() {
            match ev {
                Event::Progress(msg) => self.progress = Some(msg),
                Event::Done(res) => {
                    finished = true;
                    self.progress = None;
                    match res {
                        Ok(msg) => self.notice = Some((msg, true)),
                        Err(err) => self.notice = Some((err, false)),
                    }
                }
            }
        }
        if finished {
            self.rx = None;
            self.cancel = None;
        }
    }

    pub fn start_download(&mut self, root: PathBuf) {
        if self.busy() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        self.rx = Some(rx);
        self.cancel = Some(Arc::clone(&cancel));
        self.notice = None;
        self.progress = Some("Connecting to mirror (hf-mirror) to download nvngx_dlssnr.dll...".into());
        std::thread::spawn(move || {
            let res = download_model(&root, &tx, &cancel);
            let _ = tx.send(Event::Done(res));
        });
    }

    pub fn cancel_download(&mut self) {
        if let Some(c) = &self.cancel {
            c.store(true, Ordering::Relaxed);
        }
    }

    /// Opens a file picker on a background thread to import a local `nvngx_dlssnr.dll` without blocking egui.
    pub fn start_import(&mut self, root: PathBuf) {
        if self.busy() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.cancel = None;
        self.notice = None;
        self.progress = Some("Waiting for local nvngx_dlssnr.dll selection...".into());
        std::thread::spawn(move || {
            let res = match rfd::FileDialog::new()
                .set_title("Select nvngx_dlssnr.dll")
                .add_filter("DLSS 5 model DLL", &["dll"])
                .pick_file()
            {
                Some(file) => import_local_model(&root, &file),
                None => Ok("Local import cancelled.".into()),
            };
            let _ = tx.send(Event::Done(res));
        });
    }
}

pub fn runtime_dir(root: &Path) -> PathBuf {
    root.join("bin").join("dlss5")
}

pub fn model_dir(root: &Path) -> PathBuf {
    root.join("data").join("dlss5")
}

pub fn model_path(root: &Path) -> PathBuf {
    model_dir(root).join("nvngx_dlssnr.dll")
}

pub fn runtime_ready(root: &Path) -> bool {
    let rt = runtime_dir(root);
    rt.join("ReShade64.dll").is_file()
        && (rt.join("nvidia").join("renodx-dlss5-Chs.addon64").is_file()
            || rt.join("amd").join("dlssnr_amd.addon64").is_file())
}

pub fn model_size_mb(root: &Path) -> Option<f64> {
    let meta = fs::metadata(model_path(root)).ok()?;
    if meta.is_file() && meta.len() >= MIN_MODEL_BYTES {
        Some(meta.len() as f64 / (1024.0 * 1024.0))
    } else {
        None
    }
}

pub fn model_installed(root: &Path) -> bool {
    model_size_mb(root).is_some()
}

pub fn import_local_model(root: &Path, src: &Path) -> Result<String, String> {
    let meta = fs::metadata(src).map_err(|e| format!("Failed to read selected file: {e}"))?;
    if !meta.is_file() || meta.len() < MIN_MODEL_BYTES {
        return Err("Selected file is too small (a valid nvngx_dlssnr.dll should be > 10 MB).".into());
    }
    let dir = model_dir(root);
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create data\\dlss5: {e}"))?;
    let dst = model_path(root);
    fs::copy(src, &dst).map_err(|e| format!("Failed to copy model DLL: {e}"))?;
    Ok(format!(
        "Imported nvngx_dlssnr.dll ({:.1} MB) to data\\dlss5\\",
        meta.len() as f64 / (1024.0 * 1024.0)
    ))
}

pub fn remove_model(root: &Path) -> Result<String, String> {
    cleanup_staged(root);
    let dst = model_path(root);
    if dst.is_file() {
        fs::remove_file(&dst).map_err(|e| format!("Failed to remove model DLL: {e}"))?;
    }
    Ok("Removed local nvngx_dlssnr.dll and cleaned temporary files.".into())
}

fn download_model(
    root: &Path,
    tx: &mpsc::Sender<Event>,
    cancel: &AtomicBool,
) -> Result<String, String> {
    let dir = model_dir(root);
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create data\\dlss5: {e}"))?;
    let tmp = dir.join("nvngx_dlssnr.dll.part");
    let dst = model_path(root);
    let mut last_err = String::new();

    for (idx, url) in MODEL_URLS.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            let _ = fs::remove_file(&tmp);
            return Err("Download cancelled.".into());
        }
        let label = if idx == 0 {
            "Downloading nvngx_dlssnr.dll from mirror (hf-mirror)..."
        } else {
            "Mirror failed, falling back to HuggingFace for nvngx_dlssnr.dll..."
        };
        let _ = tx.send(Event::Progress(label.into()));
        let _ = fs::remove_file(&tmp);

        let mut child = Command::new("curl.exe")
            .args([
                "-L",
                "--fail",
                "--silent",
                "--show-error",
                "--connect-timeout",
                "10",
                "--retry",
                "1",
                "-o",
            ])
            .arg(&tmp)
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("Failed to invoke curl.exe: {e}"))?;

        loop {
            if cancel.load(Ordering::Relaxed) {
                let _ = child.kill();
                let _ = child.wait();
                let _ = fs::remove_file(&tmp);
                return Err("Download cancelled.".into());
            }
            if let Ok(Some(status)) = child.try_wait() {
                if status.success()
                    && let Ok(meta) = fs::metadata(&tmp)
                    && meta.len() >= MIN_MODEL_BYTES
                {
                    let _ = fs::remove_file(&dst);
                    fs::rename(&tmp, &dst).map_err(|e| format!("Failed to save model DLL: {e}"))?;
                    return Ok(format!(
                        "Download complete! nvngx_dlssnr.dll ({:.1} MB) saved to data\\dlss5\\",
                        meta.len() as f64 / (1024.0 * 1024.0)
                    ));
                }
                let stderr = child
                    .wait_with_output()
                    .ok()
                    .map(|o| String::from_utf8_lossy(&o.stderr).trim().to_string())
                    .unwrap_or_default();
                last_err = if stderr.is_empty() {
                    format!("Download incomplete (exit code {:?})", status.code())
                } else {
                    stderr
                };
                let _ = fs::remove_file(&tmp);
                break;
            }
            if let Ok(meta) = fs::metadata(&tmp) {
                let mb = meta.len() as f64 / (1024.0 * 1024.0);
                let _ = tx.send(Event::Progress(format!(
                    "Downloading nvngx_dlssnr.dll ({mb:.1} MB)..."
                )));
            }
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
    }
    Err(format!("Download failed: {last_err} (you can also download manually and click \"Import local...\")"))
}

fn link_or_copy(src: &Path, dst: &Path) -> Result<(), String> {
    if dst.exists() {
        let _ = fs::remove_file(dst);
    }
    if fs::hard_link(src, dst).is_ok() {
        return Ok(());
    }
    fs::copy(src, dst)
        .map(drop)
        .map_err(|e| format!("Failed to place {}: {e}", dst.display()))
}

/// Removes temporary hard-linked/copied model files and `bin\ReShade.ini` while keeping `data\dlss5\nvngx_dlssnr.dll`.
pub fn cleanup_staged(root: &Path) {
    let bin = root.join("bin");
    let rt = runtime_dir(root);
    for p in [
        bin.join("nvngx_dlssnr.dll"),
        bin.join("ReShade.ini"),
        rt.join("nvngx_dlssnr.dll"),
        rt.join("nvidia").join("nvngx_dlssnr.dll"),
        rt.join("amd").join("nvngx_dlssnr.dll"),
    ] {
        let _ = fs::remove_file(p);
    }
}

/// Stages `bin\ReShade.ini` with absolute paths and temporary model hard links before launch; cleans up on drop.
pub struct Running {
    root: Option<PathBuf>,
}

impl Running {
    pub fn none() -> Self {
        Self { root: None }
    }

    /// When `is_nvidia` is true, loads `bin\dlss5\nvidia\renodx-dlss5-Chs.addon64`;
    /// AMD and Intel Arc both load `bin\dlss5\amd\dlssnr_amd.addon64`.
    pub fn prepare(root: &Path, is_nvidia: bool) -> Result<Self, String> {
        if !runtime_ready(root) {
            return Err("Missing open-source runtime under bin\\dlss5\\.".into());
        }
        let model = model_path(root);
        if !model_installed(root) {
            return Err("nvngx_dlssnr.dll has not been downloaded or imported yet.".into());
        }

        let bin = root.join("bin");
        let rt = runtime_dir(root);
        let addon_dir = if is_nvidia { rt.join("nvidia") } else { rt.join("amd") };
        let shaders_dir = rt.join("reshade-shaders").join("Shaders");
        let textures_dir = rt.join("reshade-shaders").join("Textures");
        let preset_path = rt.join("ReShadePreset.ini");

        // Write absolute paths so JiangCheVI.exe finds addons and shaders regardless of working directory.
        let ini_text = format!(
            "[ADDON]\r\n\
             AddonPath={}\r\n\
             [GENERAL]\r\n\
             EffectSearchPaths={}\\**\r\n\
             TextureSearchPaths={}\\**\r\n\
             PresetPath={}\r\n\
             NoReloadOnInit=1\r\n\
             PerformanceMode=0\r\n\
             [OVERLAY]\r\n\
             TutorialProgress=4\r\n\
             [INPUT]\r\n\
             KeyOverlay=36,0,0,0\r\n",
            addon_dir.display(),
            shaders_dir.display(),
            textures_dir.display(),
            preset_path.display(),
        );
        fs::write(bin.join("ReShade.ini"), ini_text)
            .map_err(|e| format!("Failed to write bin\\ReShade.ini: {e}"))?;

        link_or_copy(&model, &bin.join("nvngx_dlssnr.dll"))?;
        link_or_copy(&model, &rt.join("nvngx_dlssnr.dll"))?;
        let _ = link_or_copy(&model, &addon_dir.join("nvngx_dlssnr.dll"));

        Ok(Self {
            root: Some(root.to_path_buf()),
        })
    }

    /// Disables cleanup on drop (used when closing the launcher after starting the game so ReShade.ini stays in place).
    pub fn detach(&mut self) {
        let _ = self.root.take();
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(root) = self.root.take() {
            cleanup_staged(&root);
        }
    }
}
