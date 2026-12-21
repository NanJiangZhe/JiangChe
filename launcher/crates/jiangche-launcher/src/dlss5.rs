//! 实验性 DLSS 5 神经渲染（外置 ReShade64 + RenoDX / AMD Addon 方案）。
//!
//! - 开源依赖（`ReShade64.dll`、`renodx-dlss5-Chs.addon64`、`dlssnr_amd.addon64`、`reshade-shaders\`）
//!   位于 `<启动器目录>\bin\dlss5\`。
//! - 闭源模型 `nvngx_dlssnr.dll` 不随主包分发，由用户按需在线下载或本地导入至
//!   `<启动器目录>\data\dlss5\nvngx_dlssnr.dll`（永久保留，退出游戏绝不删除）。
//! - 启动游戏前按本机真实绝对路径动态生成 `bin\ReShade.ini`，并临时硬链接 `nvngx_dlssnr.dll`
//!   到 `bin\`、`bin\dlss5\` 与对应显卡插件目录，通过 `LARP_RESHADE_DLL` 在引擎 D3D12 设备创建前
//!   直接内载 `ReShade64.dll`（无需覆盖 `bin\dxgi.dll`，不与 Menyoo 冲突）；退出游戏时仅清理临时硬链接与 `ReShade.ini`。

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
        self.progress = Some("正在连接国内镜像（hf-mirror）下载 nvngx_dlssnr.dll...".into());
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

    /// 后台线程打开文件选择框导入本地 `nvngx_dlssnr.dll`，不阻塞 egui 主线程，且受 `self.busy()` 防重保护。
    pub fn start_import(&mut self, root: PathBuf) {
        if self.busy() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.cancel = None;
        self.notice = None;
        self.progress = Some("正在等待选择本地 nvngx_dlssnr.dll…".into());
        std::thread::spawn(move || {
            let res = match rfd::FileDialog::new()
                .set_title("选择 nvngx_dlssnr.dll")
                .add_filter("DLSS 5 模型 DLL", &["dll"])
                .pick_file()
            {
                Some(file) => import_local_model(&root, &file),
                None => Ok("已取消本地导入。".into()),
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
    let meta = fs::metadata(src).map_err(|e| format!("无法读取所选文件：{e}"))?;
    if !meta.is_file() || meta.len() < MIN_MODEL_BYTES {
        return Err("所选文件体积过小（正常 nvngx_dlssnr.dll 应大于 10 MB），请确认未选错文件。".into());
    }
    let dir = model_dir(root);
    fs::create_dir_all(&dir).map_err(|e| format!("创建 data\\dlss5 失败：{e}"))?;
    let dst = model_path(root);
    fs::copy(src, &dst).map_err(|e| format!("复制模型 DLL 失败：{e}"))?;
    Ok(format!(
        "已导入 nvngx_dlssnr.dll（{:.1} MB）至 data\\dlss5\\",
        meta.len() as f64 / (1024.0 * 1024.0)
    ))
}

pub fn remove_model(root: &Path) -> Result<String, String> {
    cleanup_staged(root);
    let dst = model_path(root);
    if dst.is_file() {
        fs::remove_file(&dst).map_err(|e| format!("删除模型 DLL 失败：{e}"))?;
    }
    Ok("已删除本地 nvngx_dlssnr.dll 并清理临时文件。".into())
}

fn download_model(
    root: &Path,
    tx: &mpsc::Sender<Event>,
    cancel: &AtomicBool,
) -> Result<String, String> {
    let dir = model_dir(root);
    fs::create_dir_all(&dir).map_err(|e| format!("创建 data\\dlss5 失败：{e}"))?;
    let tmp = dir.join("nvngx_dlssnr.dll.part");
    let dst = model_path(root);
    let mut last_err = String::new();

    for (idx, url) in MODEL_URLS.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            let _ = fs::remove_file(&tmp);
            return Err("已取消下载。".into());
        }
        let label = if idx == 0 {
            "正在从国内镜像（hf-mirror）下载 nvngx_dlssnr.dll..."
        } else {
            "国内镜像失败，正在回退 HuggingFace 官方源下载 nvngx_dlssnr.dll..."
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
            .map_err(|e| format!("无法调用 curl.exe：{e}"))?;

        loop {
            if cancel.load(Ordering::Relaxed) {
                let _ = child.kill();
                let _ = child.wait();
                let _ = fs::remove_file(&tmp);
                return Err("已取消下载。".into());
            }
            if let Ok(Some(status)) = child.try_wait() {
                if status.success()
                    && let Ok(meta) = fs::metadata(&tmp)
                    && meta.len() >= MIN_MODEL_BYTES
                {
                    let _ = fs::remove_file(&dst);
                    fs::rename(&tmp, &dst).map_err(|e| format!("保存模型 DLL 失败：{e}"))?;
                    return Ok(format!(
                        "下载完成！nvngx_dlssnr.dll（{:.1} MB）已保存至 data\\dlss5\\",
                        meta.len() as f64 / (1024.0 * 1024.0)
                    ));
                }
                let stderr = child
                    .wait_with_output()
                    .ok()
                    .map(|o| String::from_utf8_lossy(&o.stderr).trim().to_string())
                    .unwrap_or_default();
                last_err = if stderr.is_empty() {
                    format!("下载未完成（退出码 {:?}）", status.code())
                } else {
                    stderr
                };
                let _ = fs::remove_file(&tmp);
                break;
            }
            if let Ok(meta) = fs::metadata(&tmp) {
                let mb = meta.len() as f64 / (1024.0 * 1024.0);
                let _ = tx.send(Event::Progress(format!(
                    "正在下载 nvngx_dlssnr.dll（已下载 {mb:.1} MB）..."
                )));
            }
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
    }
    Err(format!("下载失败：{last_err}（也可手动下载后点「本地导入…」）"))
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
        .map_err(|e| format!("放置 {} 失败：{e}", dst.display()))
}

/// 清理临时硬链接/复制的模型与 `bin\ReShade.ini`，保持 `bin\` 洁净；绝不删除 `data\dlss5\nvngx_dlssnr.dll`。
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

/// 启动游戏前准备好动态绝对路径的 `bin\ReShade.ini` 与临时模型硬链接；退出时自动清理。
pub struct Running {
    root: Option<PathBuf>,
}

impl Running {
    pub fn none() -> Self {
        Self { root: None }
    }

    /// `is_nvidia = true` 加载 `bin\dlss5\nvidia\renodx-dlss5-Chs.addon64`；
    /// AMD 与 Intel Arc 均加载 `bin\dlss5\amd\dlssnr_amd.addon64` 实现全系显卡兼容。
    pub fn prepare(root: &Path, is_nvidia: bool) -> Result<Self, String> {
        if !runtime_ready(root) {
            return Err("缺少 bin\\dlss5\\ 开源运行库。".into());
        }
        let model = model_path(root);
        if !model_installed(root) {
            return Err("尚未下载或导入 nvngx_dlssnr.dll。".into());
        }

        let bin = root.join("bin");
        let rt = runtime_dir(root);
        let addon_dir = if is_nvidia { rt.join("nvidia") } else { rt.join("amd") };
        let shaders_dir = rt.join("reshade-shaders").join("Shaders");
        let textures_dir = rt.join("reshade-shaders").join("Textures");
        let preset_path = rt.join("ReShadePreset.ini");

        // 全部写入当前用户本机的真实绝对路径，避免 JiangCheVI.exe 切换工作目录后找不到 addon/shader。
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
            .map_err(|e| format!("写入 bin\\ReShade.ini 失败：{e}"))?;

        link_or_copy(&model, &bin.join("nvngx_dlssnr.dll"))?;
        link_or_copy(&model, &rt.join("nvngx_dlssnr.dll"))?;
        let _ = link_or_copy(&model, &addon_dir.join("nvngx_dlssnr.dll"));

        Ok(Self {
            root: Some(root.to_path_buf()),
        })
    }

    /// 放手临时文件清理（用户选择「启动后关闭启动器」时，避免把游戏正在用的 ReShade.ini 提前删掉）。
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
