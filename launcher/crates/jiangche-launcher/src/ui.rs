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
    /// First-frame clear color matching the active light/dark theme to avoid borderless flash.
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
        // Track leaderboard playtime inside logic() so time keeps accumulating while minimized during gameplay.
        let gpu_label = self.hw_report.gpu_name.clone();
        self.player_board
            .tick_playtime(self.game_pid.is_some(), &gpu_label);
        if let Some(msg) = self.player_board.poll(&gpu_label) {
            self.notice = Some(msg);
        }
        // `--launch`: wait until the window has appeared and laid out before launching.
        if self.auto_launch && self.clock.elapsed().as_secs_f32() > 1.2 {
            self.auto_launch = false;
            self.start(false);
        }
        // Apply borderless window rounding and centering once.
        crate::window_bar::prepare(ctx, frame);
        if std::mem::take(&mut self.close_requested) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        // Minimize, lower priority, and release video textures once when the game starts.
        if self.settings.minimize_on_launch && self.game_pid.is_some() && !self.minimized {
            self.minimized = true;
            self.hero_clip.release_texture();
            self.splash_clip.release_texture();
            set_launcher_idle_priority(true);
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
        // Restore, focus, and reset normal priority when the game exits.
        if std::mem::take(&mut self.restore_requested) {
            set_launcher_idle_priority(false);
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        // Poll slowly (1.5 s) while minimized during gameplay to yield CPU/GPU to the game;
        // keep 200 ms responsiveness for other background tasks and update checks.
        if self.minimized && self.game_pid.is_some() {
            ctx.request_repaint_after(GAME_IDLE_REPAINT);
        } else if self.is_busy() || self.update.busy() {
            ctx.request_repaint_after(BUSY_REPAINT);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // Skip full egui layout and painting while minimized during gameplay (zero GPU load).
        if self.minimized
            && self.game_pid.is_some()
            && ctx.input(|i| i.viewport().minimized.unwrap_or(true))
        {
            return;
        }
        // Show release notes window above pages without blocking interaction.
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
        // Unified Apple Tahoe top nav + window bar (merged to avoid double headers).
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
        // Show compact secondary segmented tabs off the home screen so all 13 pages stay one click away.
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
        // Launch settings right-side drawer (no longer a nav tab).
        // Intentionally avoids `show_animated_inside` because first-open width can be missing and prevent the drawer from appearing.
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
        // Resize hit zones on the topmost layer (borderless window only gives 1 px natively).
        crate::window_bar::resize_edges(&ctx);
        self.save_settings_if_changed();
    }
}

/// Confirmation modal for switching between the 3 ray tracing tiers (reminds users to recompile affected shaders).
fn rt_confirm_modal(app: &mut App, ctx: &egui::Context) {
    let Some(target_tier) = app.rt_confirm_pending else {
        return;
    };
    let (title, body) = match target_tier {
        1 => (
            "Switch to Full Ray Tracing?",
            "Restores all 31 heavy RT shadow shaders and full BVH builds. Closest to console fidelity, with noticeably lower native FPS. Recommended for 10 GB+ GPUs.",
        ),
        2 => (
            "Switch to RT Off + Indoor Fill Light?",
            "Enables LARP_NO_RT=1 and smart dark-area fill lighting (LARP_NO_RT_AMBIENT=1): removes heavy RTGI/reflection/BVH costs and frees ~1.5 GB VRAM, boosting native FPS by 40%-80% while keeping interiors bright. Great for 6-8 GB and mid-range GPUs.",
        ),
        _ => (
            "Switch to Path A (No Heavy RT Shadows)?",
            "Path A skips the 31 heaviest distant/temporal RT shadow shaders while keeping RT reflections and RTGI (interiors remain bright). Best balance of visuals and FPS.",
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
                    "Note: Switching RT tier requires recompiling affected shader pipelines (run the two-pass precompile now, or compile on demand on next launch).",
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
                "Switch & Precompile Shaders",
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
            if crate::widgets::secondary_button(ui, true, "Switch Only").clicked() {
                app.settings.rt_tier = target_tier.min(2);
                app.settings.full_ray_tracing = app.settings.rt_tier == 1;
                app.rt_confirm_pending = None;
                app.save_settings_if_changed();
                app.notice = Some(format!(
                    "Switched to \"{}\". Consider running the two-pass precompile on the Shaders tab.",
                    crate::larp_direct::rt_tier_full_label(app.settings.rt_tier)
                ));
            }
            ui.add_space(tokens::XS);
            if crate::widgets::secondary_button(ui, true, "Cancel").clicked() {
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
        // Poll XInput every 2 seconds (empty slots cost a few ms, avoid per-frame polling).
        if now - self.pad_checked_at >= 2.0 || self.pad_checked_at == 0.0 {
            self.pad_checked_at = now.max(f64::MIN_POSITIVE);
            self.pad = crate::pad::connected();
        }
    }
}
