//! Host-side panels blended over the completed back buffer, including frame
//! generation presents. While hidden, the present only reads one flag.
//! F9 and F10 share a drawing worker. The small notices fit around the
//! panels actually drawn on this frame.

pub mod advisor;
mod blend;
mod copy;
mod fit;
mod font;
pub(crate) mod jiangche_warmup;
pub mod painted;
pub mod panels;
pub mod perf;
mod places;
pub(crate) mod prewarm;
mod prewarm_canvas;
pub(crate) mod subtitle;

#[derive(Clone)]
pub(crate) struct Picture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<[u8; 3]>,
}

pub(crate) fn picture_painter(pic: Picture) -> Painter {
    let rgba: Vec<[u8; 4]> = pic.pixels.into_iter().map(|[r, g, b]| [r, g, b, 255]).collect();
    let w = pic.width;
    let h = pic.height;
    std::sync::Arc::new(move |_, _| Some((w, h, rgba.clone())))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Heading,
    Text,
    Dim,
    Value,
    Fixed,
    Now,
    Later,
    Rgb([u8; 3]),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Band {
    Plain,
    Title,
    Selected,
    Slider {
        selected: bool,
        start: u16,
        end: u16,
        mark: u16,
    },
    Rule,
    Bars(Vec<(u8, Tone)>),
    Head,
    Meter {
        parts: Vec<(u16, [u8; 3])>,
        mark: Option<u16>,
        thick: u8,
    },
}
#[derive(Debug, Clone, PartialEq)]
pub struct Span {
    pub column: u16,
    pub text: String,
    pub tone: Tone,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub band: Band,
    pub spans: Vec<Span>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Panel {
    pub columns: u16,
    pub rows: Vec<Row>,
}
pub type Painter =
    std::sync::Arc<dyn Fn(u32, u32) -> Option<(u32, u32, Vec<[u8; 4]>)> + Send + Sync>;
static STATS_PAINTER: OnceLock<fn(Panel) -> Painter> = OnceLock::new();
static SETTINGS_PAINTER: OnceLock<fn(larp_overlay::SettingsView) -> Painter> = OnceLock::new();
pub fn set_stats_painter(f: fn(Panel) -> Painter) {
    let _ = STATS_PAINTER.set(f);
}
pub fn set_settings_painter(f: fn(larp_overlay::SettingsView) -> Painter) {
    let _ = SETTINGS_PAINTER.set(f);
}
pub(crate) fn stats_painter(panel: Panel) -> Option<Painter> {
    STATS_PAINTER.get().map(|f| f(panel))
}
pub(crate) fn settings_painter(view: larp_overlay::SettingsView) -> Option<Painter> {
    SETTINGS_PAINTER.get().map(|f| f(view))
}
pub fn is_light_ui() -> bool {
    std::env::var("LARP_UI_THEME")
        .map(|v| v.eq_ignore_ascii_case("light"))
        .unwrap_or(false)
}
static CLEANUP_NOTICE_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn show_memory_cleanup_notice() {
    let seq = CLEANUP_NOTICE_GEN.fetch_add(1, std::sync::atomic::Ordering::AcqRel) + 1;
    places::show_notice(larp_overlay::Notice::Progress {
        headline: "VRAM cleanup triggered".to_owned(),
        detail: Some("Background maintenance will release idle resources at a safe frame boundary".to_owned()),
        done: None,
        warning: None,
    });
    let _ = std::thread::Builder::new()
        .name("jiangche-cleanup-notice-expire".into())
        .spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(2500));
            if CLEANUP_NOTICE_GEN.load(std::sync::atomic::Ordering::Acquire) == seq {
                places::hide_alert();
            }
        });
}
pub(crate) fn show_picture_bottom_left(pic: Picture) {
    places::show_painted_at(places::Place::BottomLeft, picture_painter(pic), false, PanelPosition::BottomLeft);
}
pub(crate) fn show_painted_bottom_left(painter: Painter) {
    places::show_painted_at(places::Place::BottomLeft, painter, false, PanelPosition::BottomLeft);
}
pub(crate) fn hide_bottom_left() {
    places::hide_place(places::Place::BottomLeft);
}
pub(crate) fn show_painted_fullscreen(painter: Painter) {
    places::show_painted_at(places::Place::FullScreen, painter, true, PanelPosition::TopLeft);
}
pub(crate) fn hide_fullscreen() {
    places::hide_place(places::Place::FullScreen);
}
pub(crate) fn show_picture_subtitle(pic: Picture, top: bool) {
    let pos = if top { PanelPosition::TopLeft } else { PanelPosition::BottomLeft };
    places::show_painted_at(places::Place::Subtitle, picture_painter(pic), false, pos);
}
pub(crate) fn hide_subtitle() {
    places::hide_place(places::Place::Subtitle);
}
pub fn start_subtitles() {
    subtitle::start();
}
pub fn show_warmup(made: u64, of: u64) {
    jiangche_warmup::show(made, of);
}
pub fn hide_warmup() {
    jiangche_warmup::hide();
}

pub(crate) use copy::record;
pub use perf::settings_stats;
pub use places::{
    SettingsTransform, hide, settings_point, settings_point_is_current, settings_transform,
    show_settings,
};
pub(crate) use places::{
    hide_alert, hide_corner, hide_top, menu_shown, show_notice, show_perf,
    shown, top_shown,
};

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

/// The version of the running `vodka.exe`, for the panels. Set once at start.
static VERSION: OnceLock<String> = OnceLock::new();

pub fn set_version(version: &str) {
    let _ = VERSION.set(version.to_owned());
}

pub fn version() -> &'static str {
    VERSION.get().map_or("", String::as_str)
}

static PANEL_PERCENT: AtomicU32 = AtomicU32::new(100);

/// Resize the F9 panel on its next drawing, within 75% to 200%.
pub fn ask_panel_scale(percent: u32) {
    PANEL_PERCENT.store(percent.clamp(75, 200), Ordering::Relaxed);
}

/// The requested F9 size before fitting the panel to the output.
pub fn panel_scale() -> u32 {
    PANEL_PERCENT.load(Ordering::Relaxed)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum PanelPosition {
    #[default]
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl PanelPosition {
    pub fn from_index(index: u32) -> Self {
        match index {
            1 => Self::TopRight,
            2 => Self::BottomLeft,
            3 => Self::BottomRight,
            _ => Self::TopLeft,
        }
    }
}

static POSITION: AtomicU32 = AtomicU32::new(0);
static MENU_PERCENT: AtomicU32 = AtomicU32::new(100);
static OPACITY: AtomicU32 = AtomicU32::new(80);

pub fn ask_panel_position(position: PanelPosition) {
    POSITION.store(position as u32, Ordering::Relaxed);
}

pub fn panel_position() -> PanelPosition {
    PanelPosition::from_index(POSITION.load(Ordering::Relaxed))
}

pub fn ask_menu_scale(percent: u32) {
    MENU_PERCENT.store(percent.clamp(75, 115), Ordering::Relaxed);
}

pub fn menu_scale() -> u32 {
    MENU_PERCENT.load(Ordering::Relaxed)
}

pub fn ask_overlay_opacity(percent: u32) {
    OPACITY.store(percent.clamp(40, 100), Ordering::Relaxed);
}

pub fn overlay_opacity() -> u32 {
    OPACITY.load(Ordering::Relaxed)
}
