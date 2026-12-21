//! Generates `assets/icon.ico` from `assets/icon.png` (10 sizes: BMP for small icons, PNG for large).
//!
//! This is an **offline** step: the generated `.ico` is committed to the repository and embedded
//! directly by `build.rs`, so normal builds do not need to run this program. Run it once after
//! replacing `icon.png`:
//!
//! ```text
//! cargo run --release --example make_icon -p anyxboxx-launcher
//! ```
//!
//! Uses the same pixel pipeline as the UI (`src/icon_image.rs`), so the executable icon and the
//! title bar icon always match.

#[path = "../src/icon_image.rs"]
mod icon_image;

fn main() {
    // Resolve relative to the crate root regardless of whether cwd is the workspace or crate root.
    let crate_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let source = image::open(crate_dir.join("assets/icon.png"))
        .expect("Failed to read assets/icon.png")
        .to_rgba8();
    // Explorer and taskbar request these sizes across 100%-250% DPI scaling; include all to avoid OS resampling.
    let sizes = [16u32, 20, 24, 32, 40, 48, 64, 96, 128, 256];
    let frames: Vec<icon_image::Frame> = sizes
        .iter()
        .map(|size| icon_image::Frame {
            size: *size,
            rgba: icon_image::portrait_rgba(&source, *size),
        })
        .collect();
    let bytes = icon_image::ico_file(&frames).expect("Failed to build ICO");
    std::fs::write(crate_dir.join("assets/icon.ico"), &bytes).expect("Failed to write assets/icon.ico");
    println!("assets/icon.ico: {} bytes, {} sizes", bytes.len(), sizes.len());
}
