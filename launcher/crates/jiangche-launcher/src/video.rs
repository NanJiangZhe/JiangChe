//! Frame-sequence video: plays JPEG sequences in `assets/*` as looping animations.
//!
//! Avoids bundling ffmpeg / Media Foundation DLLs or thousands of lines of unsafe COM in egui by
//! extracting frames at build time and decoding only the active frame at runtime:
//!
//! ```text
//! ffmpeg -i intro.mp4 -vf "fps=12,scale=880:-2:flags=lanczos" -q:v 5 assets/splash/%03d.jpg
//! ffmpeg -ss 3 -t 10 -i hero.mp4 -vf "fps=10,scale=1024:-2:flags=lanczos" -q:v 13 assets/hero/%03d.jpg
//! ```
//!
//! Decodes one JPEG every 1/fps seconds (~6-10 ms), reusing one GPU texture for single-frame VRAM cost.
//!
//! Two clips exist: startup splash (`splash_frames`, 12 fps) and home hero (`hero_frames`, 10-15 fps),
//! each with its own texture and frame sequence.

use eframe::egui::{self, Color32, Rect, Ui};

use crate::cover;

/// Startup splash playback FPS (matches frame extraction rate).
pub const SPLASH_FPS: f64 = 12.0;
/// Home hero playback FPS (matches frame extraction rate).
pub const HERO_FPS: f64 = 15.0;

/// Looping clip reusing a single GPU texture.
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

    /// Home hero clip (`assets/hero`).
    pub fn hero() -> Self {
        Self::new(&crate::hero_frames::FRAMES, HERO_FPS, "hero-video")
    }

    /// Full loop duration in seconds.
    pub fn duration(&self) -> f64 {
        self.frames.len() as f64 / self.fps.max(1.0)
    }

    /// Whether a decoded frame is ready (draw a fallback until frame 0 finishes).
    pub fn ready(&self) -> bool {
        self.texture.is_some()
    }

    /// Releases the GPU texture (reclaims VRAM while minimized; recreated on restore).
    pub fn release_texture(&mut self) {
        self.texture = None;
    }

    /// Fills `rect` with the current frame (aspect-preserving cover crop). `time` is in seconds.
    pub fn paint(&mut self, ui: &Ui, rect: Rect, time: f64) {
        let Some((id, size)) = self.frame(ui, time) else {
            return;
        };
        let uv = cover::cover_uv(size, rect.size(), 1.0, egui::Vec2::ZERO);
        ui.painter().image(id, rect, uv, Color32::WHITE);
    }

    /// Same as `paint`, clipped to rounded corners for the home hero card.
    pub fn paint_rounded(&mut self, ui: &Ui, rect: Rect, time: f64, radius: u8, tint: Color32) {
        self.paint_rounded_view(ui, rect, time, radius, tint, 1.0, egui::Vec2::ZERO);
    }

    /// Rounded clip with custom zoom and framing offset so subjects sit cleanly away from overlaid text.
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

    /// Advances texture to the frame matching `time`, returning its texture ID and size.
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

/// Decodes frame at `index`.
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
        assert!(frames.len() >= 30, "at least 1.5 s of intro animation");
        // Decode first, middle, and last frames to confirm the embedded JPEGs are valid.
        for index in [0, frames.len() / 2, frames.len() - 1] {
            let image = decode(frames, index).expect("frame should decode");
            assert!(image.size[0] > 100 && image.size[1] > 100);
            assert_eq!(image.pixels.len(), image.size[0] * image.size[1]);
        }
    }

    #[test]
    fn the_hero_has_frames_and_they_decode() {
        let frames = &crate::hero_frames::FRAMES;
        assert!(frames.len() >= 60, "hero clip should be at least 6 s");
        for index in [0, frames.len() / 2, frames.len() - 1] {
            let image = decode(frames, index).expect("frame should decode");
            assert!(image.size[0] >= 900, "hero frames should be wide enough to stay sharp in a 1600 pt card");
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
        assert!(hero.duration() > 5.0, "hero clip too short looks stuck");
    }
}
