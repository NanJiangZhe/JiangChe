//! 从 `assets/icon.png` 生成 `assets/icon.ico`（10 个尺寸，小图 BMP、大图 PNG）。
//!
//! 这是**离线**步骤：生成的 `.ico` 会进仓库，`build.rs` 直接拿它做资源，所以正常编译
//! 不需要跑这个程序。换了 `icon.png` 之后跑一次即可：
//!
//! ```text
//! cargo run --release --example make_icon -p anyxboxx-launcher
//! ```
//!
//! 像素算法和界面里画的是同一份（`src/icon_image.rs`），不会出现「exe 图标和标题栏
//! 图标不是一张图」的情况。

#[path = "../src/icon_image.rs"]
mod icon_image;

fn main() {
    // 工作目录是 workspace 根还是 crate 根取决于怎么调，一律按源码位置定位。
    let crate_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let source = image::open(crate_dir.join("assets/icon.png"))
        .expect("读不到 assets/icon.png")
        .to_rgba8();
    // 资源管理器/任务栏在 100%~250% 缩放下会挨个要这些尺寸，全给上，免得它自己缩。
    let sizes = [16u32, 20, 24, 32, 40, 48, 64, 96, 128, 256];
    let frames: Vec<icon_image::Frame> = sizes
        .iter()
        .map(|size| icon_image::Frame {
            size: *size,
            rgba: icon_image::portrait_rgba(&source, *size),
        })
        .collect();
    let bytes = icon_image::ico_file(&frames).expect("拼 ico 失败");
    std::fs::write(crate_dir.join("assets/icon.ico"), &bytes).expect("写不进 assets/icon.ico");
    println!("assets/icon.ico: {} 字节，{} 个尺寸", bytes.len(), sizes.len());
}
