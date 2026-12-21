//! Bottom "music island": collapsed into a slim capsule, expanding into a compact player panel on hover.
//!
//! Three design lessons worth keeping:
//! 1. All icons are **custom-drawn** (triangle / bars), avoiding symbols like `❚❚` that render as missing-glyph boxes.
//! 2. Expanding **switches layouts** instead of stretching one layout so collapsed and expanded buttons never overlap.
//! 3. Expanded content fades in only after the capsule has grown enough (`smoothstep(0.55, 1.0, open)`) and clips to bounds.
//!
//! Shown when music is enabled, `music/` has tracks, the game is not running, and the splash is not covering the window.

use std::time::Duration;

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, pos2, vec2};

use crate::app::App;
use crate::{anim, lyrics, theme, tokens};

/// Collapsed / expanded dimensions.
const W_CLOSED: f32 = 272.0;
const H_CLOSED: f32 = 54.0;
const W_OPEN: f32 = 132.0;
const H_OPEN: f32 = 108.0;

/// Smooth S-curve easing over 0..1 so text fades in slightly delayed.
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Play / pause glyph: two rounded bars or a triangle.
fn paint_play_pause(painter: &egui::Painter, rect: Rect, playing: bool, color: Color32) {
    let center = rect.center();
    let scale = rect.width() / 26.0;
    if playing {
        let bar = vec2(3.0, 11.0) * scale;
        for dx in [-3.2_f32, 3.2] {
            painter.rect_filled(
                Rect::from_center_size(center + vec2(dx * scale, 0.0), bar),
                egui::CornerRadius::same(1),
                color,
            );
        }
    } else {
        let r = 6.5 * scale;
        painter.add(egui::Shape::convex_polygon(
            vec![
                pos2(center.x - r * 0.5, center.y - r),
                pos2(center.x - r * 0.5, center.y + r),
                pos2(center.x + r * 0.85, center.y),
            ],
            color,
            Stroke::NONE,
        ));
    }
}

/// Previous / next glyph: a triangle with a vertical bar.
fn paint_step(painter: &egui::Painter, rect: Rect, forward: bool, color: Color32) {
    let c = rect.center();
    let r = 4.6;
    let dir = if forward { 1.0 } else { -1.0 };
    painter.add(egui::Shape::convex_polygon(
        vec![
            pos2(c.x - r * dir, c.y - r),
            pos2(c.x - r * dir, c.y + r),
            pos2(c.x + r * 0.55 * dir, c.y),
        ],
        color,
        Stroke::NONE,
    ));
    painter.rect_filled(
        Rect::from_center_size(pos2(c.x + r * 0.8 * dir, c.y), vec2(2.0, 9.2)),
        egui::CornerRadius::same(1),
        color,
    );
}

/// Breathing dot shown while playing when no cover art is present.
fn paint_dot(painter: &egui::Painter, center: Pos2, playing: bool, amount: f32) {
    if playing {
        for layer in 1..=3 {
            let alpha = (55.0 * amount / layer as f32) as u8;
            painter.circle_filled(
                center,
                2.4 + 2.0 * layer as f32,
                Color32::from_white_alpha(alpha),
            );
        }
    }
    painter.circle_filled(
        center,
        2.6,
        if playing { theme::text() } else { theme::text_faint() },
    );
}

fn paint_progress(painter: &egui::Painter, rect: Rect, fraction: f32, accent: Color32) {
    let y = rect.center().y;
    let slot = Rect::from_min_max(pos2(rect.left(), y - 1.5), pos2(rect.right(), y + 1.5));
    painter.rect_filled(slot, egui::CornerRadius::same(2), theme::track_bg());
    let done = Rect::from_min_max(slot.min, pos2(rect.left() + rect.width() * fraction, slot.max.y));
    painter.rect_filled(done, egui::CornerRadius::same(2), accent);
    let knob = if theme::is_light() {
        theme::brand()
    } else {
        Color32::WHITE
    };
    painter.circle_filled(
        pos2(done.right().clamp(rect.left(), rect.right()), y),
        3.2,
        knob,
    );
}

/// Frame-rate-independent spring controlling expansion progress.
fn spring_open(ctx: &egui::Context, target: f32) -> f32 {
    let id = egui::Id::new("music-island-spring");
    let (mut value, mut velocity) = ctx
        .data(|data| data.get_temp::<(f32, f32)>(id))
        .unwrap_or((0.0, 0.0));
    let dt = ctx.input(|input| input.stable_dt).clamp(0.001, 0.033);
    // Slightly underdamped for a gentle settle without wobbling.
    let stiffness = 190.0;
    let damping = 24.0;
    let accel = (target - value) * stiffness - velocity * damping;
    velocity += accel * dt;
    value += velocity * dt;
    if (target - value).abs() < 0.002 && velocity.abs() < 0.02 {
        value = target;
        velocity = 0.0;
    }
    ctx.data_mut(|data| data.insert_temp(id, (value, velocity)));
    if value != target {
        ctx.request_repaint();
    }
    value.clamp(0.0, 1.05)
}

/// Compact music player embedded inside the bottom Studio status bar (never overlaps cards).
pub fn inline_bar(app: &mut App, ui: &mut egui::Ui) {
    if !app.settings.music || app.music.tracks().is_empty() {
        return;
    }
    if app.splash.covering(app.running.is_some())
        || app.running.is_some()
        || app.game_pid.is_some()
    {
        return;
    }

    let index = app.music.index();
    if app.cover_tried != Some(index) {
        app.cover = app
            .music
            .cover()
            .and_then(|path| load_cover(ui.ctx(), &path))
            .map(|texture| (index, texture));
        app.cover_tried = Some(index);
    }

    let playing = app.music.is_playing();
    let raw_title = app.music.title();
    let title = raw_title
        .split_once('-')
        .map(|(_, rest)| rest.trim().to_string())
        .filter(|rest| !rest.is_empty())
        .unwrap_or(raw_title);
    let count = app.music.tracks().len();

    let mut action: Option<&'static str> = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let (cover_rect, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
        draw_cover(ui, ui.painter(), app, cover_rect, 6);

        let short_title = if title.chars().count() > 14 {
            format!("{}…", title.chars().take(13).collect::<String>())
        } else {
            title
        };
        ui.label(
            egui::RichText::new(short_title)
                .size(12.0)
                .color(theme::text()),
        );
        ui.label(
            egui::RichText::new(format!("{}/{count}", index + 1))
                .size(11.0)
                .color(theme::text_faint()),
        );

        let (prev_r, prev_resp) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
        if prev_resp.hovered() {
            ui.painter()
                .circle_filled(prev_r.center(), 11.0, theme::subtle_fill());
        }
        paint_step(
            ui.painter(),
            prev_r,
            false,
            if prev_resp.hovered() {
                theme::text()
            } else {
                theme::text_muted()
            },
        );
        if prev_resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text("Previous")
            .clicked()
        {
            action = Some("prev");
        }

        let (play_r, play_resp) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
        if play_resp.hovered() {
            ui.painter()
                .circle_filled(play_r.center(), 12.0, theme::subtle_fill());
        }
        paint_play_pause(ui.painter(), play_r, playing, theme::text());
        if play_resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(if playing { "Pause" } else { "Play" })
            .clicked()
        {
            action = Some("toggle");
        }

        let (next_r, next_resp) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
        if next_resp.hovered() {
            ui.painter()
                .circle_filled(next_r.center(), 11.0, theme::subtle_fill());
        }
        paint_step(
            ui.painter(),
            next_r,
            true,
            if next_resp.hovered() {
                theme::text()
            } else {
                theme::text_muted()
            },
        );
        if next_resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text("Next")
            .clicked()
        {
            action = Some("next");
        }
    });

    match action {
        Some("toggle") => app.music.toggle(),
        Some("next") => app.music.next(),
        Some("prev") => app.music.previous(),
        _ => {}
    }
}

/// Draws the music island. Does nothing when preconditions are not met.
pub fn island(app: &mut App, ctx: &egui::Context) {
    if !app.settings.music || app.music.tracks().is_empty() {
        return;
    }
    // Hide while splash is visible, a launch job is running, or the game is already alive
    // (`running` clears once the detached game starts, so also check `game_pid`).
    if app.splash.covering(app.running.is_some())
        || app.running.is_some()
        || app.game_pid.is_some()
    {
        return;
    }

    // Cover art: load once per track change (matching jpg/png). Cache failures too so we don't re-read disk 60x/s.
    let index = app.music.index();
    if app.cover_tried != Some(index) {
        app.cover = app
            .music
            .cover()
            .and_then(|path| load_cover(ctx, &path))
            .map(|texture| (index, texture));
        app.cover_tried = Some(index);
    }

    let playing = app.music.is_playing();
    let position = app.music.position();
    let total = app.music.duration();
    let fraction = match total {
        Some(total) if total.as_secs_f32() > 0.0 => {
            (position.as_secs_f32() / total.as_secs_f32()).clamp(0.0, 1.0)
        }
        _ => 0.0,
    };
    let time_text = match total {
        Some(total) => format!("{} / {}", lyrics::clock(position), lyrics::clock(total)),
        None => lyrics::clock(position),
    };
    // Strip leading `01-` track numbers; prefer `[ar:]` tag from LRC for artist.
    let raw_title = app.music.title();
    let title = raw_title
        .split_once('-')
        .map(|(_, rest)| rest.trim().to_string())
        .filter(|rest| !rest.is_empty())
        .unwrap_or(raw_title);
    let artist = app
        .music
        .lyrics()
        .and_then(|lyrics| lyrics.artist.clone())
        .unwrap_or_default();
    let current_line = app.music.lyrics().and_then(|lyrics| {
        let at = lyrics.current(position)?;
        Some((
            lyrics.line(at).unwrap_or_default().to_string(),
            lyrics.upcoming(at).map(str::to_string),
        ))
    });
    let count = app.music.tracks().len();

    let mut action: Option<&'static str> = None;
    let mut seek_to: Option<f32> = None;

    egui::Area::new(egui::Id::new("music-island"))
        .anchor(Align2::CENTER_BOTTOM, egui::vec2(0.0, -22.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            // Reserve the fully expanded rect and anchor to the bottom so the capsule grows upward.
            let (outer, _) = ui.allocate_exact_size(
                vec2(W_CLOSED + W_OPEN, H_CLOSED + H_OPEN),
                Sense::hover(),
            );
            let hover_id = egui::Id::new("music-island-hover");
            let was_hovered = ui
                .ctx()
                .data(|data| data.get_temp::<bool>(hover_id).unwrap_or(false));
            let open = spring_open(ui.ctx(), if was_hovered { 1.0 } else { 0.0 });
            let size = vec2(W_CLOSED + W_OPEN * open, H_CLOSED + H_OPEN * open);
            let body = Rect::from_center_size(
                pos2(outer.center().x, outer.bottom() - size.y / 2.0),
                size,
            );
            let radius_f = (size.y / 2.0).min(28.0);
            // Draw the 64-vertex 3D Fresnel liquid glass base first, then clip inner contents to the capsule.
            ui.painter().extend(theme::liquid_glass_shapes(
                body,
                radius_f,
                9.5,
                0.96 + 0.14 * open,
                false,
            ));
            let painter = ui.painter().with_clip_rect(body);

            // -- Collapsed: single row; fades out halfway to yield to expanded layout.
            let folded = 1.0 - smoothstep(0.15, 0.55, open);
            if folded > 0.01 {
                let t_base = theme::text();
                let m_base = theme::text_muted();
                let ink = Color32::from_rgba_unmultiplied(t_base.r(), t_base.g(), t_base.b(), (folded * 255.0) as u8);
                let faint = Color32::from_rgba_unmultiplied(m_base.r(), m_base.g(), m_base.b(), (folded * 255.0) as u8);
                let cy = body.top() + H_CLOSED / 2.0;
                let art = Rect::from_min_size(
                    pos2(body.left() + 10.0, cy - 17.0),
                    vec2(34.0, 34.0),
                );
                draw_cover(ui, &painter, app, art, 10);
                let text_left = art.right() + 11.0;
                let shown = if title.chars().count() > 12 {
                    format!("{}…", title.chars().take(12).collect::<String>())
                } else {
                    title.clone()
                };
                let font = FontId::proportional(tokens::BODY + 1.0);
                painter.text(
                    pos2(text_left, cy),
                    Align2::LEFT_CENTER,
                    &shown,
                    font.clone(),
                    ink,
                );
                let used = painter.layout_no_wrap(shown, font, ink).size().x;
                painter.text(
                    pos2(text_left + used + 7.0, cy),
                    Align2::LEFT_CENTER,
                    format!("{}/{}", index + 1, count),
                    FontId::proportional(tokens::CAPTION - 1.0),
                    faint,
                );
                let play_rect =
                    Rect::from_center_size(pos2(body.right() - 24.0, cy), vec2(26.0, 26.0));
                let play_hit = ui.interact(
                    play_rect.expand(5.0),
                    egui::Id::new("music-island-play"),
                    Sense::click(),
                );
                if play_hit.hovered() {
                    painter.circle_filled(play_rect.center(), 14.0, theme::subtle_fill());
                }
                paint_play_pause(&painter, play_rect, playing, ink);
                if play_hit.clicked() {
                    action = Some("toggle");
                }
            }

            // -- Expanded: cover + title + progress + lyrics + 3 buttons (separate layout).
            let shown = smoothstep(0.5, 1.0, open);
            if shown > 0.01 {
                let a = |v: u8| (f32::from(v) * shown) as u8;
                let t_base = theme::text();
                let m_base = theme::text_muted();
                let ac_base = theme::accent();
                let ink = Color32::from_rgba_unmultiplied(t_base.r(), t_base.g(), t_base.b(), a(255));
                let faint = Color32::from_rgba_unmultiplied(m_base.r(), m_base.g(), m_base.b(), a(255));
                let accent = Color32::from_rgba_unmultiplied(ac_base.r(), ac_base.g(), ac_base.b(), a(255));

                let pad = 14.0;
                let art = Rect::from_min_size(
                    pos2(body.left() + pad, body.top() + pad),
                    vec2(58.0, 58.0),
                );
                draw_cover(ui, &painter, app, art, 12);

                let text_left = art.right() + 12.0;
                painter.text(
                    pos2(text_left, art.top() + 4.0),
                    Align2::LEFT_TOP,
                    &title,
                    FontId::proportional(tokens::BODY + 3.0),
                    ink,
                );
                if !artist.is_empty() {
                    painter.text(
                        pos2(text_left, art.top() + 27.0),
                        Align2::LEFT_TOP,
                        &artist,
                        FontId::proportional(tokens::CAPTION),
                        faint,
                    );
                }
                // Track number pinned top-right next to cover.
                painter.text(
                    pos2(body.right() - pad, body.top() + 12.0),
                    Align2::RIGHT_TOP,
                    format!("{}/{}", index + 1, count),
                    FontId::proportional(tokens::CAPTION - 1.0),
                    faint,
                );

                // Progress bar
                let bar = Rect::from_min_max(
                    pos2(body.left() + pad, body.top() + 84.0),
                    pos2(body.right() - pad, body.top() + 88.0),
                );
                paint_progress(&painter, bar, fraction, accent);
                let bar_hit = ui.interact(
                    bar.expand2(vec2(0.0, 7.0)),
                    egui::Id::new("music-island-seek"),
                    Sense::click(),
                );
                if bar_hit.clicked()
                    && let Some(pointer) = bar_hit.interact_pointer_pos()
                {
                    seek_to = Some(
                        ((pointer.x - bar.left()) / bar.width()).clamp(0.0, 1.0),
                    );
                }
                painter.text(
                    pos2(body.right() - pad, bar.center().y - 12.0),
                    Align2::RIGHT_BOTTOM,
                    &time_text,
                    FontId::proportional(tokens::CAPTION - 1.0),
                    faint,
                );

                // Lyrics: current line + next line
                let lyric_y = bar.bottom() + 6.0;
                if let Some((line, next)) = &current_line {
                    painter.text(
                        pos2(body.left() + pad, lyric_y),
                        Align2::LEFT_TOP,
                        line,
                        FontId::proportional(tokens::CAPTION + 1.0),
                        ink,
                    );
                    if let Some(next) = next {
                        painter.text(
                            pos2(body.left() + pad + 4.0, lyric_y + 17.0),
                            Align2::LEFT_TOP,
                            next,
                            FontId::proportional(tokens::CAPTION - 1.0),
                            Color32::from_rgba_unmultiplied(m_base.r(), m_base.g(), m_base.b(), a(210)),
                        );
                    }
                }

                // Bottom three transport buttons
                let cy = body.bottom() - 18.0;
                let prev_rect =
                    Rect::from_center_size(pos2(body.center().x - 56.0, cy), vec2(30.0, 30.0));
                let next_rect =
                    Rect::from_center_size(pos2(body.center().x + 56.0, cy), vec2(30.0, 30.0));
                for (rect, id, forward) in [
                    (prev_rect, "music-island-prev", false),
                    (next_rect, "music-island-next", true),
                ] {
                    let hit = ui.interact(rect, egui::Id::new(id), Sense::click());
                    if hit.hovered() {
                        painter.circle_filled(rect.center(), 15.0, theme::subtle_fill());
                    }
                    paint_step(&painter, rect, forward, if hit.hovered() { theme::text() } else { ink });
                    if hit.clicked() {
                        action = Some(if forward { "next" } else { "prev" });
                    }
                }
                let big = Rect::from_center_size(pos2(body.center().x, cy), vec2(34.0, 34.0));
                painter.circle_filled(big.center(), 17.0, theme::subtle_fill());
                paint_play_pause(&painter, big, playing, ink);
                let big_hit =
                    ui.interact(big, egui::Id::new("music-island-play-big"), Sense::click());
                if big_hit.clicked() {
                    action = Some("toggle");
                }
            }

            // Hit-test hover against the current expanded rect.
            let hovered = ui
                .ctx()
                .pointer_hover_pos()
                .is_some_and(|pointer| body.contains(pointer));
            if hovered != was_hovered {
                ui.ctx().data_mut(|data| data.insert_temp(hover_id, hovered));
                ui.ctx().request_repaint();
            }
        });

    match action {
        Some("toggle") => app.music.toggle(),
        Some("next") => app.music.next(),
        Some("prev") => app.music.previous(),
        _ => {}
    }
    if let Some(fraction) = seek_to {
        app.music.seek(fraction);
    }
    // Keep pulsing and advancing progress while playing.
    if playing {
        ctx.request_repaint_after(Duration::from_millis(80));
    }
}

/// Cover art: rounded image when present, breathing dot otherwise.
fn draw_cover(
    ui: &egui::Ui,
    painter: &egui::Painter,
    app: &App,
    rect: Rect,
    radius: u8,
) {
    match &app.cover {
        Some((_, texture)) => {
            egui::Image::new(texture)
                .corner_radius(egui::CornerRadius::same(radius))
                .paint_at(ui, rect);
        }
        None => {
            painter.rect_filled(
                rect,
                egui::CornerRadius::same(radius),
                Color32::from_white_alpha(14),
            );
            let playing = app.music.is_playing();
            let pulse = if playing {
                0.5 + 0.5 * anim::pulse(ui.input(|i| i.time), 1.6)
            } else {
                0.0
            };
            paint_dot(painter, rect.center(), playing, pulse);
        }
    }
}

/// Decodes a cover file into a texture (silently returns None on failure).
///
/// **Sniffs header bytes instead of trusting extension**: downloaded covers are often PNGs saved as `.jpg`,
/// which `image::open` would reject based on extension alone.
fn load_cover(ctx: &egui::Context, path: &std::path::Path) -> Option<egui::TextureHandle> {
    let file = std::fs::File::open(path).ok()?;
    let reader = image::ImageReader::new(std::io::BufReader::new(file))
        .with_guessed_format()
        .ok()?;
    let image = reader.decode().ok()?.to_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    let pixels = image.into_raw();
    let color = egui::ColorImage::from_rgba_unmultiplied(size, &pixels);
    Some(ctx.load_texture(
        format!("cover:{}", path.display()),
        color,
        egui::TextureOptions::LINEAR,
    ))
}
