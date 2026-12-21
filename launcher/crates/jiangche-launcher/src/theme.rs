//! The launcher's look: monochrome liquid glass.
//!
//! Only two layers form the base: a near-black vertical gradient plus two or three faint radial glows
//! (cool gray and warm gray), topped by a vignette. All panels use "glass": 4%-8% white fill, 1 px
//! white hairline border, a subtle top inner highlight, and a soft dark shadow. No colored accents:
//! emphasis comes from luminance (near-white pill buttons with near-black text); status colors are
//! kept desaturated for GOOD / WARN / BAD only.
//!
//! Color math here is pure and tested; drawing functions simply call it.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

use eframe::egui::{
    self, Color32, CornerRadius, Pos2, Rect, Shadow, Stroke, StrokeKind, Ui, epaint::Mesh, pos2,
    vec2,
};

use crate::tokens;

/// LiuLi iOS 26 liquid glass: 8 theme palettes (single accent + diffuse ambient glow + subtle glass tint).
#[derive(Debug, Clone, Copy)]
pub struct GlassPalette {
    pub name: &'static str,
    pub brand: Color32,
    pub brand_light: Color32,
}

pub const PALETTES: [GlassPalette; 8] = [
    GlassPalette {
        name: "Sky Blue",
        brand: Color32::from_rgb(0x4d, 0x6b, 0xfe),
        brand_light: Color32::from_rgb(0x7d, 0xb4, 0xff),
    },
    GlassPalette {
        name: "Indigo Violet",
        brand: Color32::from_rgb(0x6e, 0x5a, 0xe6),
        brand_light: Color32::from_rgb(0x98, 0x8b, 0xfa),
    },
    GlassPalette {
        name: "Bamboo Jade",
        brand: Color32::from_rgb(0x0e, 0xa3, 0x77),
        brand_light: Color32::from_rgb(0x35, 0xcb, 0xb0),
    },
    GlassPalette {
        name: "Sunset Coral",
        brand: Color32::from_rgb(0xf9, 0x6b, 0x4a),
        brand_light: Color32::from_rgb(0xff, 0xa6, 0x6b),
    },
    GlassPalette {
        name: "Sakura Pink",
        brand: Color32::from_rgb(0xe7, 0x5b, 0x92),
        brand_light: Color32::from_rgb(0xff, 0x9e, 0xbb),
    },
    GlassPalette {
        name: "Amber Gold",
        brand: Color32::from_rgb(0xd8, 0x98, 0x2d),
        brand_light: Color32::from_rgb(0xf9, 0xcf, 0x85),
    },
    GlassPalette {
        name: "Deep Teal",
        brand: Color32::from_rgb(0x00, 0x79, 0x9d),
        brand_light: Color32::from_rgb(0x38, 0xb5, 0xde),
    },
    GlassPalette {
        name: "Quiet Slate",
        brand: Color32::from_rgb(0x6c, 0x74, 0x84),
        brand_light: Color32::from_rgb(0xa2, 0xaa, 0xb8),
    },
];

static PALETTE_INDEX: AtomicUsize = AtomicUsize::new(0);

pub fn set_palette_index(idx: usize) {
    PALETTE_INDEX.store(idx % PALETTES.len(), Ordering::Relaxed);
}

pub fn palette_index() -> usize {
    PALETTE_INDEX.load(Ordering::Relaxed) % PALETTES.len()
}

pub fn palette() -> GlassPalette {
    PALETTES[palette_index()]
}

pub fn brand() -> Color32 {
    palette().brand
}

pub fn brand_light() -> Color32 {
    palette().brand_light
}

/// Light / dark liquid glass mode (default `true` = Apple light frosted liquid glass, `false` = dark liquid glass).
static LIGHT_MODE: AtomicBool = AtomicBool::new(true);

pub fn is_light() -> bool {
    LIGHT_MODE.load(Ordering::Relaxed)
}

pub fn set_light_mode(light: bool) {
    LIGHT_MODE.store(light, Ordering::Relaxed);
}

/// Dynamic semantic text color (soft titanium white light / midnight titanium dark for comfort and contrast).
pub fn text() -> Color32 {
    if is_light() {
        Color32::from_rgb(0x18, 0x1b, 0x22)
    } else {
        Color32::from_rgb(0xf2, 0xf4, 0xf8)
    }
}

pub fn text_muted() -> Color32 {
    if is_light() {
        Color32::from_rgb(0x52, 0x58, 0x66)
    } else {
        Color32::from_rgb(0x98, 0xa0, 0xb3)
    }
}

pub fn text_faint() -> Color32 {
    if is_light() {
        Color32::from_rgb(0x78, 0x80, 0x90)
    } else {
        Color32::from_rgb(0x68, 0x70, 0x84)
    }
}

pub fn ink() -> Color32 {
    if is_light() {
        Color32::from_rgb(0xe3, 0xe6, 0xee)
    } else {
        Color32::from_rgb(0x09, 0x0b, 0x10)
    }
}

pub fn ink_2() -> Color32 {
    if is_light() {
        Color32::from_rgb(0xf4, 0xf5, 0xf8)
    } else {
        Color32::from_rgb(0x15, 0x18, 0x22)
    }
}

pub fn good() -> Color32 {
    if is_light() {
        Color32::from_rgb(0x28, 0xcd, 0x41)
    } else {
        GOOD
    }
}

pub fn warn() -> Color32 {
    if is_light() {
        Color32::from_rgb(0xb4, 0x6b, 0x09)
    } else {
        WARN
    }
}

pub fn bad() -> Color32 {
    if is_light() {
        Color32::from_rgb(0xc8, 0x32, 0x3b)
    } else {
        BAD
    }
}

pub fn divider() -> Color32 {
    if is_light() {
        Color32::from_rgba_unmultiplied(0x18, 0x20, 0x34, 24)
    } else {
        Color32::from_white_alpha(20)
    }
}

/// Dynamic accent color (Apple Pro Blue: light #0071E3 / dark #0A84FF).
pub fn accent() -> Color32 {
    if is_light() {
        Color32::from_rgb(0x00, 0x71, 0xe3)
    } else {
        Color32::from_rgb(0x0a, 0x84, 0xff)
    }
}

/// Shared progress-bar/chart track fill (adapts to light/dark mode).
pub fn track_bg() -> Color32 {
    if is_light() {
        Color32::from_rgba_unmultiplied(0x18, 0x22, 0x38, 28)
    } else {
        Color32::from_white_alpha(22)
    }
}

/// Subtle hover / icon circle fill (adapts to light/dark mode).
pub fn subtle_fill() -> Color32 {
    if is_light() {
        Color32::from_rgba_unmultiplied(0x18, 0x22, 0x38, 20)
    } else {
        Color32::from_white_alpha(20)
    }
}

/// Bento lightly tinted glass sub-card palettes (lavender / ice blue / mint / peach / neutral frost).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BentoTint {
    Neutral,
    Lavender,
    Sky,
    Mint,
    Peach,
}

impl BentoTint {
    pub fn fill(self) -> Color32 {
        if is_light() {
            match self {
                Self::Neutral => Color32::from_rgba_unmultiplied(255, 255, 255, 206),
                Self::Lavender => Color32::from_rgba_unmultiplied(220, 217, 255, 194),
                Self::Sky => Color32::from_rgba_unmultiplied(208, 236, 255, 194),
                Self::Mint => Color32::from_rgba_unmultiplied(212, 246, 222, 194),
                Self::Peach => Color32::from_rgba_unmultiplied(255, 228, 212, 194),
            }
        } else {
            match self {
                Self::Neutral => Color32::from_rgba_unmultiplied(22, 27, 40, 168),
                Self::Lavender => Color32::from_rgba_unmultiplied(64, 58, 128, 108),
                Self::Sky => Color32::from_rgba_unmultiplied(32, 82, 126, 108),
                Self::Mint => Color32::from_rgba_unmultiplied(28, 96, 72, 108),
                Self::Peach => Color32::from_rgba_unmultiplied(120, 66, 46, 108),
            }
        }
    }

    pub fn accent(self) -> Color32 {
        match self {
            Self::Neutral => brand(),
            Self::Lavender => Color32::from_rgb(0x6c, 0x5c, 0xe7),
            Self::Sky => Color32::from_rgb(0x28, 0x92, 0xe8),
            Self::Mint => Color32::from_rgb(0x16, 0xa3, 0x6a),
            Self::Peach => Color32::from_rgb(0xeb, 0x6e, 0x44),
        }
    }
}

/// Opacity of the liquid glass control layer (0.45-0.95, default 0.78), adjustable live in Settings.
static GLASS_OPACITY_BITS: AtomicU32 = AtomicU32::new(0.78_f32.to_bits());

pub fn set_glass_opacity(opacity: f32) {
    GLASS_OPACITY_BITS.store(opacity.clamp(0.45, 0.95).to_bits(), Ordering::Relaxed);
}

pub fn glass_opacity() -> f32 {
    f32::from_bits(GLASS_OPACITY_BITS.load(Ordering::Relaxed)).clamp(0.45, 0.95)
}

// ---------------------------- Palette ----------------------------

/// Deepest window background (near-black, slightly cool).
pub const INK: Color32 = Color32::from_rgb(0x08, 0x08, 0x0a);
/// One step lighter than base, for recessed panels.
pub const INK_2: Color32 = Color32::from_rgb(0x11, 0x11, 0x14);
/// Primary text: avoids pure white, which looks harsh on dark surfaces.
pub const TEXT: Color32 = Color32::from_rgb(0xf3, 0xf4, 0xf6);
/// Secondary text.
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x98, 0x9b, 0xa2);
/// Fainter tier: captions, dividers, version numbers.
pub const TEXT_FAINT: Color32 = Color32::from_rgb(0x6c, 0x6f, 0x76);

/// Accent color: brightest white in this monochrome system (primary buttons, active states).
pub const ACCENT: Color32 = Color32::from_rgb(0xf5, 0xf6, 0xf8);

/// Glass fills (~5% white), hover (8%), active (10%). egui uses premultiplied alpha, so white
/// premultiplies to (a, a, a); written directly because `from_white_alpha` is not const.
pub const GLASS: Color32 = Color32::from_rgba_premultiplied(13, 13, 13, 13);
pub const GLASS_HI: Color32 = Color32::from_rgba_premultiplied(21, 21, 21, 21);
pub const GLASS_ACTIVE: Color32 = Color32::from_rgba_premultiplied(27, 27, 27, 27);

/// Status colors: desaturated yet still AA-compliant, reserved for good/warn/bad signals.
pub const GOOD: Color32 = Color32::from_rgb(0x9d, 0xd8, 0xb2);
pub const WARN: Color32 = Color32::from_rgb(0xe3, 0xc4, 0x8e);
pub const BAD: Color32 = Color32::from_rgb(0xee, 0x9a, 0x9a);
/// Keyboard focus ring: crisp white so it stays visible on any surface.
pub const FOCUS: Color32 = Color32::from_rgb(0xff, 0xff, 0xff);

/// Primary button (near-white pill with near-black label).
pub const BUTTON: Color32 = Color32::from_rgb(0xe9, 0xea, 0xed);
pub const BUTTON_HOVER: Color32 = Color32::from_rgb(0xff, 0xff, 0xff);
/// Primary button label color.
pub const ON_ACCENT: Color32 = Color32::from_rgb(0x0a, 0x0a, 0x0c);
/// Disabled button fill.
pub const BUTTON_OFF: Color32 = Color32::from_rgba_premultiplied(15, 15, 15, 15);

/// Status chip fill.
pub const CHIP_FILL: Color32 = Color32::from_rgba_premultiplied(16, 16, 16, 16);

/// Error / success banner fills (subtle tint over dark glass).
pub const ERROR_FILL: Color32 = Color32::from_rgb(0x1b, 0x11, 0x12);
pub const SUCCESS_FILL: Color32 = Color32::from_rgb(0x0f, 0x16, 0x12);

/// Legacy aliases mapped onto the monochrome palette so page code needs no renames.
pub const NIGHT: Color32 = INK;
pub const VIOLET: Color32 = INK_2;
pub const MAGENTA: Color32 = TEXT_MUTED;
pub const GLOW: Color32 = ACCENT;
pub const HOT_PINK: Color32 = Color32::from_rgb(0xc8, 0xcb, 0xd1);
pub const SURFACE: Color32 = GLASS;
pub const SURFACE_HOVER: Color32 = GLASS_HI;
pub const BUTTON_PINK: Color32 = BUTTON;
pub const BUTTON_PINK_HOVER: Color32 = BUTTON_HOVER;

/// Scrim over imagery (hero, splash): dark enough that white text stays AA over any frame.
pub const OVERLAY_RGB: [u8; 3] = [0x06, 0x06, 0x07];
pub const OVERLAY_ALPHA: u8 = 250;

/// Content-layer card fill (clean matte dark surface following the two-layer liquid glass spec).
pub const CARD_RGB: [u8; 3] = [0x14, 0x15, 0x19];
pub const CARD_ALPHA: u8 = 248;

/// Vertical gradient stops: slightly lighter top, darkest middle, deeper bottom.
const STOPS: [(f32, Color32); 3] = [
    (0.0, Color32::from_rgb(0x10, 0x10, 0x12)),
    (0.55, Color32::from_rgb(0x09, 0x09, 0x0b)),
    (1.0, Color32::from_rgb(0x05, 0x05, 0x06)),
];

#[cfg(test)]
fn lerp_channel(a: u8, b: u8, t: f32) -> u8 {
    (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8
}

/// The gradient colour at `t` (0 = top, 1 = bottom); `t` is clamped.
#[cfg(test)]
pub fn gradient_at(t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    for pair in STOPS.windows(2) {
        let (t0, c0) = pair[0];
        let (t1, c1) = pair[1];
        if t <= t1 {
            let local = (t - t0) / (t1 - t0);
            return Color32::from_rgb(
                lerp_channel(c0.r(), c1.r(), local),
                lerp_channel(c0.g(), c1.g(), local),
                lerp_channel(c0.b(), c1.b(), local),
            );
        }
    }
    STOPS[STOPS.len() - 1].1
}

#[cfg(test)]
fn linear(channel: u8) -> f64 {
    let c = f64::from(channel) / 255.0;
    if c <= 0.039_28 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

#[cfg(test)]
fn luminance(color: Color32) -> f64 {
    0.2126 * linear(color.r()) + 0.7152 * linear(color.g()) + 0.0722 * linear(color.b())
}

/// WCAG contrast ratio between two opaque colours.
#[cfg(test)]
pub fn contrast_ratio(a: Color32, b: Color32) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// What a card looks like when it sits over `behind`.
#[cfg(test)]
pub fn card_over(behind: Color32) -> Color32 {
    let a = f32::from(CARD_ALPHA) / 255.0;
    Color32::from_rgb(
        lerp_channel(behind.r(), CARD_RGB[0], a),
        lerp_channel(behind.g(), CARD_RGB[1], a),
        lerp_channel(behind.b(), CARD_RGB[2], a),
    )
}

fn card_fill() -> Color32 {
    Color32::from_rgba_unmultiplied(CARD_RGB[0], CARD_RGB[1], CARD_RGB[2], CARD_ALPHA)
}

/// Hairline content-card border (adapts to light / dark mode).
pub fn stroke_soft() -> Stroke {
    if is_light() {
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(17, 17, 20, 18))
    } else {
        Stroke::new(1.0_f32, Color32::from_white_alpha(22))
    }
}

/// Dynamic recessed surface fill (adapts to Apple Studio light frost / dark graphite).
pub fn surface_inset() -> Color32 {
    if is_light() {
        Color32::from_rgba_unmultiplied(17, 17, 20, 10)
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, 10)
    }
}

/// Dynamic soft semantic tint (for borderless Apple-style tags and notices).
pub fn semantic_tint(color: Color32) -> Color32 {
    let a = if is_light() { 26 } else { 36 };
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), a)
}

/// Generates rounded-rect outer ring samples `(pos, outward_normal)` (64 points, 16 per corner) for seamless Fresnel liquid glass meshes.
fn rounded_rect_ring(rect: Rect, radius: f32) -> Vec<(Pos2, egui::Vec2)> {
    const PER_CORNER: usize = 16;
    let r = radius.clamp(1.0, (rect.width().min(rect.height()) * 0.5).max(1.0));
    let cx_l = rect.left() + r;
    let cx_r = rect.right() - r;
    let cy_t = rect.top() + r;
    let cy_b = rect.bottom() - r;
    // Four corners clockwise: top-right, bottom-right, bottom-left, top-left
    let corners = [
        (pos2(cx_r, cy_t), -std::f32::consts::FRAC_PI_2, 0.0_f32),
        (pos2(cx_r, cy_b), 0.0_f32, std::f32::consts::FRAC_PI_2),
        (pos2(cx_l, cy_b), std::f32::consts::FRAC_PI_2, std::f32::consts::PI),
        (pos2(cx_l, cy_t), std::f32::consts::PI, std::f32::consts::PI * 1.5),
    ];
    let mut pts = Vec::with_capacity(PER_CORNER * 4);
    for (center, a0, a1) in corners {
        for i in 0..PER_CORNER {
            let t = i as f32 / (PER_CORNER - 1) as f32;
            let a = a0 + (a1 - a0) * t;
            let nx = a.cos();
            let ny = a.sin();
            pts.push((pos2(center.x + r * nx, center.y + r * ny), vec2(nx, ny)));
        }
    }
    pts
}

/// Apple Tahoe functional liquid glass (soft mist titanium light / midnight titanium dark).
pub fn liquid_glass_shapes(
    rect: Rect,
    radius: f32,
    _bevel: f32,
    intensity: f32,
    tinted: bool,
) -> Vec<egui::Shape> {
    let op = glass_opacity();
    let boost = intensity.clamp(0.5, 1.4);
    let light = is_light();
    let r_u8 = radius.clamp(2.0, 255.0) as u8;
    let cr = CornerRadius::same(r_u8);
    let mut shapes = Vec::with_capacity(5);

    if light {
        shapes.push(egui::Shape::rect_filled(
            rect.translate(vec2(0.0, 3.0)).expand(1.0),
            CornerRadius::same(r_u8.saturating_add(1)),
            Color32::from_rgba_unmultiplied(20, 24, 34, (18.0 * boost).min(28.0) as u8),
        ));
        if tinted {
            shapes.push(egui::Shape::rect_filled(
                rect,
                cr,
                Color32::from_rgb(0x18, 0x1b, 0x22),
            ));
        } else {
            let core_alpha = (212.0 + op * 34.0).clamp(205.0, 244.0) as u8;
            shapes.push(egui::Shape::rect_filled(
                rect,
                cr,
                Color32::from_rgba_unmultiplied(0xf4, 0xf5, 0xf8, core_alpha),
            ));
            shapes.push(egui::Shape::rect_stroke(
                rect,
                cr,
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(20, 24, 34, 22)),
                StrokeKind::Inside,
            ));
        }
    } else {
        shapes.push(egui::Shape::rect_filled(
            rect.translate(vec2(0.0, 4.0)).expand(1.0),
            CornerRadius::same(r_u8.saturating_add(1)),
            Color32::from_black_alpha((54.0 * boost).min(86.0) as u8),
        ));
        if tinted {
            // Apple Pro midnight-blue highlighted primary button
            shapes.push(egui::Shape::rect_filled(
                rect,
                cr,
                Color32::from_rgb(0x0a, 0x84, 0xff),
            ));
            shapes.push(egui::Shape::rect_stroke(
                rect,
                cr,
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(120, 196, 255, 110)),
                StrokeKind::Inside,
            ));
        } else {
            let core_alpha = (206.0 + op * 36.0).clamp(198.0, 242.0) as u8;
            shapes.push(egui::Shape::rect_filled(
                rect,
                cr,
                Color32::from_rgba_unmultiplied(0x18, 0x1c, 0x28, core_alpha),
            ));
            shapes.push(egui::Shape::rect_stroke(
                rect,
                cr,
                Stroke::new(1.0_f32, Color32::from_white_alpha(28)),
                StrokeKind::Inside,
            ));
        }
    }

    shapes
}

/// Soft cursor-following liquid glass optical caustic highlight:
/// uses `rounded_rect_ring(rect, radius)` (64 vertices) so triangles strictly fit rounded corners with no square overhang.
pub fn paint_cursor_caustic(
    painter: &egui::Painter,
    rect: Rect,
    radius: f32,
    pointer: Option<Pos2>,
    strength: f32,
) {
    let Some(pos) = pointer else {
        return;
    };
    if strength <= 0.01 || !rect.expand(24.0).contains(pos) || rect.width() < 4.0 || rect.height() < 4.0 {
        return;
    }
    let pal = palette();
    let glow_r = rect.width().max(rect.height()).clamp(100.0, 320.0) * 0.52;
    let max_alpha = if is_light() {
        (54.0 * strength).clamp(6.0, 68.0)
    } else {
        (40.0 * strength).clamp(6.0, 54.0)
    };
    let (cr, cg, cb) = if is_light() {
        (255_u8, 255_u8, 255_u8)
    } else {
        (
            ((220.0 + f32::from(pal.brand_light.r()) * 0.14).min(255.0)) as u8,
            ((230.0 + f32::from(pal.brand_light.g()) * 0.14).min(255.0)) as u8,
            255_u8,
        )
    };
    let color_at = |p: Pos2| -> Color32 {
        let d = (p - pos).length();
        let falloff = (1.0 - d / glow_r).clamp(0.0, 1.0);
        let a = (max_alpha * falloff * falloff).round() as u8;
        Color32::from_rgba_unmultiplied(cr, cg, cb, a)
    };

    // Clamp fan center to the safe convex core inside the rounded rect so every triangle stays inside the corners.
    let safe_r = radius.min(rect.width() * 0.45).min(rect.height() * 0.45);
    let hub = pos2(
        pos.x.clamp(rect.left() + safe_r, rect.right() - safe_r),
        pos.y.clamp(rect.top() + safe_r, rect.bottom() - safe_r),
    );

    let ring = rounded_rect_ring(rect, radius);
    let n = ring.len();
    let mut mesh = Mesh::default();
    mesh.vertices.reserve(1 + n * 2);
    mesh.indices.reserve(n * 9);

    mesh.colored_vertex(hub, color_at(hub));
    for &(p, _) in &ring {
        let mid = pos2(hub.x + (p.x - hub.x) * 0.5, hub.y + (p.y - hub.y) * 0.5);
        mesh.colored_vertex(mid, color_at(mid));
        mesh.colored_vertex(p, color_at(p));
    }
    for i in 0..n {
        let j = (i + 1) % n;
        let mi = (1 + i * 2) as u32;
        let oi = mi + 1;
        let mj = (1 + j * 2) as u32;
        let oj = mj + 1;
        // center -> mid ring
        mesh.add_triangle(0, mi, mj);
        // mid ring -> rounded outer contour
        mesh.add_triangle(mi, oi, mj);
        mesh.add_triangle(oi, oj, mj);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// Unified borderless liquid glass modal container (replaces default gray-titlebar egui::Window):
/// centered 3D Fresnel liquid glass frame with clean centered title.
pub fn glass_modal(
    ctx: &egui::Context,
    id: &'static str,
    title: &str,
    width: f32,
    max_height: f32,
    add: impl FnOnce(&mut Ui),
) {
    egui::Window::new("")
        .id(egui::Id::new(id))
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .order(egui::Order::Foreground)
        .frame(egui::Frame::NONE)
        .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .fixed_size(vec2(width, 0.0))
        .max_height(max_height)
        .show(ctx, |ui| {
            let bg_slot = ui.painter().add(egui::Shape::Noop);
            let inner = egui::Frame::new()
                .fill(Color32::TRANSPARENT)
                .stroke(Stroke::NONE)
                .inner_margin(egui::Margin::symmetric(24, 20))
                .show(ui, |ui| {
                    ui.set_min_width((width - 48.0).max(200.0));
                    ui.set_max_width((width - 48.0).max(200.0));
                    if !title.is_empty() {
                        ui.vertical_centered(|ui| {
                            ui.label(
                                egui::RichText::new(title)
                                    .size(tokens::TITLE - 2.0)
                                    .strong()
                                    .color(text()),
                            );
                        });
                        ui.add_space(tokens::S);
                        let line_w = ui.available_width();
                        let (lrect, _) =
                            ui.allocate_exact_size(vec2(line_w, 1.0), egui::Sense::hover());
                        ui.painter().rect_filled(
                            lrect,
                            CornerRadius::same(1),
                            divider(),
                        );
                        ui.add_space(tokens::M);
                    }
                    add(ui);
                });
            let rect = inner.response.rect;
            let r = 20.0_f32;
            let mut shapes = Vec::with_capacity(4);
            let cr = CornerRadius::same(r as u8);
            shapes.push(egui::Shape::rect_filled(
                rect.translate(vec2(0.0, 12.0)).expand(4.0),
                CornerRadius::same(24),
                Color32::from_black_alpha(if is_light() { 38 } else { 110 }),
            ));
            let modal_bg = if is_light() {
                Color32::from_rgba_unmultiplied(255, 255, 255, 248)
            } else {
                Color32::from_rgb(0x18, 0x1a, 0x22)
            };
            shapes.push(egui::Shape::rect_filled(rect, cr, modal_bg));
            shapes.push(egui::Shape::rect_stroke(
                rect,
                cr,
                stroke_soft(),
                StrokeKind::Inside,
            ));
            ui.painter().set(bg_slot, egui::Shape::Vec(shapes));
        });
}

/// Convenience helper: paints a curvature Fresnel liquid glass capsule/panel directly on a painter.
pub fn paint_liquid_glass_capsule(
    painter: &egui::Painter,
    rect: Rect,
    radius: CornerRadius,
    intensity: f32,
) {
    let shapes = liquid_glass_shapes(rect, f32::from(radius.nw), 9.0, intensity, false);
    painter.extend(shapes);
}

/// Two-stop vertical gradient quad used by four-layer liquid glass refraction.
pub(crate) fn vertical_mesh(rect: Rect, top: Color32, bottom: Color32) -> Mesh {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    mesh
}

/// Brighter hairline border for hovered / selected states.
pub fn stroke_bright() -> Stroke {
    Stroke::new(1.0_f32, Color32::from_white_alpha(52))
}

/// Soft dark shadow lifting glass surfaces off the backdrop.
pub fn lift() -> Shadow {
    Shadow {
        offset: [0, 12],
        blur: 32,
        spread: 0,
        color: Color32::from_black_alpha(110),
    }
}

/// Adds the embedded Simplified Chinese font as a fallback for labels and paths.
pub fn install_fonts(ctx: &egui::Context) {
    const NAME: &str = "Noto Sans SC";
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        NAME.to_owned(),
        egui::FontData::from_static(include_bytes!("../assets/NotoSansSC-Regular.otf")).into(),
    );
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        fonts
            .families
            .entry(family)
            .or_default()
            .push(NAME.to_owned());
    }
    ctx.set_fonts(fonts);
}

#[cfg(test)]
#[test]
fn renders_chinese_in_both_interface_font_families() {
    let ctx = egui::Context::default();
    install_fonts(&ctx);
    let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
        ui.ctx().fonts_mut(|fonts| {
            for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                let font = egui::FontId::new(16.0, family);
                assert!(fonts.has_glyphs(&font, "Launch game, check game folder."));
            }
        });
    });
}

/// Installs the Light or Dark Bento Liquid Glass visuals and spacing.
pub fn apply(ctx: &egui::Context) {
    let light = is_light();
    ctx.set_theme(if light {
        egui::Theme::Light
    } else {
        egui::Theme::Dark
    });
    let mut visuals = if light {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    };
    visuals.override_text_color = Some(text());
    visuals.panel_fill = Color32::TRANSPARENT;
    visuals.window_fill = ink_2();
    visuals.window_stroke = stroke_soft();
    visuals.window_corner_radius = CornerRadius::same(tokens::R_CARD);
    visuals.extreme_bg_color = if light {
        Color32::from_rgb(0xed, 0xf0, 0xf7)
    } else {
        Color32::from_rgb(0x0c, 0x0e, 0x16)
    };
    visuals.hyperlink_color = brand();
    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(
        brand().r(),
        brand().g(),
        brand().b(),
        if light { 56 } else { 78 },
    );
    visuals.selection.stroke = Stroke::new(2.0_f32, brand());
    let widgets = &mut visuals.widgets;
    widgets.noninteractive.bg_fill = Color32::TRANSPARENT;
    widgets.noninteractive.weak_bg_fill = Color32::TRANSPARENT;
    widgets.noninteractive.bg_stroke = stroke_soft();
    if light {
        widgets.inactive.bg_fill = Color32::from_rgba_unmultiplied(255, 255, 255, 196);
        widgets.inactive.weak_bg_fill = Color32::from_rgba_unmultiplied(245, 247, 252, 190);
        widgets.inactive.bg_stroke = stroke_soft();
        widgets.hovered.bg_fill = Color32::from_rgba_unmultiplied(255, 255, 255, 236);
        widgets.hovered.weak_bg_fill = Color32::from_rgba_unmultiplied(255, 255, 255, 236);
        widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0x18, 0x20, 0x38, 48));
        widgets.active.bg_fill = Color32::from_rgba_unmultiplied(235, 240, 252, 245);
        widgets.active.weak_bg_fill = Color32::from_rgba_unmultiplied(235, 240, 252, 245);
    } else {
        widgets.inactive.bg_fill = Color32::from_white_alpha(18);
        widgets.inactive.weak_bg_fill = Color32::from_white_alpha(18);
        widgets.inactive.bg_stroke = stroke_soft();
        widgets.hovered.bg_fill = Color32::from_white_alpha(30);
        widgets.hovered.weak_bg_fill = Color32::from_white_alpha(30);
        widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::from_white_alpha(72));
        widgets.active.bg_fill = Color32::from_white_alpha(42);
        widgets.active.weak_bg_fill = Color32::from_white_alpha(42);
    }
    widgets.inactive.corner_radius = CornerRadius::same(tokens::R_CONTROL);
    widgets.hovered.corner_radius = CornerRadius::same(tokens::R_CONTROL);
    widgets.active.corner_radius = CornerRadius::same(tokens::R_CONTROL);
    widgets.open.corner_radius = CornerRadius::same(tokens::R_CONTROL);
    ctx.set_visuals(visuals);
    ctx.global_style_mut(|style| {
        style.spacing.item_spacing = vec2(tokens::S, tokens::S);
        style.spacing.button_padding = vec2(tokens::M, tokens::S);
        style.spacing.interact_size.y = 32.0;
        style.animation_time = tokens::HOVER_TIME;
        for (text_style, size) in [
            (egui::TextStyle::Heading, tokens::TITLE),
            (egui::TextStyle::Body, tokens::BODY),
            (egui::TextStyle::Button, tokens::BODY),
            (egui::TextStyle::Small, tokens::CAPTION),
            (egui::TextStyle::Monospace, tokens::CAPTION),
        ] {
            if let Some(font) = style.text_styles.get_mut(&text_style) {
                font.size = size;
            }
        }
    });
}

/// The vertical gradient as one mesh with a pair of vertices per stop.
pub fn gradient_mesh(rect: Rect) -> Mesh {
    let mut mesh = Mesh::default();
    let mut previous = None;
    for (t, color) in STOPS {
        let y = rect.top() + rect.height() * t;
        let left = mesh.vertices.len() as u32;
        mesh.colored_vertex(pos2(rect.left(), y), color);
        mesh.colored_vertex(pos2(rect.right(), y), color);
        if let Some(prev) = previous {
            mesh.add_triangle(prev, prev + 1, left);
            mesh.add_triangle(prev + 1, left + 1, left);
        }
        previous = Some(left);
    }
    mesh
}

/// A radial glow fan: center vertex + outer ring fading linearly from `inner` to `outer`.
///
/// Gives the window its liquid feel without real backdrop blur: faint broad glows plus crisp borders and soft shadows.
pub fn radial_mesh(center: Pos2, radius: f32, inner: Color32, outer: Color32) -> Mesh {
    const SEGMENTS: usize = 96;
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, inner);
    for i in 0..=SEGMENTS {
        let angle = std::f32::consts::TAU * i as f32 / SEGMENTS as f32;
        let point = pos2(
            center.x + radius * angle.cos(),
            center.y + radius * angle.sin(),
        );
        mesh.colored_vertex(point, outer);
    }
    for i in 0..SEGMENTS {
        let a = 1 + i as u32;
        mesh.add_triangle(0, a, a + 1);
    }
    mesh
}

/// Paints the whole backdrop: the gradient, two drifting blooms and a vignette.
///
/// Two glows slowly drift and breathe behind the glass panels.
/// Rebuilds three meshes per frame (~300 triangles total), negligible cost.
pub fn paint_background(ctx: &egui::Context) {
    let rect = ctx.content_rect();
    let time = ctx.input(|i| i.time) as f32;
    let interval = if ctx.input(|i| i.focused) { 16 } else { 50 };
    ctx.request_repaint_after(std::time::Duration::from_millis(interval));
    let painter = ctx.layer_painter(egui::LayerId::background());
    let span = rect.width().max(rect.height());
    let pal = palette();
    let drift_x = (time * 0.16).sin();
    let drift_y = (time * 0.12).cos();
    let breathe = 1.0 + 0.08 * (time * 0.18).sin();
    let breathe2 = 1.0 + 0.09 * (time * 0.14 + 1.8).sin();

    if is_light() {
        // Soft mist titanium light base (#E3E6EE -> #D9DDE7): eliminates harsh white glare so #F4F5F8 cards lift cleanly
        painter.add(egui::Shape::mesh(vertical_mesh(
            rect,
            Color32::from_rgb(0xe3, 0xe6, 0xee),
            Color32::from_rgb(0xd9, 0xdd, 0xe7),
        )));
        painter.add(egui::Shape::mesh(radial_mesh(
            pos2(
                rect.right() - rect.width() * (0.18 + 0.02 * drift_x),
                rect.top() + rect.height() * (0.14 + 0.02 * drift_y),
            ),
            span * 0.54 * breathe,
            Color32::from_rgba_unmultiplied(238, 224, 210, 56),
            Color32::TRANSPARENT,
        )));
        painter.add(egui::Shape::mesh(radial_mesh(
            pos2(
                rect.left() + rect.width() * (0.18 + 0.02 * drift_y),
                rect.bottom() - rect.height() * (0.14 - 0.02 * drift_x),
            ),
            span * 0.52 * breathe2,
            Color32::from_rgba_unmultiplied(192, 210, 238, 52),
            Color32::TRANSPARENT,
        )));
    } else {
        // Midnight titanium Apple Pro dark base: deep obsidian blue-black with subtle top-left sapphire and bottom-right warm titanium glows
        painter.add(egui::Shape::mesh(vertical_mesh(
            rect,
            Color32::from_rgb(0x0b, 0x0d, 0x14),
            Color32::from_rgb(0x07, 0x09, 0x0e),
        )));
        painter.add(egui::Shape::mesh(radial_mesh(
            pos2(
                rect.left() + rect.width() * (0.16 + 0.025 * drift_x),
                rect.top() + rect.height() * (0.12 + 0.025 * drift_y),
            ),
            span * 0.56 * breathe,
            Color32::from_rgba_unmultiplied(28, 96, 214, 34),
            Color32::TRANSPARENT,
        )));
        painter.add(egui::Shape::mesh(radial_mesh(
            pos2(
                rect.right() - rect.width() * (0.14 + 0.025 * drift_y),
                rect.bottom() - rect.height() * (0.14 - 0.025 * drift_x),
            ),
            span * 0.50 * breathe2,
            Color32::from_rgba_unmultiplied(166, 122, 82, 22),
            Color32::TRANSPARENT,
        )));
    }
    let _ = pal;
}

/// Unified content card: soft frosted white over mist base, or anodized titanium with 1 px top metallic highlight in dark mode.
pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    bento_card(ui, BentoTint::Neutral, add)
}

/// Nested sub-card (mist stone light / anodized dark titanium inset).
pub fn bento_tile<R>(ui: &mut Ui, _tint: BentoTint, add: impl FnOnce(&mut Ui) -> R) -> R {
    let light = is_light();
    let fill = if light {
        Color32::from_rgba_unmultiplied(0xe9, 0xec, 0xf2, 238)
    } else {
        Color32::from_rgba_unmultiplied(0x1c, 0x20, 0x2d, 232)
    };
    let stroke = Stroke::new(
        1.0_f32,
        if light {
            Color32::from_rgba_unmultiplied(20, 24, 34, 18)
        } else {
            Color32::from_white_alpha(18)
        },
    );
    egui::Frame::new()
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(14))
        .outer_margin(egui::Margin::symmetric(2, 3))
        .inner_margin(egui::Margin::symmetric(16, 14))
        .show(ui, |ui| {
            let w = ui.available_width().max(80.0);
            ui.set_min_width(w);
            ui.set_max_width(w);
            add(ui)
        })
        .inner
}

/// Top-level content card (16 px radius, mist titanium / midnight titanium material with 1 px top metallic highlight).
pub fn bento_card<R>(ui: &mut Ui, _tint: BentoTint, add: impl FnOnce(&mut Ui) -> R) -> R {
    let light = is_light();
    let bg_slot = ui.painter().add(egui::Shape::Noop);
    let inner = egui::Frame::new()
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(16))
        .outer_margin(egui::Margin::symmetric(0, 4))
        .inner_margin(tokens::card_margin())
        .show(ui, |ui| {
            let w = ui.available_width().max(80.0);
            ui.set_min_width(w);
            ui.set_max_width(w);
            add(ui)
        });
    let rect = inner.response.rect.shrink2(vec2(0.0, 4.0));
    let cr = CornerRadius::same(16);
    let mut shapes = Vec::with_capacity(4);
    if light {
        shapes.push(egui::Shape::rect_filled(
            rect.translate(vec2(0.0, 3.0)),
            cr,
            Color32::from_rgba_unmultiplied(20, 24, 34, 14),
        ));
        shapes.push(egui::Shape::rect_filled(
            rect,
            cr,
            Color32::from_rgba_unmultiplied(0xf4, 0xf5, 0xf8, 244),
        ));
        shapes.push(egui::Shape::rect_stroke(
            rect,
            cr,
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(20, 24, 34, 20)),
            StrokeKind::Inside,
        ));
        shapes.push(egui::Shape::line_segment(
            [
                pos2(rect.left() + 18.0, rect.top() + 1.0),
                pos2(rect.right() - 18.0, rect.top() + 1.0),
            ],
            Stroke::new(1.0_f32, Color32::from_white_alpha(190)),
        ));
    } else {
        shapes.push(egui::Shape::rect_filled(
            rect.translate(vec2(0.0, 4.0)),
            cr,
            Color32::from_black_alpha(64),
        ));
        shapes.push(egui::Shape::rect_filled(
            rect,
            cr,
            Color32::from_rgba_unmultiplied(0x15, 0x18, 0x22, 244),
        ));
        shapes.push(egui::Shape::rect_stroke(
            rect,
            cr,
            Stroke::new(1.0_f32, Color32::from_white_alpha(15)),
            StrokeKind::Inside,
        ));
        // 1 px brushed metallic top highlight in midnight titanium mode
        shapes.push(egui::Shape::line_segment(
            [
                pos2(rect.left() + 18.0, rect.top() + 1.0),
                pos2(rect.right() - 18.0, rect.top() + 1.0),
            ],
            Stroke::new(1.0_f32, Color32::from_white_alpha(36)),
        ));
    }
    ui.painter().set(bg_slot, egui::Shape::Vec(shapes));
    inner.inner
}

/// Crisp 1 px top highlight on cards providing visual thickness.
fn top_gloss(painter: &egui::Painter, rect: Rect, radius: u8) {
    let radius = f32::from(radius);
    let line = Rect::from_min_max(
        pos2(rect.left() + radius, rect.top() + 0.5),
        pos2(rect.right() - radius, rect.top() + 1.5),
    );
    painter.rect_filled(line, CornerRadius::same(1), Color32::from_white_alpha(38));
}

/// The colour `t` of the way from `a` to `b` (`t` clamped).
pub(crate) fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let mix = |x: u8, y: u8| {
        (f32::from(x) + (f32::from(y) - f32::from(x)) * t.clamp(0.0, 1.0)).round() as u8
    };
    Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}

/// Horizontal sheen / progress-fill mesh strictly clipped to a rounded pill silhouette.
///
/// Samples each semicircular endcap with 12 cosine-spaced segments and the flat span evenly,
/// keeping ends smoothly rounded at any bar width.
pub(crate) fn pill_band_mesh(
    pill: Rect,
    x0: f32,
    x1: f32,
    mut color_at: impl FnMut(f32) -> Color32,
) -> Option<Mesh> {
    let left = x0.max(pill.left());
    let right = x1.min(pill.right());
    if right - left <= 0.5 || pill.height() <= 1.0 {
        return None;
    }
    let r = (pill.height() * 0.5).min(pill.width() * 0.5);
    let cy = pill.center().y;
    let lc = pill.left() + r;
    let rc = pill.right() - r;
    let span = (x1 - x0).max(1e-3);

    // Build strictly increasing x samples: dense left cap + flat center + dense right cap
    let mut xs: Vec<f32> = Vec::with_capacity(40);
    let mut push_x = |x: f32| {
        let clamped = x.clamp(left, right);
        if xs.last().is_none_or(|&prev| clamped - prev > 1e-3) {
            xs.push(clamped);
        }
    };

    const CAP_STEPS: usize = 12;
    const MID_STEPS: usize = 8;

    push_x(left);
    // 1) Left semicircle [left, lc]
    if left < lc {
        let l_end = right.min(lc);
        for i in 1..=CAP_STEPS {
            let a = (i as f32 / CAP_STEPS as f32) * std::f32::consts::FRAC_PI_2;
            let x = pill.left() + r * (1.0 - a.cos());
            if x > left && x < l_end {
                push_x(x);
            }
        }
        push_x(l_end);
    }
    // 2) Flat middle [lc, rc]
    let m0 = left.max(lc);
    let m1 = right.min(rc);
    if m1 > m0 {
        for i in 1..=MID_STEPS {
            let u = i as f32 / MID_STEPS as f32;
            push_x(m0 + (m1 - m0) * u);
        }
    }
    // 3) Right semicircle [rc, right]
    if right > rc {
        let r_start = left.max(rc);
        push_x(r_start);
        for i in 1..=CAP_STEPS {
            let a = (i as f32 / CAP_STEPS as f32) * std::f32::consts::FRAC_PI_2;
            let x = rc + r * a.sin();
            if x > r_start && x < right {
                push_x(x);
            }
        }
    }
    push_x(right);

    if xs.len() < 2 {
        return None;
    }

    let mut mesh = Mesh::default();
    mesh.vertices.reserve(xs.len() * 2);
    mesh.indices.reserve((xs.len() - 1) * 6);

    for &x in &xs {
        let dx = if x < lc {
            lc - x
        } else if x > rc {
            x - rc
        } else {
            0.0
        };
        let half_h = (r * r - dx * dx).max(0.0).sqrt();
        let t = ((x - x0) / span).clamp(0.0, 1.0);
        let c = color_at(t);
        mesh.colored_vertex(pos2(x, cy - half_h), c);
        mesh.colored_vertex(pos2(x, cy + half_h), c);
    }
    for i in 0..(xs.len() - 1) {
        let a = (i * 2) as u32;
        mesh.add_triangle(a, a + 1, a + 2);
        mesh.add_triangle(a + 1, a + 3, a + 2);
    }
    Some(mesh)
}

/// A quad shaded from `left` to `right`.
pub(crate) fn horizontal_mesh(rect: Rect, left: Color32, right: Color32) -> Mesh {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), left);
    mesh.colored_vertex(rect.left_bottom(), left);
    mesh.colored_vertex(rect.right_top(), right);
    mesh.colored_vertex(rect.right_bottom(), right);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_launcher_theme_when_the_system_uses_light_mode() {
        let ctx = egui::Context::default();
        apply(&ctx);
        let input = egui::RawInput {
            system_theme: Some(egui::Theme::Light),
            ..Default::default()
        };
        let _ = ctx.run_ui(input, |ui| {
            let ctx = ui.ctx();
            assert_eq!(ctx.theme(), egui::Theme::Light);
            assert_eq!(ctx.global_style().visuals.override_text_color, Some(text()));
        });
    }

    #[test]
    fn gradient_hits_its_stops_and_clamps() {
        assert_eq!(gradient_at(0.0), STOPS[0].1);
        assert_eq!(gradient_at(1.0), STOPS[2].1);
        assert_eq!(gradient_at(-3.0), STOPS[0].1);
        assert_eq!(gradient_at(9.0), STOPS[2].1);
    }

    /// Monochrome palette: gradient must remain neutral gray (R=G=B within 2).
    #[test]
    fn the_backdrop_stays_neutral_grey() {
        for i in 0..=20 {
            let c = gradient_at(i as f32 / 20.0);
            let (r, g, b) = (i16::from(c.r()), i16::from(c.g()), i16::from(c.b()));
            assert!(
                (r - g).abs() <= 2 && (g - b).abs() <= 2,
                "gradient step {i} is not neutral gray: {c:?}"
            );
        }
    }

    #[test]
    fn text_on_cards_meets_wcag_aa_over_the_whole_gradient() {
        for i in 0..=20 {
            let card = card_over(gradient_at(i as f32 / 20.0));
            assert!(contrast_ratio(TEXT, card) >= 4.5, "body text at {i}");
            assert!(contrast_ratio(TEXT_MUTED, card) >= 4.5, "muted text at {i}");
            for status in [GOOD, BAD, WARN] {
                assert!(contrast_ratio(status, card) >= 4.5, "status colour at {i}");
            }
        }
    }

    /// Primary button (near-white fill + near-black text) must meet contrast ratio.
    #[test]
    fn ink_text_on_the_white_button_meets_wcag_aa() {
        assert!(contrast_ratio(ON_ACCENT, BUTTON) >= 4.5);
        assert!(contrast_ratio(ON_ACCENT, BUTTON_HOVER) >= 4.5);
    }

    /// Contrast of `text` over the overlay on top of `behind`, blended in linear light (the
    /// renderer's way, and the worst case for a dark veil over a light picture).
    fn contrast_over_overlay(text: Color32, behind: Color32) -> f64 {
        let a = f64::from(OVERLAY_ALPHA) / 255.0;
        let [r, g, b] = OVERLAY_RGB;
        let veil = luminance(Color32::from_rgb(r, g, b));
        let ground = a * veil + (1.0 - a) * luminance(behind);
        let lt = luminance(text);
        let (hi, lo) = if lt >= ground {
            (lt, ground)
        } else {
            (ground, lt)
        };
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn text_over_a_picture_meets_wcag_aa_whatever_the_picture() {
        for behind in [Color32::WHITE, Color32::BLACK, Color32::RED, Color32::BLUE] {
            assert!(
                contrast_over_overlay(TEXT, behind) >= 4.5,
                "text over {behind:?}"
            );
            assert!(
                contrast_over_overlay(TEXT_MUTED, behind) >= 4.5,
                "muted over {behind:?}"
            );
        }
    }

    #[test]
    fn controls_and_cards_keep_their_text_readable() {
        for ground in [INK_2, ERROR_FILL, SUCCESS_FILL] {
            assert!(contrast_ratio(TEXT, ground) >= 4.5, "text on {ground:?}");
        }
        assert!(contrast_ratio(BAD, ERROR_FILL) >= 4.5, "error title");
        assert!(contrast_ratio(GOOD, SUCCESS_FILL) >= 4.5, "success title");
    }

    /// Focus ring sits outside the control over the background, so contrast is checked against INK.
    #[test]
    fn the_focus_ring_stands_out_from_every_surface() {
        for ground in [INK, INK_2, Color32::from_rgb(0x4a, 0x4d, 0x53)] {
            assert!(contrast_ratio(FOCUS, ground) >= 3.0, "focus on {ground:?}");
        }
    }

    #[test]
    fn lerp_color_runs_between_its_ends() {
        assert_eq!(lerp_color(INK, ACCENT, 0.0), INK);
        assert_eq!(lerp_color(INK, ACCENT, 1.0), ACCENT);
        assert_eq!(lerp_color(INK, ACCENT, 9.0), ACCENT);
    }

    #[test]
    fn contrast_of_black_on_white_is_21() {
        let ratio = contrast_ratio(Color32::BLACK, Color32::WHITE);
        assert!((ratio - 21.0).abs() < 0.01);
    }

    #[test]
    fn gradient_mesh_covers_the_rect() {
        let rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(100.0, 200.0));
        let mesh = gradient_mesh(rect);
        assert_eq!(mesh.vertices.len(), STOPS.len() * 2);
        assert_eq!(mesh.indices.len(), (STOPS.len() - 1) * 6);
        assert_eq!(mesh.calc_bounds(), rect);
    }

    /// Radial glow is a triangle fan: 1 center vertex, 97 rim vertices, 96 triangles.
    #[test]
    fn the_bloom_fans_out_from_the_centre() {
        let mesh = radial_mesh(pos2(10.0, 10.0), 40.0, Color32::WHITE, Color32::TRANSPARENT);
        assert_eq!(mesh.vertices.len(), 1 + 97);
        assert_eq!(mesh.indices.len(), 96 * 3);
        assert_eq!(mesh.vertices[0].pos, pos2(10.0, 10.0));
    }
}
