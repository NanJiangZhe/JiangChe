//! The full-window launch screen: the splash picture covering the window with a slow Ken Burns
//! drift, a dark gradient at the bottom, the stages of the launch, a large progress bar fed by
//! VIctory's progress lines, the elapsed time and the time left, and Cancel. At start-up the same
//! picture shows for a moment with the name alone.

use eframe::egui::{self, Align2, Color32, FontId, Rect, Stroke, Ui, epaint::Mesh, pos2, vec2};

use crate::app::App;
use crate::launch_progress::{self, Stage, Tracker};
use crate::progress::Progress;
use crate::widgets::{self, Status};
use crate::{bar, cover, splash, theme, tokens};

/// Widest the text column gets; it sits left, on the gradient.
const COLUMN_MAX: f32 = 880.0;
/// Ultra-thin refined progress hairline (no chunky bar).
const BAR: f32 = 4.0;
/// Room the text block takes at the bottom of the window.
const BLOCK_HEIGHT: f32 = 304.0;

/// What one frame of the launch screen shows.
struct View<'a> {
    stages: &'a [Stage],
    tracker: &'a Tracker,
    status: String,
    now: f64,
    can_cancel: bool,
    /// 正在预热、还没进游戏：给一个「跳过预热」，不想等的人可以直接进去。
    can_skip_warm: bool,
    /// 这次预热还剩多少条（账本上算出来的），说清楚要等的是什么。
    warm_left: Option<u64>,
}

/// Draws the launch screen over the window when a job runs (or the preview is on), else the
/// start-up splash for its moment.
pub fn show(app: &mut App, ctx: &egui::Context) {
    let busy = app.running.is_some();
    let preview = app.preview_launch && !busy;
    if !app.splash.visible(busy) && !preview {
        return;
    }
    let layers = app.splash.layers(ctx);
    let now = app.now_secs();
    // 无论开场动画还是正式启动/预编译进度界面，均 100% 铺满整个窗口（彻底杜绝顶部导航栏被半截露出）；
    // 正式启动/预编译时在全屏遮罩顶部自带透明拖动区与深底浅色「− □ ×」窗口控制按钮。
    let screen = ctx.content_rect();
    let busy_closing = app.is_busy();
    let mut close_warn: Option<&'static str> = None;
    let mut cancel = false;
    let mut skip = false;
    let mut hide = false;
    egui::Area::new(egui::Id::new("launch_screen"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            ui.set_clip_rect(screen);
            let (rect, response) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
            let clip_time = app.splash.elapsed_secs();
            if !busy && !preview {
                // 片尾 0.6 秒淡出：主界面已经在下面画好了，让画面「化」过去，
                // 而不是视频一停就「啪」地切成另一张脸。
                let progress = app.splash.startup_progress();
                let left = (1.0 - progress) * splash::STARTUP_DURATION.as_secs_f32();
                ui.set_opacity((left / 0.6).clamp(0.0, 1.0));
            }
            paint_picture(ui, rect, &layers, &mut app.splash_clip, clip_time);
            if !busy && !preview {
                startup(ui, rect, app.splash.startup_progress());
                if response.clicked() {
                    app.splash.skip_startup();
                }
                return;
            }
            // 顶部隐形拖动带 + 右上角深底浅色窗口控制按钮（最小化 / 最大化 / 关闭）
            let ctrl_rect = Rect::from_min_size(
                pos2(rect.right() - 16.0 - 94.0, rect.top() + 12.0),
                vec2(94.0, 28.0),
            );
            let drag_strip = Rect::from_min_max(
                rect.min,
                pos2((ctrl_rect.left() - 8.0).max(rect.left()), rect.top() + 52.0),
            );
            crate::window_bar::drag_background(ui, drag_strip);
            let mut ctrl_ui = ui.new_child(egui::UiBuilder::new().max_rect(ctrl_rect));
            close_warn = crate::window_bar::window_controls_on_dark(&mut ctrl_ui, busy_closing);
            let preview_tracker;
            let (stages, tracker, status, can_cancel, can_skip_warm, warm_left) = if busy {
                let running = app.running.as_ref().map(|r| r.stages.clone());
                let status = match app.tracker.progress() {
                    Some(progress) => launch_progress::count_line(progress),
                    None => {
                        splash::status_text(None, app.log.back().map(String::as_str), "正在处理…")
                    }
                };
                let stage = app.tracker.stage();
                (
                    running.unwrap_or_default(),
                    &app.tracker,
                    status,
                    stage != Some(Stage::Start),
                    app.can_skip_warm(),
                    app.plan_warm_left,
                )
            } else {
                preview_tracker = preview_model(now);
                let status = launch_progress::count_line(
                    preview_tracker.progress().expect("the preview has a count"),
                );
                (
                    Stage::ALL.to_vec(),
                    &preview_tracker,
                    status,
                    true,
                    false,
                    None,
                )
            };
            let view = View {
                stages: &stages,
                tracker,
                status,
                now,
                can_cancel,
                can_skip_warm,
                warm_left,
            };
            (cancel, skip, hide) = block(ui, rect, &view);
        });
    if let Some(msg) = close_warn {
        app.notice = Some(msg.to_string());
    }
    if cancel {
        app.cancel_job();
    }
    if skip {
        app.skip_warm();
    }
    if hide {
        app.splash.hide_for_job();
        app.preview_launch = false;
    }
    // 跟随显示器原生刷新率/VRR 驱动动画（60–480Hz 自适应），不再锁死 30fps。
    ctx.request_repaint();
}

/// 铺满 `rect` 的底子：优先播启动动画，没有动画（或第一帧还没解出来）时退回静态图。
fn paint_picture(
    ui: &Ui,
    rect: Rect,
    layers: &[splash::Layer],
    clip: &mut crate::video::Clip,
    now: f64,
) {
    let painter = ui.painter();
    painter.add(egui::Shape::mesh(theme::gradient_mesh(rect)));
    clip.paint(ui, rect, now);
    if !clip.ready() {
        // 第一帧还没解出来：先放静态图，避免开场闪黑。
        let pointer = ui.input(|i| i.pointer.hover_pos());
        let lean = cover::parallax(pointer, rect, 0.15);
        for layer in layers {
            let (zoom, drift) = cover::slide_view(layer.index, layer.progress, 1.0);
            let uv = cover::cover_uv(layer.texture.size_vec2(), rect.size(), zoom, drift + lean);
            let tint = Color32::WHITE.gamma_multiply(layer.alpha);
            painter.image(layer.texture.id(), rect, uv, tint);
        }
    }
    painter.rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(6, 6, 7, 70));
    let solid_from = (rect.bottom() - BLOCK_HEIGHT).max(rect.top());
    painter.add(egui::Shape::mesh(fade_down(
        Rect::from_min_max(
            pos2(rect.left(), solid_from - 160.0),
            pos2(rect.right(), solid_from),
        ),
        0,
        theme::OVERLAY_ALPHA,
    )));
    painter.add(egui::Shape::mesh(fade_down(
        Rect::from_min_max(pos2(rect.left(), solid_from), rect.max),
        theme::OVERLAY_ALPHA,
        240,
    )));
}

/// A band of the overlay colour whose opacity runs from `top` to `bottom`.
fn fade_down(band: Rect, top: u8, bottom: u8) -> Mesh {
    let [r, g, b] = theme::OVERLAY_RGB;
    let at = |alpha| Color32::from_rgba_unmultiplied(r, g, b, alpha);
    let mut mesh = Mesh::default();
    mesh.colored_vertex(band.left_top(), at(top));
    mesh.colored_vertex(band.right_top(), at(top));
    mesh.colored_vertex(band.left_bottom(), at(bottom));
    mesh.colored_vertex(band.right_bottom(), at(bottom));
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    mesh
}

/// The text column's rectangle at the bottom left of the window.
fn column(rect: Rect) -> Rect {
    let side = tokens::XXL.min(rect.width() * 0.06).max(tokens::L);
    let width = (rect.width() - 2.0 * side).min(COLUMN_MAX);
    let top = (rect.bottom() - BLOCK_HEIGHT + tokens::M).max(rect.top() + 56.0);
    Rect::from_min_max(
        pos2(rect.left() + side, top),
        pos2(rect.left() + side + width, rect.bottom() - tokens::M),
    )
}

/// Start-up: the name over the picture; a click skips it.
fn startup(ui: &Ui, rect: Rect, progress: f32) {
    let col = column(rect);
    let painter = ui.painter();
    painter.text(
        pos2(col.left(), col.bottom() - 64.0),
        Align2::LEFT_BOTTOM,
        "江彻 GTA VI",
        FontId::proportional(64.0),
        theme::TEXT,
    );
    painter.text(
        pos2(col.left(), col.bottom() - 36.0),
        Align2::LEFT_BOTTOM,
        "正在启动 江彻 GTA VI…",
        FontId::proportional(tokens::SUBTITLE),
        theme::TEXT_MUTED,
    );
    // 底部一根 2 像素的进度条：让人知道这段动画有多长、还有多久进主界面，
    // 而不是「怎么等了这么久」。点一下可以跳过，所以右边也给一句话。
    let track = Rect::from_min_size(
        pos2(rect.left() + 40.0, rect.bottom() - 28.0),
        vec2((rect.width() - 80.0).max(60.0), 2.0),
    );
    painter.rect_filled(track, 1, Color32::from_white_alpha(28));
    let filled = Rect::from_min_size(track.min, vec2(track.width() * progress.clamp(0.0, 1.0), 2.0));
    painter.rect_filled(filled, 1, theme::ACCENT);
    painter.text(
        pos2(rect.right() - 40.0, rect.bottom() - 40.0),
        Align2::RIGHT_BOTTOM,
        "点击跳过",
        FontId::proportional(tokens::CAPTION),
        theme::TEXT_FAINT,
    );
}

/// The stages, the title, the bar, the timing and the buttons. Returns (cancel, skip warm, hide).
fn block(ui: &mut Ui, rect: Rect, view: &View) -> (bool, bool, bool) {
    let col = column(rect);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(col));
    let ui = &mut child;
    stepper(ui, view.stages, view.tracker.stage());
    ui.add_space(tokens::M);
    let title = view.tracker.stage().map_or("正在准备", Stage::label);
    let anim_t = ui.input(|i| i.time) as f32;
    ui.horizontal(|ui| {
        // 液态玻璃旋转光环 + 脉冲核心加载动画（预热与进游戏共用）
        let (orb_rect, _) = ui.allocate_exact_size(vec2(38.0, 38.0), egui::Sense::hover());
        paint_liquid_orb(ui.painter(), orb_rect.center(), 15.0, anim_t);
        ui.add_space(tokens::S);
        ui.label(
            egui::RichText::new(title)
                .size(40.0)
                .strong()
                .color(theme::TEXT),
        );
        if let Some(progress) = view.tracker.progress() {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(format!("{}%", progress.percent))
                        .size(tokens::TITLE)
                        .strong()
                        .color(theme::TEXT),
                );
            });
        }
    });
    ui.add(
        egui::Label::new(
            egui::RichText::new(view.status.as_str())
                .size(tokens::BODY)
                .color(theme::TEXT_MUTED),
        )
        .truncate(),
    );
    ui.add_space(tokens::M);
    bar::sized_bar(ui, view.tracker.fraction(), "", BAR);
    ui.add_space(tokens::M);
    let mut clicks = (false, false, false);
    ui.horizontal(|ui| {
        let eta = view.tracker.eta(view.now);
        let timing = launch_progress::timing_line(view.tracker.elapsed(view.now), eta);
        ui.label(
            egui::RichText::new(timing)
                .size(tokens::BODY)
                .color(theme::TEXT),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if view.can_cancel {
                clicks.0 = widgets::secondary_button(ui, true, "取消").clicked();
            }
            clicks.2 = widgets::secondary_button(ui, true, "显示详情").clicked();
            if view.can_skip_warm {
                clicks.1 = widgets::secondary_button(ui, true, "跳过预热，直接进游戏").clicked();
            }
        });
    });
    // 预热这一段说明白：分批做——这一轮做不完，下次启动接着做；撞上做不出来的会自己停。
    if view.can_skip_warm {
        ui.add_space(tokens::XS);
        let left = view
            .warm_left
            .map(|left| format!("这次要补 {left} 条"))
            .unwrap_or_else(|| "第一次启动要补一批".to_string());
        ui.add(
            egui::Label::new(
                egui::RichText::new(format!(
                    "{left}：玩过的场面里用到的着色器管线，提前编好，进游戏就不会一顿一顿的。\
                     做不完的下一轮启动接着做；不想等就点右边跳过，剩下的进游戏后按需编译。"
                ))
                .size(tokens::CAPTION)
                .color(theme::TEXT_MUTED),
            )
            .wrap(),
        );
    }
    clicks
}

/// 液态玻璃旋转光环 + 呼吸核心（预热与启动加载页专属动画，全刷新率平滑驱动）。
fn paint_liquid_orb(painter: &egui::Painter, center: egui::Pos2, radius: f32, t: f32) {
    let pulse = 0.5 + 0.5 * (t * 2.6).sin();
    // 外层玻璃底座环
    painter.circle_stroke(
        center,
        radius,
        Stroke::new(2.0, Color32::from_white_alpha(38)),
    );
    // 呼吸发光核心
    let core_r = 4.5 + 1.8 * pulse;
    painter.circle_filled(
        center,
        core_r + 3.5,
        theme::brand().gamma_multiply(0.24 + 0.14 * pulse),
    );
    painter.circle_filled(center, core_r, Color32::from_white_alpha(230));
    // 旋转弧线（18 段平滑尾迹）
    let start = t * 3.1;
    let span = std::f32::consts::PI * 1.25;
    let segs = 18usize;
    for i in 0..segs {
        let f0 = i as f32 / segs as f32;
        let f1 = (i + 1) as f32 / segs as f32;
        let a0 = start + span * f0;
        let a1 = start + span * f1;
        let p0 = pos2(center.x + radius * a0.cos(), center.y + radius * a0.sin());
        let p1 = pos2(center.x + radius * a1.cos(), center.y + radius * a1.sin());
        let alpha = (f1 * f1 * 235.0) as u8;
        let col = Color32::from_rgba_unmultiplied(
            theme::brand().r(),
            theme::brand().g(),
            theme::brand().b(),
            alpha,
        );
        painter.line_segment([p0, p1], Stroke::new(2.6, col));
    }
}

/// The stages as dots on a line: done (a check), current (a pulsing ring), still to come.
fn stepper(ui: &mut Ui, stages: &[Stage], current: Option<Stage>) {
    let time = ui.input(|i| i.time);
    ui.horizontal(|ui| {
        for (i, &stage) in stages.iter().enumerate() {
            if i > 0 {
                let (line, _) = ui.allocate_exact_size(vec2(40.0, 20.0), egui::Sense::hover());
                let done = current.is_some_and(|c| stage <= c);
                let color = if done {
                    theme::HOT_PINK
                } else {
                    theme::TEXT_MUTED.gamma_multiply(0.4)
                };
                ui.painter()
                    .hline(line.x_range(), line.center().y, Stroke::new(2.0_f32, color));
            }
            let (dot, _) = ui.allocate_exact_size(vec2(20.0, 20.0), egui::Sense::hover());
            let c = dot.center();
            let painter = ui.painter();
            match current {
                Some(now) if stage < now => widgets::status_icon(painter, c, 9.0, Status::Good),
                Some(now) if stage == now => {
                    let glow = crate::anim::pulse(time, 1.6);
                    painter.circle_filled(c, 9.0 + 3.0 * glow, theme::HOT_PINK.gamma_multiply(0.3));
                    painter.circle_filled(c, 7.0, theme::HOT_PINK);
                }
                _ => {
                    painter.circle_stroke(
                        c,
                        7.0,
                        Stroke::new(1.5_f32, theme::TEXT_MUTED.gamma_multiply(0.7)),
                    );
                }
            }
            let active = current == Some(stage);
            let label = egui::RichText::new(stage.label()).size(tokens::CAPTION + 1.0);
            ui.label(if active {
                label.color(theme::TEXT).strong()
            } else {
                label.color(theme::TEXT_MUTED)
            });
        }
    });
}

/// The preview's made-up progress: a shader warm moving at a steady pace (debug builds only reach
/// this, through `--preview-launch`).
fn preview_model(now: f64) -> Tracker {
    const TOTAL: u64 = 25_689;
    const CYCLE: f64 = 90.0;
    let started = now - now.rem_euclid(CYCLE);
    let make = |t: f64| {
        let done = (((t - started) / CYCLE) * TOTAL as f64) as u64;
        Progress {
            file: "shaders.rpf".to_string(),
            done,
            total: TOTAL,
            percent: done * 100 / TOTAL,
            what: "资源包".to_string(),
        }
    };
    let mut tracker = Tracker::start(started - 20.0);
    tracker.step("初始化引擎", started - 20.0);
    tracker.step("预热着色器缓存", started);
    tracker.observe(&make(started), started);
    tracker.observe(&make(now), now);
    tracker
}
