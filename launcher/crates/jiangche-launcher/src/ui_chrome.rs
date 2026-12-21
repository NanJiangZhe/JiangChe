//! The window's frame: the left navigation, the console drawer at the bottom and the toasts.

use eframe::egui::{self, Color32, CornerRadius, Rect, RichText, Stroke, Ui, pos2, vec2};

use crate::app::{App, Tab};
use crate::loglevel::{self, Level};
use crate::toast::Kind;
use crate::widgets::{self, Status};
use crate::{about, anim, theme, tokens};

/// Legacy left sidebar width (kept for compatibility).
#[allow(dead_code)]
pub const SIDEBAR_WIDTH: f32 = 228.0;
/// Top floating Apple Tahoe liquid-glass navigation bar height.
pub const TOP_NAV_HEIGHT: f32 = 58.0;
/// Secondary segmented pill sub-nav bar height.
pub const SUB_NAV_HEIGHT: f32 = 42.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TopHub {
    Home,
    Settings,
    Mods,
    Storage,
    Tools,
}

impl TopHub {
    const ALL: [(TopHub, &str, Tab); 5] = [
        (TopHub::Home, "Home", Tab::Home),
        (TopHub::Settings, "Settings", Tab::Play),
        (TopHub::Mods, "Mods", Tab::Mods),
        (TopHub::Storage, "Files & Saves", Tab::Saves),
        (TopHub::Tools, "Tools", Tab::Toolbox),
    ];

    fn of(tab: Tab) -> Self {
        match tab {
            Tab::Home => TopHub::Home,
            Tab::Play | Tab::Advice => TopHub::Settings,
            Tab::Mods | Tab::CustomMods | Tab::Coop => TopHub::Mods,
            Tab::Files | Tab::Saves | Tab::Shaders => TopHub::Storage,
            Tab::Setup | Tab::Toolbox | Tab::Diagnostics | Tab::FpsTest | Tab::Leaderboard => {
                TopHub::Tools
            }
        }
    }

    fn sub_tabs(self) -> &'static [(Tab, &'static str)] {
        match self {
            TopHub::Home => &[],
            TopHub::Settings => &[(Tab::Play, "Launch"), (Tab::Advice, "Recommended")],
            TopHub::Mods => &[
                (Tab::Mods, "Trainer"),
                (Tab::CustomMods, "Custom Mods"),
                (Tab::Coop, "Co-op"),
            ],
            TopHub::Storage => &[
                (Tab::Files, "Game Folder"),
                (Tab::Saves, "Saves"),
                (Tab::Shaders, "Shader Cache"),
            ],
            TopHub::Tools => &[
                (Tab::Setup, "Setup Check"),
                (Tab::Toolbox, "Toolbox"),
                (Tab::Diagnostics, "Diagnostics"),
                (Tab::FpsTest, "Benchmark"),
                (Tab::Leaderboard, "Leaderboard"),
            ],
        }
    }
}

/// Whether the current tab shows the secondary segmented pill bar (hidden on Home).
pub fn has_sub_nav(tab: Tab) -> bool {
    !TopHub::of(tab).sub_tabs().is_empty()
}

/// Unified Apple Tahoe top navigation and window bar (merges title bar and nav into one 56px strip).
pub fn top_nav(app: &mut App, ui: &mut Ui) {
    let active_hub = TopHub::of(app.tab);
    let light = theme::is_light();
    let full = ui.max_rect();

    // Drag window and double-click to maximize from empty areas
    crate::window_bar::drag_background(ui, full);

    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;

        // Brand mark
        let (mark, _mark_resp) = ui.allocate_exact_size(vec2(26.0, 26.0), egui::Sense::hover());
        match crate::icon::texture(ui.ctx()) {
            Some(texture) => {
                egui::Image::new(&texture)
                    .corner_radius(CornerRadius::same(7))
                    .paint_at(ui, mark);
            }
            None => {
                ui.painter()
                    .circle_filled(mark.center(), 4.5, theme::good());
            }
        }
        ui.label(
            RichText::new("JiangChe")
                .size(14.5)
                .strong()
                .color(theme::text()),
        );
        ui.label(
            RichText::new(format!("v{}", about::VERSION))
                .size(11.5)
                .color(theme::text_faint()),
        );
        let qq_resp = ui
            .add(
                egui::Label::new(
                    RichText::new("VODKA 0.8.1 Core")
                        .size(11.0)
                        .color(theme::text_faint()),
                )
                .sense(egui::Sense::hover()),
            );
        let _ = qq_resp;

        ui.add_space(12.0);

        // 2. Center Apple Liquid Glass segmented navigation (5 top hubs)
        let nav_slot = ui.painter().add(egui::Shape::Noop);
        let nav_resp = egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(4, 3))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for (hub, label, default_tab) in TopHub::ALL {
                        let selected = active_hub == hub;
                        let font = egui::FontId::proportional(13.0);
                        let galley = ui.painter().layout_no_wrap(
                            label.to_string(),
                            font,
                            Color32::PLACEHOLDER,
                        );
                        let sz = vec2(galley.size().x + 26.0, 30.0);
                        let (rect, resp) = ui.allocate_exact_size(sz, egui::Sense::click());
                        let r = CornerRadius::same(15);
                        if selected {
                            let fill = if light {
                                Color32::WHITE
                            } else {
                                Color32::from_rgb(0x2c, 0x2e, 0x36)
                            };
                            if light {
                                ui.painter().rect_filled(
                                    rect.translate(vec2(0.0, 1.5)),
                                    r,
                                    Color32::from_rgba_unmultiplied(17, 17, 20, 18),
                                );
                            }
                            ui.painter().rect_filled(rect, r, fill);
                            ui.painter().rect_stroke(
                                rect,
                                r,
                                Stroke::new(
                                    1.0,
                                    if light {
                                        Color32::from_rgba_unmultiplied(17, 17, 20, 14)
                                    } else {
                                        Color32::from_white_alpha(28)
                                    },
                                ),
                                egui::StrokeKind::Inside,
                            );
                        } else if resp.hovered() {
                            ui.painter().rect_filled(
                                rect,
                                r,
                                if light {
                                    Color32::from_rgba_unmultiplied(17, 17, 20, 10)
                                } else {
                                    Color32::from_white_alpha(14)
                                },
                            );
                        }
                        let fg = if selected || resp.hovered() {
                            theme::text()
                        } else {
                            theme::text_muted()
                        };
                        ui.painter()
                            .galley(rect.center() - galley.size() / 2.0, galley, fg);
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
                            && active_hub != hub
                        {
                            app.tab = default_tab;
                            app.settings_open = false;
                        }
                    }
                });
            });
        let nr = nav_resp.response.rect;
        let track_r = CornerRadius::same((nr.height() * 0.5) as u8);
        let track_fill = if light {
            Color32::from_rgba_unmultiplied(17, 17, 20, 15)
        } else {
            Color32::from_rgba_unmultiplied(255, 255, 255, 16)
        };
        let track_stroke = Stroke::new(
            1.0,
            if light {
                Color32::from_rgba_unmultiplied(17, 17, 20, 12)
            } else {
                Color32::from_white_alpha(20)
            },
        );
        ui.painter().set(
            nav_slot,
            egui::Shape::Vec(vec![
                egui::Shape::rect_filled(nr, track_r, track_fill),
                egui::Shape::rect_stroke(nr, track_r, track_stroke, egui::StrokeKind::Inside),
            ]),
        );

        // 3. Right: window controls + theme toggle + Credits + Notes
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;

            let busy_closing = app.is_busy() || app.update.busy();
            if let Some(msg) = crate::window_bar::window_controls(ui, busy_closing) {
                app.notice = Some(msg.to_string());
            }

            ui.add_space(4.0);

            let is_light = app.settings.light_mode;
            if theme_mode_pill(ui, false, !is_light, if is_light { "Dark" } else { "Light" }) {
                app.settings.light_mode = !is_light;
                theme::set_light_mode(app.settings.light_mode);
                theme::apply(ui.ctx());
                app.notice = Some(if app.settings.light_mode {
                    "Switched to Light frosted theme".to_string()
                } else {
                    "Switched to Dark graphite theme".to_string()
                });
            }

            if widgets::pill(ui, app.contributors_open, "Credits") {
                app.contributors_open = !app.contributors_open;
                if app.contributors_open {
                    app.release_notes_open = false;
                }
            }
            if widgets::pill(ui, app.release_notes_open, "Notes") {
                app.release_notes_open = !app.release_notes_open;
                if app.release_notes_open {
                    app.contributors_open = false;
                }
            }
        });
    });
}

/// Secondary segmented pill navigation for non-Home pages (direct access to all 13 views).
pub fn sub_nav(app: &mut App, ui: &mut Ui) {
    let subs = TopHub::of(app.tab).sub_tabs();
    if subs.is_empty() {
        return;
    }
    ui.horizontal_centered(|ui| {
        if let Some(tab) = widgets::segmented_tabs(ui, subs, app.tab) {
            app.tab = tab;
            app.settings_open = false;
        }
    });
}
/// Width of the right-side settings drawer.
pub const SHEET_WIDTH: f32 = 470.0;
const CONSOLE_HEIGHT: f32 = 232.0;
/// Width of a toast.
const TOAST_WIDTH: f32 = 360.0;
/// Distance a toast slides in from the right edge.
const TOAST_SLIDE: f32 = 40.0;

/// Grouped navigation structure using built-in geometric glyphs (no missing font boxes).
const NAV_GROUPS: [(&str, &[(Tab, &str, &str)]); 4] = [
    (
        "Play",
        &[
            (Tab::Home, "Home", "●"),
            (Tab::Play, "Launch", "◎"),
            (Tab::Advice, "Recommended", "★"),
        ],
    ),
    (
        "Content",
        &[
            (Tab::Files, "Game Folder", "■"),
            (Tab::Saves, "Saves", "◆"),
            (Tab::Shaders, "Shader Cache", "○"),
            (Tab::Mods, "Trainer", "▲"),
            (Tab::CustomMods, "Custom Mods", "◇"),
        ],
    ),
    (
        "System",
        &[
            (Tab::Setup, "Setup Check", "✓"),
            (Tab::Toolbox, "Toolbox", "+"),
            (Tab::Diagnostics, "Diagnostics", "≡"),
        ],
    ),
    (
        "Community",
        &[
            (Tab::FpsTest, "Benchmark", "▶"),
            (Tab::Leaderboard, "Leaderboard", "☆"),
        ],
    ),
];

/// Compact liquid-glass left sidebar with brand header, four navigation groups, and footer actions.
pub fn sidebar(app: &mut App, ui: &mut Ui) {
    let outer_rect = ui.max_rect();
    // Sidebar backdrop: subtle frosted liquid-glass rounded panel.
    let panel_slot = ui.painter().add(egui::Shape::Noop);

    let prev_tab = app.tab;

    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(10, 12))
        .show(ui, |ui| {
            // 1. Brand header (icon + title + version)
            ui.horizontal(|ui| {
                let (mark, mark_resp) =
                    ui.allocate_exact_size(vec2(34.0, 34.0), egui::Sense::click());
                if mark_resp.clicked() {
                    let _ = app;
                }
                match crate::icon::texture(ui.ctx()) {
                    Some(texture) => {
                        egui::Image::new(&texture)
                            .corner_radius(CornerRadius::same(10))
                            .paint_at(ui, mark);
                    }
                    None => {
                        ui.painter()
                            .rect_filled(mark, CornerRadius::same(10), theme::accent());
                    }
                }
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.label(
                        RichText::new("JiangChe GTA VI")
                            .size(15.0)
                            .strong()
                            .color(theme::text()),
                    );
                    ui.label(
                        RichText::new(about::VERSION)
                            .size(11.0)
                            .color(theme::text_faint()),
                    );
                });
            });

            ui.add_space(10.0);
            let sep = ui.available_rect_before_wrap();
            ui.painter().hline(
                sep.left()..=sep.right(),
                sep.top(),
                Stroke::new(1.0, theme::divider()),
            );
            ui.add_space(8.0);

            // 2. Scrollable navigation groups (reserves 118pt at bottom for theme toggle + Notes/Credits)
            let nav_h = (ui.available_height() - 120.0).max(160.0);
            egui::ScrollArea::vertical()
                .id_salt("sidebar_nav_scroll")
                .max_height(nav_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let pill_slot = ui.painter().add(egui::Shape::Noop);
                    let mut selected_rect: Option<Rect> = None;
                    ui.spacing_mut().item_spacing.y = 3.0;
                    for (g_idx, (group_title, items)) in NAV_GROUPS.iter().enumerate() {
                        if g_idx > 0 {
                            ui.add_space(8.0);
                        }
                        ui.horizontal(|ui| {
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(*group_title)
                                    .size(11.0)
                                    .color(theme::text_faint()),
                            );
                        });
                        ui.add_space(2.0);
                        for &(tab, label, icon) in *items {
                            let (clicked, rect) = sidebar_item(ui, app.tab == tab, label, icon);
                            if app.tab == tab {
                                selected_rect = Some(rect);
                            }
                            if clicked {
                                app.tab = tab;
                                app.settings_open = false;
                                selected_rect = Some(rect);
                            }
                        }
                    }
                    // Paint animated liquid-glass selection pill inside the ScrollArea
                    if let Some(rect) = selected_rect {
                        let ind_id = egui::Id::new("sidebar_active_jelly");
                        let prev_y_id = egui::Id::new("sidebar_prev_y");
                        let prev_y = ui.ctx().data(|d| d.get_temp::<f32>(prev_y_id));
                        if prev_tab != app.tab {
                            if let Some(old_y) = prev_y {
                                crate::jelly_glass::sidebar_impulse(ind_id, rect.center().y - old_y);
                            }
                        }
                        ui.ctx().data_mut(|d| d.insert_temp(prev_y_id, rect.center().y));

                        let cy = ui.ctx().animate_value_with_time(
                            egui::Id::new("sidebar_pill_y"),
                            rect.center().y,
                            0.18,
                        );
                        let base_pill = Rect::from_center_size(pos2(rect.center().x, cy), rect.size());
                        let jelly = crate::jelly_glass::update_widget(
                            ui.ctx(),
                            ind_id,
                            base_pill,
                            crate::jelly_glass::Input::default(),
                        );
                        let pill_rect = jelly.lens.transform_rect(base_pill);
                        let shapes = theme::liquid_glass_shapes(pill_rect, 16.0, 5.0, 0.96, true);
                        ui.painter().set(pill_slot, egui::Shape::Vec(shapes));
                    }
                });

            // 3. Footer theme toggle (Light / Dark) + Notes / Credits
            ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                ui.add_space(2.0);
                if ui
                    .add(
                        egui::Label::new(
                            RichText::new(about::AUTHORS)
                                .size(11.0)
                                .color(theme::text_faint()),
                        )
                        .sense(egui::Sense::click()),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(format!("{}\nClick to view credits", about::line()))
                    .clicked()
                {
                    app.contributors_open = !app.contributors_open;
                    if app.contributors_open {
                        app.release_notes_open = false;
                    }
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if widgets::pill(ui, app.release_notes_open, "Notes") {
                        app.release_notes_open = !app.release_notes_open;
                        if app.release_notes_open {
                            app.contributors_open = false;
                        }
                    }
                    if widgets::pill(ui, app.contributors_open, "Credits") {
                        app.contributors_open = !app.contributors_open;
                        if app.contributors_open {
                            app.release_notes_open = false;
                        }
                    }
                });
                ui.add_space(6.0);
                // Vector sun / crescent theme toggle pill (syncs live with in-game overlay)
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let is_light = app.settings.light_mode;
                    if theme_mode_pill(ui, is_light, true, "Light") && !is_light {
                        app.settings.light_mode = true;
                        theme::set_light_mode(true);
                        theme::apply(ui.ctx());
                        app.notice = Some("Switched to Light frosted UI (syncs with in-game overlay)".to_string());
                    }
                    if theme_mode_pill(ui, !is_light, false, "Dark") && is_light {
                        app.settings.light_mode = false;
                        theme::set_light_mode(false);
                        theme::apply(ui.ctx());
                        app.notice = Some("Switched to Dark graphite UI (syncs with in-game overlay)".to_string());
                    }
                });
                ui.add_space(6.0);
                let sep2 = ui.available_rect_before_wrap();
                ui.painter().hline(
                    sep2.left()..=sep2.right(),
                    sep2.bottom(),
                    Stroke::new(1.0, theme::divider()),
                );
            });
        });

    // Paint Bento liquid-glass sidebar backdrop (24px radius + soft lift shadow + Fresnel tint)
    let panel_shapes = theme::liquid_glass_shapes(outer_rect, 24.0, 8.0, 0.92, false);
    ui.painter().set(panel_slot, egui::Shape::Vec(panel_shapes));
    theme::paint_cursor_caustic(
        ui.painter(),
        outer_rect,
        24.0,
        ui.input(|i| i.pointer.hover_pos()),
        0.55,
    );
}

/// Theme toggle pill with pure vector sun/crescent icons (no font symbol dependency).
fn theme_mode_pill(ui: &mut Ui, selected: bool, is_sun: bool, label: &str) -> bool {
    let font = egui::FontId::proportional(13.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font, Color32::PLACEHOLDER);
    let size = vec2(galley.size().x + 42.0, 32.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let hover = ui.ctx().animate_bool_with_time(
        response.id.with("h"),
        response.hovered() || response.has_focus(),
        tokens::HOVER_TIME,
    );
    let on = ui
        .ctx()
        .animate_bool_with_time(response.id.with("on"), selected, 0.16);
    let radius = CornerRadius::same(16);
    let painter = ui.painter();
    if on > 0.05 || hover > 0.05 {
        painter.extend(theme::liquid_glass_shapes(
            rect,
            16.0,
            5.0,
            0.72 + 0.42 * on + 0.24 * hover,
            on > 0.25,
        ));
        if hover > 0.02 {
            theme::paint_cursor_caustic(
                painter,
                rect,
                16.0,
                ui.input(|i| i.pointer.hover_pos()),
                hover * 0.7,
            );
        }
    } else {
        let idle_fill = if theme::is_light() {
            Color32::from_rgba_unmultiplied(255, 255, 255, 178)
        } else {
            Color32::from_white_alpha(22)
        };
        painter.rect_filled(rect, radius, idle_fill);
        painter.rect_stroke(rect, radius, theme::stroke_soft(), egui::StrokeKind::Inside);
    }

    let ink = theme::lerp_color(
        theme::lerp_color(theme::text_muted(), theme::text(), hover),
        Color32::WHITE,
        on,
    );
    let icon_c = pos2(rect.left() + 18.0, rect.center().y);
    if is_sun {
        // Vector sun: solid core + 8 evenly spaced rays
        painter.circle_filled(icon_c, 3.3, ink);
        for i in 0..8 {
            let a = i as f32 * std::f32::consts::FRAC_PI_4;
            let dir = vec2(a.cos(), a.sin());
            painter.line_segment(
                [icon_c + dir * 4.8, icon_c + dir * 6.8],
                Stroke::new(1.3, ink),
            );
        }
    } else {
        // Vector crescent: smooth concave triangle strip built from outer and inner arcs
        let r_out = 5.8_f32;
        let r_in = 4.9_f32;
        let offset = vec2(2.6, -1.5);
        const STEPS: usize = 18;
        let mut mesh = egui::epaint::Mesh::default();
        mesh.vertices.reserve((STEPS + 1) * 2);
        mesh.indices.reserve(STEPS * 6);
        for i in 0..=STEPS {
            let t = i as f32 / STEPS as f32;
            let a_out = -1.10 + t * 3.80;
            let a_in = -0.82 + t * 3.24;
            let p_out = icon_c + vec2(a_out.cos(), a_out.sin()) * r_out;
            // Taper both tips to meet the outer arc while curving smoothly inward along the inner arc
            let p_in = if i == 0 || i == STEPS {
                p_out
            } else {
                icon_c + offset + vec2(a_in.cos(), a_in.sin()) * r_in
            };
            mesh.colored_vertex(p_out, ink);
            mesh.colored_vertex(p_in, ink);
        }
        for i in 0..STEPS {
            let a = (i * 2) as u32;
            mesh.add_triangle(a, a + 1, a + 2);
            mesh.add_triangle(a + 1, a + 3, a + 2);
        }
        painter.add(egui::Shape::mesh(mesh));
    }

    painter.galley(
        pos2(rect.left() + 30.0, rect.center().y - galley.size().y * 0.5),
        galley,
        ink,
    );
    widgets::focus_ring(ui, &response, rect, radius);
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

/// Sidebar item: circular icon badge, soft hover highlight, and pill active state.
fn sidebar_item(ui: &mut Ui, selected: bool, label: &str, icon: &str) -> (bool, Rect) {
    let w = ui.available_width().max(120.0);
    let (rect, response) = ui.allocate_exact_size(vec2(w, 34.0), egui::Sense::click());
    let hover = ui.ctx().animate_bool_with_time(
        response.id,
        response.hovered() || response.has_focus(),
        tokens::HOVER_TIME,
    );
    if !selected && hover > 0.01 {
        let hover_fill = if theme::is_light() {
            Color32::from_rgba_unmultiplied(0x16, 0x1e, 0x32, (16.0 * hover) as u8)
        } else {
            Color32::from_white_alpha((18.0 * hover) as u8)
        };
        ui.painter().rect_filled(rect, CornerRadius::same(16), hover_fill);
    }
    let ink = if selected {
        Color32::WHITE
    } else {
        theme::lerp_color(theme::text_muted(), theme::text(), hover)
    };
    // Circular icon badge on the left
    let badge_center = pos2(rect.left() + 18.0, rect.center().y);
    let badge_bg = if selected {
        Color32::from_white_alpha(38)
    } else if theme::is_light() {
        Color32::from_rgba_unmultiplied(0x16, 0x1e, 0x34, 14)
    } else {
        Color32::from_white_alpha(16)
    };
    ui.painter().circle_filled(badge_center, 11.0, badge_bg);
    let icon_galley = ui.painter().layout_no_wrap(
        icon.to_string(),
        egui::FontId::proportional(11.5),
        ink,
    );
    ui.painter().galley(badge_center - icon_galley.size() * 0.5, icon_galley, ink);

    let font = egui::FontId::proportional(13.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font, Color32::PLACEHOLDER);
    let shift_x = if selected { 36.0 } else { 35.0 + 1.5 * hover };
    ui.painter().galley(
        pos2(rect.left() + shift_x, rect.center().y - galley.size().y * 0.5),
        galley,
        ink,
    );
    widgets::focus_ring(ui, &response, rect, CornerRadius::same(16));
    (
        response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked(),
        rect,
    )
}

/// Right-side launch settings drawer styled to match the glass cards.
pub fn settings_sheet(app: &mut App, ui: &mut Ui) {
    egui::Frame::new()
        .fill(theme::surface_inset())
        .stroke(theme::stroke_soft())
        .corner_radius(tokens::radius(tokens::R_CARD))
        .inner_margin(egui::Margin::symmetric(18, 16))
        .shadow(theme::lift())
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(tokens::subtitle("Launch Settings"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if widgets::secondary_button(ui, true, "Close").clicked() {
                        app.settings_open = false;
                    }
                });
            });
            ui.label(tokens::caption("Changes are saved and reused on the next launch."));
            ui.add_space(tokens::S);
            // Segmented sections so the drawer stays compact
            ui.horizontal_wrapped(|ui| {
                for section in crate::ui_options::Section::ALL {
                    if widgets::pill(ui, app.settings_section == section, section.label()) {
                        app.settings_section = section;
                    }
                }
            });
            ui.add_space(tokens::S);
            hairline(ui);
            ui.add_space(tokens::M);
            egui::ScrollArea::vertical()
                .id_salt("settings-sheet")
                .auto_shrink([false, false])
                .show(ui, |ui| crate::ui_options::sheet(app, ui));
        });
}

/// Full-width 1px hairline divider.
fn hairline(ui: &mut Ui) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 1.0), egui::Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(1), theme::divider());
}

fn level_color(level: Level) -> Color32 {
    match level {
        Level::Step => theme::text(),
        Level::Error => theme::bad(),
        Level::Warn => theme::warn(),
        Level::Info => theme::text_muted(),
    }
}

/// Bottom status bar: inline music controls (left), version (mid), console and logs (right).
pub fn console_header(app: &mut App, ui: &mut Ui) {
    let top_rect = ui.max_rect();
    ui.painter().hline(
        top_rect.x_range(),
        top_rect.top(),
        Stroke::new(1.0, theme::divider()),
    );
    ui.add_space(4.0);
    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;

        // 1. Left: compact inline music bar
        crate::ui_music::inline_bar(app, ui);

        // 2. Version indicator (overwrite-only upgrades via Setup; online update check disabled)
        ui.label(
            RichText::new(format!("v{}", about::VERSION))
                .size(11.5)
                .color(theme::text_muted()),
        );

        // 3. Right: console toggle, copy/clear, and log folder shortcuts
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            if ui
                .add(
                    egui::Label::new(
                        RichText::new("Launcher Logs")
                            .size(11.5)
                            .color(theme::text_muted()),
                    )
                    .sense(egui::Sense::click()),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                app.open_launcher_log_dir();
            }
            ui.label(RichText::new("·").size(11.5).color(theme::text_faint()));
            if ui
                .add(
                    egui::Label::new(
                        RichText::new("Game Logs")
                            .size(11.5)
                            .color(theme::text_muted()),
                    )
                    .sense(egui::Sense::click()),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                app.open_game_log_dir();
            }
            ui.label(RichText::new("·").size(11.5).color(theme::text_faint()));
            let verb = if app.drawer_open { "Hide Console" } else { "Console" };
            let console_label = if app.log.is_empty() {
                verb.to_string()
            } else {
                format!("{verb} ({})", app.log.len())
            };
            if ui
                .add(
                    egui::Label::new(
                        RichText::new(console_label)
                            .size(11.5)
                            .color(if app.drawer_open {
                                theme::text()
                            } else {
                                theme::text_muted()
                            }),
                    )
                    .sense(egui::Sense::click()),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                app.drawer_open = !app.drawer_open;
            }
            if app.drawer_open {
                if ui
                    .add_enabled(
                        !app.log.is_empty(),
                        egui::Label::new(
                            RichText::new("Clear").size(11.5).color(theme::text_muted()),
                        )
                        .sense(egui::Sense::click()),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    app.log.clear();
                }
                if ui
                    .add_enabled(
                        !app.log.is_empty(),
                        egui::Label::new(
                            RichText::new("Copy Log").size(11.5).color(theme::text_muted()),
                        )
                        .sense(egui::Sense::click()),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    ui.ctx().copy_text(app.log_text());
                    app.notice = Some("Copied log to clipboard.".to_string());
                }
            }
        });
    });
}

/// The log, one colour per level, newest at the bottom.
pub fn console_body(app: &App, ui: &mut Ui) {
    theme::card(ui, |ui| {
        egui::ScrollArea::vertical()
            .id_salt("log")
            .stick_to_bottom(true)
            .auto_shrink([false, false])
            .max_height(CONSOLE_HEIGHT - 60.0)
            .show(ui, |ui| {
                if app.log.is_empty() {
                    ui.label(
                        RichText::new("Build and game output will appear here.")
                            .color(theme::text_muted()),
                    );
                }
                for line in &app.log {
                    let level = loglevel::classify_line(line);
                    let mut text = RichText::new(line).monospace().color(level_color(level));
                    if level == Level::Step {
                        text = text.strong();
                    }
                    ui.label(text);
                }
            });
    });
}

/// Height of the console drawer's body.
pub const fn console_height() -> f32 {
    CONSOLE_HEIGHT
}

fn kind_status(kind: Kind) -> Status {
    match kind {
        Kind::Success => Status::Good,
        Kind::Error => Status::Bad,
        Kind::Info => Status::Warn,
    }
}

/// The toasts, stacked at the top right: each slides in from the right edge and fades out.
pub fn toasts(app: &mut App, ctx: &egui::Context) {
    let now = ctx.input(|i| i.time);
    app.toasts.prune(now);
    if app.toasts.is_empty() {
        return;
    }
    let screen = ctx.content_rect();
    let mut y = screen.top() + TOP_NAV_HEIGHT + tokens::S;
    for toast in app.toasts.visible() {
        let entered = anim::ease_out_cubic(((now - toast.born) / tokens::TOAST_IN) as f32);
        let x = screen.right() - tokens::M - TOAST_WIDTH + (1.0 - entered) * TOAST_SLIDE;
        let shown = egui::Area::new(egui::Id::new(("toast", toast.text.as_str())))
            .order(egui::Order::Tooltip)
            .fixed_pos(pos2(x, y))
            .interactable(false)
            .show(ctx, |ui| {
                ui.set_opacity(toast.alpha(now));
                toast_card(ui, kind_status(toast.kind), &toast.text);
            });
        y += shown.response.rect.height() + tokens::S;
    }
    ctx.request_repaint_after(std::time::Duration::from_millis(16));
}

fn toast_card(ui: &mut Ui, status: Status, text: &str) {
    let bg_slot = ui.painter().add(egui::Shape::Noop);
    let inner = egui::Frame::new()
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(18))
        .inner_margin(egui::Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.set_width(TOAST_WIDTH - 32.0);
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(20.0, 20.0), egui::Sense::hover());
                widgets::status_icon(ui.painter(), rect.center(), 9.0, status);
                ui.add(egui::Label::new(tokens::body(text)).wrap());
            });
        });
    let shapes = theme::liquid_glass_shapes(inner.response.rect, 18.0, 5.5, 0.96, false);
    ui.painter().set(bg_slot, egui::Shape::Vec(shapes));
}
