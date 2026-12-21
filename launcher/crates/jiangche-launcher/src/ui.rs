//! The window: the navigation, the page on screen, the console drawer, the toasts and the splash.
//! The pages are in `ui_home`, `ui_pages` and `ui_options`; every decision lives in the other
//! modules.

use std::time::Duration;

use eframe::egui;

use crate::app::{App, Tab};
use crate::{anim, home, theme, toast, tokens, ui_chrome, ui_home, ui_launch, ui_pages};

/// How often the window redraws while a job or a folder check runs.
const BUSY_REPAINT: Duration = Duration::from_millis(200);
/// While the game is running and the launcher is minimized, sleep deeply
/// (~0% CPU / 0 GPU draw) and only wake occasionally to detect game exit.
const GAME_IDLE_REPAINT: Duration = Duration::from_millis(1500);
/// Distance a page slides up while it fades in.
const PAGE_SLIDE: f32 = 12.0;
/// Seconds between two looks at the shader cache folder.
const CACHE_CHECK_EVERY: f64 = 2.0;

fn set_launcher_idle_priority(idle: bool) {
    use windows::Win32::System::Threading::{
        BELOW_NORMAL_PRIORITY_CLASS, GetCurrentProcess, NORMAL_PRIORITY_CLASS, SetPriorityClass,
    };
    let class = if idle {
        BELOW_NORMAL_PRIORITY_CLASS
    } else {
        NORMAL_PRIORITY_CLASS
    };
    unsafe {
        let _ = SetPriorityClass(GetCurrentProcess(), class);
    }
}

impl eframe::App for App {
    /// 无边框窗口开窗第一帧要有个底色，匹配当前亮白/暗黑主题，避免闪屏。
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        let [r, g, b, a]: [u8; 4] = if self.settings.light_mode {
            [227, 230, 238, 255]
        } else {
            [11, 13, 20, 255]
        };
        [
            f32::from(r) / 255.0,
            f32::from(g) / 255.0,
            f32::from(b) / 255.0,
            f32::from(a) / 255.0,
        ]
    }

    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.poll();
        // 排行榜游玩时长统计放在 logic() 中，确保启动游戏后启动器最小化休眠期间依然准确累计时长！
        let gpu_label = self.hw_report.gpu_name.clone();
        self.player_board
            .tick_playtime(self.game_pid.is_some(), &gpu_label);
        if let Some(msg) = self.player_board.poll(&gpu_label) {
            self.notice = Some(msg);
        }
        // `--launch`：等窗口真出来了再按启动，免得第一帧的布局还没准备好。
        if self.auto_launch && self.clock.elapsed().as_secs_f32() > 1.2 {
            self.auto_launch = false;
            self.start(false);
        }
        // 无系统边框，窗口的圆角、居中要自己补（只做一次）。
        crate::window_bar::prepare(ctx, frame);
        if std::mem::take(&mut self.close_requested) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        // 启动游戏后缩起来并降权休眠、释放背景视频纹理归还显存：只在游戏真起来的那一帧发一次。
        if self.settings.minimize_on_launch && self.game_pid.is_some() && !self.minimized {
            self.minimized = true;
            self.hero_clip.release_texture();
            self.splash_clip.release_texture();
            set_launcher_idle_priority(true);
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
        // 游戏退出后把最小化的启动器恢复并聚焦、还原正常优先级。
        if std::mem::take(&mut self.restore_requested) {
            set_launcher_idle_priority(false);
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        // 游戏运行且最小化时大幅拉长轮询间隔（1.5 秒），把 CPU/GPU 完全让给游戏；
        // 其他后台任务/更新检查保持 200 ms 响应。
        if self.minimized && self.game_pid.is_some() {
            ctx.request_repaint_after(GAME_IDLE_REPAINT);
        } else if self.is_busy() || self.update.busy() {
            ctx.request_repaint_after(BUSY_REPAINT);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // 游戏运行中且启动器确实处于最小化状态：直接跳过整页 egui 布局与绘制，零 GPU 负载。
        if self.minimized
            && self.game_pid.is_some()
            && ctx.input(|i| i.viewport().minimized.unwrap_or(true))
        {
            return;
        }
        // 有新版公告就先摆出来（在页面之上，但用的是独立窗口，不挡页面操作）。
        crate::ui_update::release_notes_window(self, &ctx);
        crate::ui_update::contributors_window(self, &ctx);
        let now = ctx.input(|i| i.time);
        self.handle_drops(&ctx);
        self.refresh_chips(now);
        if let Some(notice) = self.notice.take() {
            let kind = toast::classify(&notice);
            self.toasts.push(notice, kind, now);
        }
        if theme::is_light() != self.settings.light_mode {
            theme::set_light_mode(self.settings.light_mode);
            theme::apply(&ctx);
        }
        theme::paint_background(&ctx);
        // 一体化 Apple Tahoe 顶部导航与窗口栏（合并旧标题栏与导航栏，零双层堆叠）
        egui::Panel::top("tahoe_nav")
            .frame(egui::Frame::new().inner_margin(egui::Margin {
                left: 22,
                right: 16,
                top: 8,
                bottom: 6,
            }))
            .exact_size(ui_chrome::TOP_NAV_HEIGHT)
            .resizable(false)
            .show_separator_line(false)
            .show_inside(ui, |ui| ui_chrome::top_nav(self, ui));
        // 非首页展示精简二级分段胶囊，确保全部 13 个原有页面一键直达、一项不丢
        if ui_chrome::has_sub_nav(self.tab) {
            egui::Panel::top("tahoe_sub_nav")
                .frame(egui::Frame::new().inner_margin(egui::Margin {
                    left: 22,
                    right: 22,
                    top: 0,
                    bottom: 6,
                }))
                .exact_size(ui_chrome::SUB_NAV_HEIGHT)
                .resizable(false)
                .show_separator_line(false)
                .show_inside(ui, |ui| ui_chrome::sub_nav(self, ui));
        }
        // 启动设置：右侧抽屉（不再是导航里的一个页面）。
        //
        // 这里刻意**不用** `show_animated_inside`：它对「第一次打开」的面板拿不到上一次的宽度，
        // 实测会出现「按钮已经显示『关闭设置』，抽屉却一直不出现」。宁可少一段滑入动画，
        // 也不能让设置打不开——动效在别处补（按钮呼吸、扫光、导航下划线）。
        if self.settings_open {
            egui::Panel::right("settings")
                .frame(egui::Frame::new().inner_margin(egui::Margin {
                    left: 8,
                    right: 16,
                    top: 8,
                    bottom: 8,
                }))
                .exact_size(ui_chrome::SHEET_WIDTH)
                .resizable(false)
                .show_separator_line(false)
                .show_inside(ui, |ui| ui_chrome::settings_sheet(self, ui));
        }
        let open_frame = egui::Frame::new().inner_margin(egui::Margin {
            left: 22,
            right: 28,
            top: 6,
            bottom: 8,
        });
        let console_frame = egui::Frame::new().inner_margin(egui::Margin {
            left: 22,
            right: 22,
            top: 2,
            bottom: 6,
        });
        egui::Panel::bottom("console_head")
            .frame(console_frame)
            .exact_size(38.0)
            .resizable(false)
            .show_separator_line(false)
            .show_inside(ui, |ui| ui_chrome::console_header(self, ui));
        let drawer = egui::Panel::bottom("console_body")
            .frame(egui::Frame::new().inner_margin(egui::Margin {
                left: 22,
                right: 28,
                top: 0,
                bottom: 8,
            }))
            .exact_size(ui_chrome::console_height())
            .resizable(false);
        let open = self.drawer_open;
        drawer.show_animated_inside(ui, open, |ui| ui_chrome::console_body(self, ui));
        egui::CentralPanel::default()
            .frame(open_frame)
            .show_inside(ui, |ui| self.show_page(ui, now));
        ui_pages::confirm_clean(self, &ctx);
        rt_confirm_modal(self, &ctx);
        crate::ui_play::advanced_window(self, &ctx);
        ui_chrome::toasts(self, &ctx);
        ui_launch::show(self, &ctx);
        // 四边缩放热区画在最上层：无边框窗口的命中区只有 1 像素，靠自己补一圈。
        crate::window_bar::resize_edges(&ctx);
        self.save_settings_if_changed();
    }
}

/// 切换光线追踪 3 档开关时的确认弹窗：每次切换都会提醒用户需要重新编译受影响的着色器管线。
fn rt_confirm_modal(app: &mut App, ctx: &egui::Context) {
    let Some(target_tier) = app.rt_confirm_pending else {
        return;
    };
    let (title, body) = match target_tier {
        1 => (
            "确认切换为「完整光线追踪」？",
            "开启完整光追后，将恢复全部 31 组重度光追阴影着色器与完整 BVH 构建；画质最接近主机原版，但原生帧数会明显下降，建议 10 GB+ 显卡使用。",
        ),
        2 => (
            "确认切换为「关闭光追 · 室内补光冲高帧」？",
            "将开启 LARP_NO_RT=1 与引擎呈现层智能暗部补光（LARP_NO_RT_AMBIENT=1）：彻底卸载光追 RTGI/反射/BVH 巨大算力开销并释放约 1.5 GB 显存，原生帧率可提升 40%–80%，同时自动抬亮室内暗部防止漆黑一片，非常适合 6–8 GB 及中低配显卡畅玩！",
        ),
        _ => (
            "确认切换为「路线A（去重度光追阴影）」？",
            "路线A 会跳过 31 组最吃帧数的远景/时域光追阴影着色器，同时完整保留光追反射与全局光照（RTGI，室内明亮不发黑），适合兼顾画质与帧率。",
        ),
    };
    theme::glass_modal(ctx, "rt-confirm-modal", title, 500.0, 380.0, |ui| {
        ui.add(
            egui::Label::new(
                egui::RichText::new(body)
                    .size(tokens::BODY)
                    .color(theme::text()),
            )
            .wrap(),
        );
        ui.add_space(tokens::S);
        ui.add(
            egui::Label::new(
                egui::RichText::new(
                    "⚠ 重要提示：切换光追档位后，需要重新编译受影响的着色器管线（可立即启动无窗口两道外部预编译，或在下次进游戏时按需编译）。",
                )
                .size(tokens::CAPTION)
                .color(theme::warn()),
            )
            .wrap(),
        );
        ui.add_space(tokens::M);
        ui.horizontal_wrapped(|ui| {
            if crate::widgets::glow_button(
                ui,
                !app.is_busy(),
                "确认切换并立即预编译着色器",
                egui::vec2(220.0, 36.0),
                false,
            )
            .clicked()
            {
                app.settings.rt_tier = target_tier.min(2);
                app.settings.full_ray_tracing = app.settings.rt_tier == 1;
                app.rt_confirm_pending = None;
                app.save_settings_if_changed();
                app.start_preload_all();
            }
            ui.add_space(tokens::XS);
            if crate::widgets::secondary_button(ui, true, "仅切换开关").clicked() {
                app.settings.rt_tier = target_tier.min(2);
                app.settings.full_ray_tracing = app.settings.rt_tier == 1;
                app.rt_confirm_pending = None;
                app.save_settings_if_changed();
                app.notice = Some(format!(
                    "已切换为「{}」，建议在「着色器」页执行一次两道预编译。",
                    crate::larp_direct::rt_tier_full_label(app.settings.rt_tier)
                ));
            }
            ui.add_space(tokens::XS);
            if crate::widgets::secondary_button(ui, true, "取消").clicked() {
                app.rt_confirm_pending = None;
            }
        });
    });
}

impl App {
    /// The page, fading and sliding in when it was just switched to.
    fn show_page(&mut self, ui: &mut egui::Ui, now: f64) {
        if self.tab != self.shown_tab {
            self.shown_tab = self.tab;
            self.tab_changed_at = now;
        }
        let progress = anim::eased_progress(now, self.tab_changed_at, tokens::PAGE_TIME);
        if progress < 1.0 {
            ui.ctx().request_repaint();
            ui.set_opacity(progress);
            ui.add_space((1.0 - progress) * PAGE_SLIDE);
        }
        egui::ScrollArea::vertical()
            .id_salt(("page", self.tab as u8))
            .auto_shrink([false, false])
            .show(ui, |ui| match self.tab {
                Tab::Home => ui_home::home(self, ui),
                Tab::Advice => crate::ui_advice::advice(self, ui),
                Tab::Setup => ui_pages::setup(self, ui),
                Tab::Play => ui_pages::play(self, ui),
                Tab::Files => ui_pages::files(self, ui),
                Tab::Saves => ui_pages::saves(self, ui),
                Tab::Shaders => ui_pages::shaders(self, ui),
                Tab::Mods => crate::ui_mods::page(self, ui),
                Tab::CustomMods => crate::ui_mods::custom_mods_page(self, ui),
                Tab::Coop => crate::ui_coop::page(self, ui),
                Tab::Toolbox => crate::ui_toolbox::page(self, ui),
                Tab::Leaderboard => crate::ui_portwatch::leaderboard_page(self, ui),
                Tab::FpsTest => crate::ui_portwatch::fps_test_page(self, ui),
                Tab::Diagnostics => crate::ui_diag::page(self, ui),
            });
    }

    /// Looks at the shader cache folder now and then, for the Home page's chip.
    fn refresh_chips(&mut self, now: f64) {
        if now - self.cache_checked_at >= CACHE_CHECK_EVERY || self.cache_checked_at == 0.0 {
            self.cache_checked_at = now.max(f64::MIN_POSITIVE);
            self.cache_ready = home::cache_filled(self.cache_dir.as_deref());
        }
        // 手柄每两秒问一次 XInput（空槽位那一下要几毫秒，不能每帧问）。
        if now - self.pad_checked_at >= 2.0 || self.pad_checked_at == 0.0 {
            self.pad_checked_at = now.max(f64::MIN_POSITIVE);
            self.pad = crate::pad::connected();
        }
    }
}
