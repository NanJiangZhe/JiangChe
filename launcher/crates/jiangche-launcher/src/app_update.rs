//! 更新功能的窗口这一侧：地址从哪来、检查、下载、以及那些状态怎么显示。

use std::path::PathBuf;
use std::sync::mpsc::{self, TryRecvError};

use crate::app::App;
use crate::picker;
use crate::update::{self, Entry, Manifest};

/// 更新这件事现在的状态。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Update {
    /// 还没查过（或者没有配置地址）。
    #[default]
    Idle,
    Checking,
    /// 已经是最新（版本号给出来）。
    Latest(String),
    /// 有得更新：清单 + 要下的文件。
    Available(Box<Manifest>, Vec<Entry>),
    /// 有公告：清单里的版本比本机新，但文件放在网盘（不能自动下载）。
    Announced(Box<Manifest>),
    /// 正在下载 `done / total`。
    Applying { done: usize, total: usize },
    /// 下完了，下一次启动时换成新版。
    Applied(String),
    Failed(String),
}

impl Update {
    /// 卡片右上角那个状态字。
    pub fn summary(&self) -> String {
        match self {
            Update::Idle => "未检查".to_string(),
            Update::Checking => "正在检查…".to_string(),
            // 显示**本机**的版本，不是服务器上那一串：服务器那条是给「有没有新版」用的，
            // 摆在界面上会让人以为自己装的还是旧包。
            Update::Latest(_) => format!(
                "已是最新（本机 v{} · {}）",
                crate::about::VERSION,
                crate::about::BUILD
            ),
            Update::Available(manifest, stale) => {
                format!("有新版本 {}（{} 个文件）", manifest.version, stale.len())
            }
            Update::Announced(manifest) => format!("有新版本 {}（网盘下载）", manifest.version),
            Update::Applying { done, total } => format!("正在下载 {done}/{total}"),
            Update::Applied(text) => text.clone(),
            Update::Failed(error) => format!("检查失败：{error}"),
        }
    }

    pub fn busy(&self) -> bool {
        matches!(self, Update::Checking | Update::Applying { .. })
    }
}

/// 被「忽略此版本」记下的版本号：存在软件目录里，换电脑就重新提示。
fn skipped_version() -> Option<String> {
    let path = picker::launcher_dir()?.join("update-skipped.txt");
    let text = std::fs::read_to_string(path).ok()?;
    let text = text.trim().to_string();
    (!text.is_empty()).then_some(text)
}

impl App {
    /// 「忽略此版本」：记下版本号，下一次检查不再为它弹公告。
    pub fn ignore_announcement(&mut self) {
        let Update::Announced(manifest) = &self.update else { return };
        if let Some(dir) = picker::launcher_dir() {
            let _ = std::fs::write(dir.join("update-skipped.txt"), manifest.version.trim());
        }
        self.update = Update::Latest(manifest.version.clone());
    }

    /// 「去下载」：用系统浏览器打开网盘地址。
    pub fn open_announcement(&mut self) {
        let Update::Announced(manifest) = &self.update else { return };
        let Some(url) = manifest.effective_download_url() else { return };
        open_url(&url);
    }
}

/// 用系统默认浏览器打开一个地址（ShellExecuteW；不经过 cmd，`&` 之类的字符不会被吃掉）。
pub fn open_url(url: &str) {
    #[cfg(windows)]
    {
        use windows::core::HSTRING;
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let operation = HSTRING::from("open");
        let file = HSTRING::from(url);
        // SAFETY: 只把两个以 NUL 结尾的字符串交给系统，不保留返回值。
        unsafe {
            ShellExecuteW(
                None,
                windows::core::PCWSTR(operation.as_ptr()),
                windows::core::PCWSTR(file.as_ptr()),
                None,
                None,
                SW_SHOWNORMAL,
            );
        }
    }
    #[cfg(not(windows))]
    {
        let _ = url;
    }
}

/// 后台任务的回话。
pub enum Word {
    Line(String),
    Checked(Box<Manifest>, Vec<Entry>, String),
    Progress(usize, usize),
    Applied(String),
    Failed(String),
}

impl App {
    /// 更新地址：`<exe 目录>/update.txt` 写的 + 内置的；一个都没有就是空。
    /// 大文件走网盘时只有一个源，多写几行就是一串备源，前一个挂了自动试后一个。
    pub fn find_update_url(&mut self) {
        if !self.update_sources.is_empty() {
            return;
        }
        let Some(dir) = picker::launcher_dir() else { return };
        self.update_sources = update::sources_from_dir(&dir);
        if self.update_url.is_none() {
            self.update_url = self.update_sources.first().cloned();
        }
        if self.update_url_text.is_empty() {
            // 文本框里显示的是**本地文件**写的那些（内置源不该被保存回文件）。
            let local = update::urls_from_dir(&dir);
            if !local.is_empty() {
                self.update_url_text = local.join("\n");
            }
        }
    }

    /// 把卡片里填的地址写回 `<exe 目录>/update.txt`：分发者换地址不用开记事本。
    /// 一行一个，前一个连不上就试下一个；全部清空则只留内置源。
    pub fn save_update_url(&mut self) {
        let Some(root) = picker::launcher_dir() else {
            self.update = Update::Failed("找不到软件目录".into());
            return;
        };
        let mut urls = Vec::new();
        for line in self.update_url_text.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if !(line.starts_with("http://") || line.starts_with("https://")) {
                self.update = Update::Failed(format!("地址要以 http:// 或 https:// 开头：{line}"));
                return;
            }
            if !urls.iter().any(|seen: &String| seen.eq_ignore_ascii_case(line)) {
                urls.push(line.to_string());
            }
        }
        let mut text = String::from(
            "# 更新地址：清单（update.json）的完整地址，一行一个。\r\n\
             # 前一个连不上会自动试下一个；全部清空则只用启动器内置的源。\r\n",
        );
        for url in &urls {
            text.push_str(url);
            text.push_str("\r\n");
        }
        let path = root.join(update::URL_FILE);
        match std::fs::write(&path, text) {
            Ok(()) => {
                self.update_sources = urls.clone();
                for url in update::DEFAULT_SOURCES {
                    if !self.update_sources.iter().any(|seen| seen.eq_ignore_ascii_case(url)) {
                        self.update_sources.push((*url).to_string());
                    }
                }
                self.update_url = self.update_sources.first().cloned();
                self.update = Update::Idle;
                self.notice = Some(format!("更新地址已写入 {}", path.display()));
            }
            Err(error) => self.update = Update::Failed(format!("{}: {error}", path.display())),
        }
    }

    pub fn check_updates(&mut self) {
        self.find_update_url();
        if self.update_sources.is_empty() {
            self.update = Update::Failed(format!(
                "没有更新地址：在软件目录放一个 {} 写上地址",
                update::URL_FILE
            ));
            return;
        }
        let Some(root) = picker::launcher_dir() else {
            self.update = Update::Failed("找不到软件目录".into());
            return;
        };
        if self.update.busy() {
            return;
        }
        let sources = self.update_sources.clone();
        let (tx, rx) = mpsc::channel();
        self.update = Update::Checking;
        self.update_rx = Some(rx);
        std::thread::spawn(move || {
            // 逐个试：第一个读出清单的源就是「这次用的源」，下载也走它。
            match update::fetch_first(&sources) {
                Ok((manifest, url)) => {
                    let stale = manifest.stale(&root);
                    let _ = tx.send(Word::Checked(Box::new(manifest), stale, url));
                }
                Err(error) => {
                    let _ = tx.send(Word::Failed(error));
                }
            }
        });
    }

    pub fn apply_update(&mut self) {
        let Update::Available(_, stale) = self.update.clone() else {
            return;
        };
        let (Some(url), Some(root)) = (self.update_url.clone(), picker::launcher_dir()) else {
            self.update = Update::Failed("没有更新地址或软件目录".into());
            return;
        };
        // 清单地址的目录才是基址（`.../update.json` 不能直接拼文件名）。
        let base = update::base_of(&url);
        let total = stale.len();
        let (tx, rx) = mpsc::channel();
        self.update = Update::Applying { done: 0, total };
        self.update_rx = Some(rx);
        std::thread::spawn(move || {
            let me = std::env::current_exe().ok();
            let mut done = 0;
            for entry in &stale {
                // 安全路径校验：拦截绝对路径、驱动器盘符与 `..` 路径穿越，防止恶意清单覆写软件目录外文件。
                let rel = entry.path.trim();
                let bad_path = rel.is_empty()
                    || rel.starts_with('/')
                    || rel.starts_with('\\')
                    || rel.contains(':')
                    || rel.split(['/', '\\']).any(|seg| seg == "..");
                if bad_path {
                    let _ = tx.send(Word::Failed(format!("安全拦截：更新清单包含非法路径（{rel}）")));
                    return;
                }
                let mut target = root.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
                // 启动器自己：写 `.new`，下一次启动换上去（现在这个文件正被占用）。
                let is_me = me.as_deref().is_some_and(|exe| {
                    entry
                        .path
                        .rsplit('/')
                        .next()
                        .is_some_and(|name| exe.file_name().is_some_and(|own| own == name))
                });
                if is_me && let Some(exe) = me.as_deref() {
                    target = update::staged_name(exe);
                }
                let _ = tx.send(Word::Line(format!("更新：{}", entry.path)));
                match update::download_file(&base, entry, &target) {
                    Ok(_) => {
                        done += 1;
                        let _ = tx.send(Word::Progress(done, total));
                    }
                    Err(error) => {
                        let _ = tx.send(Word::Failed(error));
                        return;
                    }
                }
            }
            let _ = tx.send(Word::Applied(format!(
                "已更新 {done} 个文件，重启启动器生效"
            )));
        });
    }

    /// 收下后台任务的消息。
    pub(crate) fn poll_update(&mut self) {
        let Some(rx) = self.update_rx.take() else {
            return;
        };
        let mut keep = true;
        loop {
            match rx.try_recv() {
                Ok(Word::Line(line)) => self.log_line(format!("== {line} ==")),
                Ok(Word::Checked(manifest, stale, url)) => {
                    // 记住这个能用的源：后面的下载、下次检查都先试它。
                    if let Some(at) = self
                        .update_sources
                        .iter()
                        .position(|seen| seen.eq_ignore_ascii_case(&url))
                    {
                        let used = self.update_sources.remove(at);
                        self.update_sources.insert(0, used);
                    }
                    self.update_url = Some(url);
                    // 公告：版本比本机新，并且这一份**不能自动装**——
                    // 要么只给了网盘地址，要么压根没有文件列表（纯公告）。
                    // 有 files 又没 url 的才是老的「自动下载」清单，走 Available。
                    let newer = update::is_newer(&manifest.version, crate::about::BUILD);
                    let announce_only = manifest.url.is_some() || manifest.files.is_empty();
                    let skipped = skipped_version();
                    self.update = if newer
                        && announce_only
                        && skipped.as_deref() != Some(manifest.version.trim())
                    {
                        Update::Announced(manifest)
                    } else if stale.is_empty() {
                        Update::Latest(manifest.version.clone())
                    } else {
                        Update::Available(manifest, stale)
                    };
                }
                Ok(Word::Progress(done, total)) => self.update = Update::Applying { done, total },
                Ok(Word::Applied(text)) => {
                    self.update = Update::Applied(text);
                    keep = false;
                    break;
                }
                Ok(Word::Failed(error)) => {
                    self.update = Update::Failed(error);
                    keep = false;
                    break;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    keep = false;
                    break;
                }
            }
        }
        if keep {
            self.update_rx = Some(rx);
        }
        if !self.update.busy() {
            self.update_rx = None;
        }
    }
}

/// 测试用：`Update` 的说明文字要能说人话。
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_summary_says_what_is_going_on() {
        assert_eq!(Update::Idle.summary(), "未检查");
        assert!(Update::Latest("v1".into()).summary().contains("已是最新"));
        assert!(Update::Applying { done: 2, total: 5 }.summary().contains("2/5"));
        assert!(Update::Failed("连不上".into()).summary().contains("连不上"));
        assert!(Update::Checking.busy());
        assert!(!Update::Latest("v1".into()).busy());
    }
}
