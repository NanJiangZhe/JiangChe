//! 抽帧影片：把 `assets/*` 里的 JPEG 序列播成一段循环动画。
//!
//! 为什么不直接在程序里解 mp4：egui 没有视频解码，走 ffmpeg / Media Foundation 要么给用户
//! 装一堆 DLL，要么写几千行 unsafe COM。这里改成「构建期抽帧 + 运行时只解当前这一帧」：
//!
//! ```text
//! ffmpeg -i 启动动画.mp4 -vf "fps=12,scale=880:-2:flags=lanczos" -q:v 5 assets/splash/%03d.jpg
//! ffmpeg -ss 3 -t 10 -i 主视觉.mp4 -vf "fps=10,scale=1024:-2:flags=lanczos" -q:v 13 assets/hero/%03d.jpg
//! ```
//!
//! 运行时每 1/fps 秒解一张 JPEG（约 6–10 ms），复用同一张纹理上传，显存只占一帧。
//!
//! 现在有两段：启动画面（`splash_frames`，12 fps）和首页主视觉（`hero_frames`，10 fps）。
//! 两段各有自己的纹理与帧序，互不干扰——同屏画两份也不会来回重传。

use eframe::egui::{self, Color32, Rect, Ui};

use crate::cover;

/// 启动画面的播放帧率（与抽帧时的 fps 一致）。
pub const SPLASH_FPS: f64 = 12.0;
/// 首页主视觉的播放帧率（与抽帧时的 fps 一致）。
pub const HERO_FPS: f64 = 15.0;

/// 一段可循环播放的影片，复用一张纹理。
pub struct Clip {
    frames: &'static [&'static [u8]],
    fps: f64,
    name: &'static str,
    texture: Option<egui::TextureHandle>,
    index: usize,
}

impl Default for Clip {
    fn default() -> Self {
        Self::new(&crate::splash_frames::FRAMES, SPLASH_FPS, "splash-video")
    }
}

impl Clip {
    pub fn new(frames: &'static [&'static [u8]], fps: f64, name: &'static str) -> Self {
        Self {
            frames,
            fps,
            name,
            texture: None,
            index: 0,
        }
    }

    /// 首页主视觉那段（`assets/hero`）。
    pub fn hero() -> Self {
        Self::new(&crate::hero_frames::FRAMES, HERO_FPS, "hero-video")
    }

    /// 循环一遍要多少秒。
    pub fn duration(&self) -> f64 {
        self.frames.len() as f64 / self.fps.max(1.0)
    }

    /// 是否已经有画面（第一帧解出来之前先画别的东西）。
    pub fn ready(&self) -> bool {
        self.texture.is_some()
    }

    /// 释放当前 GPU 纹理（启动器最小化到后台时归还显存，恢复窗口后自动按需重建）。
    pub fn release_texture(&mut self) {
        self.texture = None;
    }

    /// 把当前帧铺满 `rect`（等比裁切，不留黑边）。`time` 是秒，用来算播到第几帧。
    pub fn paint(&mut self, ui: &Ui, rect: Rect, time: f64) {
        let Some((id, size)) = self.frame(ui, time) else {
            return;
        };
        let uv = cover::cover_uv(size, rect.size(), 1.0, egui::Vec2::ZERO);
        ui.painter().image(id, rect, uv, Color32::WHITE);
    }

    /// 同上，但按圆角裁剪——首页那块主视觉是圆角的卡片，不能让它方着角。
    pub fn paint_rounded(&mut self, ui: &Ui, rect: Rect, time: f64, radius: u8, tint: Color32) {
        self.paint_rounded_view(ui, rect, time, radius, tint, 1.0, egui::Vec2::ZERO);
    }

    /// 圆角裁剪并支持自定义缩放/构图偏移（用于让人物精准落在右侧可视区，不被左侧文字遮挡）。
    pub fn paint_rounded_view(
        &mut self,
        ui: &Ui,
        rect: Rect,
        time: f64,
        radius: u8,
        tint: Color32,
        zoom: f32,
        pan: egui::Vec2,
    ) {
        let Some((id, size)) = self.frame(ui, time) else {
            return;
        };
        let uv = cover::cover_uv(size, rect.size(), zoom, pan);
        ui.painter().add(
            egui::epaint::RectShape::filled(rect, egui::CornerRadius::same(radius), tint)
                .with_texture(id, uv),
        );
    }

    /// 让纹理走到 `time` 对应的那一帧，返回它的 id 与尺寸。
    fn frame(&mut self, ui: &Ui, time: f64) -> Option<(egui::TextureId, egui::Vec2)> {
        let count = self.frames.len();
        if count == 0 {
            return None;
        }
        let index = ((time.max(0.0) * self.fps) as usize) % count;
        if index != self.index || self.texture.is_none() {
            let image = decode(self.frames, index)?;
            match &mut self.texture {
                Some(handle) => handle.set(image, egui::TextureOptions::LINEAR),
                None => {
                    self.texture =
                        Some(ui.ctx().load_texture(self.name, image, egui::TextureOptions::LINEAR));
                }
            }
            self.index = index;
        }
        let handle = self.texture.as_ref()?;
        Some((handle.id(), handle.size_vec2()))
    }
}

/// 解第 `index` 帧。
fn decode(frames: &[&[u8]], index: usize) -> Option<egui::ColorImage> {
    let bytes = frames.get(index)?;
    let decoded = image::load_from_memory(bytes).ok()?.to_rgba8();
    let size = [decoded.width() as usize, decoded.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(
        size,
        &decoded.into_raw(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::splash_frames;

    #[test]
    fn the_intro_has_frames_and_they_decode() {
        let frames = &splash_frames::FRAMES;
        assert!(frames.len() >= 30, "至少一秒半的动画");
        // 头、中、尾各解一帧，确认这对 JPEG 真的能读（构建时抽帧的参数没变过）。
        for index in [0, frames.len() / 2, frames.len() - 1] {
            let image = decode(frames, index).expect("帧应当能解码");
            assert!(image.size[0] > 100 && image.size[1] > 100);
            assert_eq!(image.pixels.len(), image.size[0] * image.size[1]);
        }
    }

    #[test]
    fn the_hero_has_frames_and_they_decode() {
        let frames = &crate::hero_frames::FRAMES;
        assert!(frames.len() >= 60, "主视觉至少六秒");
        for index in [0, frames.len() / 2, frames.len() - 1] {
            let image = decode(frames, index).expect("帧应当能解码");
            assert!(image.size[0] >= 900, "主视觉要够宽，放进 1600 点的卡片里才不糊");
        }
    }

    #[test]
    fn asking_past_the_end_is_not_a_panic() {
        assert!(decode(&splash_frames::FRAMES, splash_frames::FRAMES.len()).is_none());
    }

    #[test]
    fn the_two_clips_have_their_own_length() {
        let intro = Clip::default();
        let hero = Clip::hero();
        assert!((intro.duration() - splash_frames::FRAMES.len() as f64 / SPLASH_FPS).abs() < 1e-6);
        assert!(hero.duration() > 5.0, "主视觉太短会显得像卡住");
    }
}
