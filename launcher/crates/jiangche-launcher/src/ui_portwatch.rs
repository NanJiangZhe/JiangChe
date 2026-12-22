//! Built-in native panels: Engine Leaderboard (PortWatch) and FPS Benchmark Estimator.

use eframe::egui::{self, Color32, Rect, RichText, Stroke, Ui, vec2};

use crate::app::{App, Tab};
use crate::portwatch_board::{self, BuildEstimate};
use crate::{theme, tokens, ui_pages, widgets};

pub fn leaderboard_page(app: &mut App, ui: &mut Ui) {
    // Top switcher: Player Playtime Leaderboard (Cloudflare Workers + D1) <-> Engine Performance Leaderboard (PortWatch)
    ui.horizontal_wrapped(|ui| {
        if widgets::pill(ui, app.player_board.tab_playtime, "Playtime Leaderboard") {
            app.player_board.tab_playtime = true;
            if app.player_board.snapshot.is_none() && !app.player_board.is_loading() {
                app.player_board.refresh_board();
            }
        }
        if widgets::pill(ui, !app.player_board.tab_playtime, "Engine Leaderboard") {
            app.player_board.tab_playtime = false;
        }
    });
    ui.add_space(tokens::M);

    if app.player_board.tab_playtime {
        playtime_leaderboard_view(app, ui);
        return;
    }

    app.poll_board();
    ui_pages::header(
        ui,
        "Engine Leaderboard (PortWatch Live Community Ladder)",
        "Live data from portwatch-vi.xyz (1440p upscaled to 4K, no frame generation). This build uses the VODKA v0.9.0 core with native N/A/I GPU support.",
    );

    // Toolbar: filters + refresh + open website
    ui.horizontal_wrapped(|ui| {
        if widgets::pill(ui, !app.board_playable_only, "All Engines") {
            app.board_playable_only = false;
        }
        if widgets::pill(ui, app.board_playable_only, "Playable Only") {
            app.board_playable_only = true;
        }
        ui.add_space(tokens::S);
        ui.label(tokens::caption("Search: "));
        ui.add(
            egui::TextEdit::singleline(&mut app.board_filter)
                .desired_width(160.0)
                .hint_text("e.g. larp"),
        );
        ui.add_space(tokens::S);
        let loading = app.board_rx.is_some();
        if widgets::secondary_button(ui, !loading, if loading { "Refreshing..." } else { "Refresh" }).clicked() {
            app.refresh_board();
        }
        if widgets::pill(ui, false, "Open Website") {
            crate::app_update::open_url("https://portwatch-vi.xyz/");
        }
    });
    ui.add_space(tokens::M);

    if let Some(err) = &app.board_error {
        theme::card(ui, |ui| {
            ui.label(RichText::new(err).color(theme::bad()).size(tokens::BODY));
            ui.add_space(tokens::XS);
            ui.label(tokens::caption("Tip: if the network is restricted, retry Refresh later or click Open Website."));
        });
        ui.add_space(tokens::M);
    }

    let Some(data) = app.board.clone() else {
        theme::card(ui, |ui| {
            ui.label(tokens::muted("Fetching live PortWatch engine leaderboard in the background..."));
        });
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(120));
        return;
    };

    // Summary stats bar
    theme::card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!("{} engines listed", data.entries.len()))
                    .color(theme::text())
                    .size(tokens::BODY)
                    .strong(),
            );
            ui.label(tokens::muted(" · "));
            ui.label(tokens::body(format!("Testers: {}", data.total_testers)));
            ui.label(tokens::muted(" · "));
            ui.label(tokens::body(format!("Reports: {}", data.total_reports)));
            if !data.updated_text.is_empty() {
                ui.label(tokens::muted(" · "));
                let short = data.updated_text.get(..16).unwrap_or(&data.updated_text).replace('T', " ");
                ui.label(tokens::caption(format!(
                    "Updated: {short} UTC{}",
                    if data.from_cache { " (cached)" } else { " (live)" }
                )));
            }
        });
    });
    ui.add_space(tokens::M);

    let filter = app.board_filter.trim().to_ascii_lowercase();
    let mut shown = 0usize;
    for (idx, entry) in data.entries.iter().enumerate() {
        if app.board_playable_only && !entry.playable {
            continue;
        }
        if !filter.is_empty()
            && !entry.name.to_ascii_lowercase().contains(&filter)
            && !entry.id.to_ascii_lowercase().contains(&filter)
            && !entry
                .repo
                .as_deref()
                .unwrap_or("")
                .to_ascii_lowercase()
                .contains(&filter)
        {
            continue;
        }
        shown += 1;
        let rank = idx + 1;
        let ours = portwatch_board::is_our_engine(&entry.id, &entry.name);

        theme::card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                let rank_color = match rank {
                    1 => Color32::from_rgb(255, 209, 102),
                    2 => Color32::from_rgb(203, 213, 225),
                    3 => Color32::from_rgb(224, 159, 105),
                    _ => theme::text_muted(),
                };
                ui.label(
                    RichText::new(format!("#{rank}"))
                        .color(rank_color)
                        .size(tokens::SUBTITLE)
                        .strong(),
                );
                ui.add_space(tokens::XS);
                ui.label(
                    RichText::new(&entry.name)
                        .color(if ours { theme::good() } else { theme::text() })
                        .size(tokens::SUBTITLE)
                        .strong(),
                );
                if ours {
                    badge(ui, "This Launcher's Engine", theme::good());
                }
                badge(
                    ui,
                    portwatch_board::reached_cn(&entry.reached),
                    if entry.playable { theme::accent() } else { theme::text_muted() },
                );
                if let Some(repo) = &entry.repo {
                    ui.label(tokens::caption(repo));
                }
            });

            ui.add_space(tokens::XS);

            // Overall score bar
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("Score {:>4.1}", entry.score))
                        .color(theme::text())
                        .size(tokens::BODY)
                        .strong(),
                );
                ui.add_space(tokens::S);
                let bar_w = (ui.available_width() - 16.0).clamp(120.0, 320.0);
                let (rect, _) = ui.allocate_exact_size(vec2(bar_w, 8.0), egui::Sense::hover());
                ui.painter().rect_filled(rect, 4.0, theme::track_bg());
                let frac = (entry.score / 100.0).clamp(0.0, 1.0);
                let fill = egui::Rect::from_min_size(rect.min, vec2(rect.width() * frac, rect.height()));
                ui.painter().rect_filled(
                    fill,
                    4.0,
                    if ours { theme::good() } else { theme::accent() },
                );
            });

            ui.add_space(tokens::XS);

            ui.horizontal_wrapped(|ui| {
                let fps_txt = match (entry.fps, entry.fps_low, entry.fps_high) {
                    (Some(f), Some(lo), Some(hi)) => format!("Median FPS: {f:.1} ({lo:.1}-{hi:.1})"),
                    (Some(f), _, _) => format!("Median FPS: {f:.1}"),
                    _ => "Median FPS: N/A".to_owned(),
                };
                ui.label(tokens::body(fps_txt));
                if let Some(v) = entry.vram_gb {
                    ui.label(tokens::muted(" · "));
                    ui.label(tokens::caption(format!("VRAM: {v:.1} GB")));
                }
                if let Some(r) = entry.ram_gb {
                    ui.label(tokens::muted(" · "));
                    ui.label(tokens::caption(format!("RAM: {r:.0} GB")));
                }
                if let Some(p) = entry.render_pct {
                    ui.label(tokens::muted(" · "));
                    ui.label(tokens::caption(format!("Render: {p:.0}%")));
                }
                ui.label(tokens::muted(" · "));
                ui.label(tokens::caption(format!(
                    "{} testers / {} reports ({} verified)",
                    entry.testers, entry.reports, entry.with_evidence
                )));
                ui.add_space(tokens::S);
                if widgets::pill(ui, false, "Estimate My FPS") {
                    app.tab = Tab::FpsTest;
                }
            });
        });
        ui.add_space(tokens::S);
    }

    if shown == 0 {
        theme::card(ui, |ui| {
            ui.label(tokens::muted("No engines match your filter."));
        });
    }
    ui.add_space(64.0);
}

pub fn fps_test_page(app: &mut App, ui: &mut Ui) {
    app.poll_fps_samples();
    ui_pages::header(
        ui,
        "FPS Benchmark (PortWatch Community Estimator)",
        "Estimates native FPS on your GPU using community reports from the past 30 days (PortWatch baseline is 1440p -> 4K without FG; 1080p + upscaling + 2x/4x FG typically yields 1.5-3x more).",
    );

    let loading = app.fps_samples_rx.is_some();
    ui.horizontal_wrapped(|ui| {
        if widgets::pill(ui, !app.fps_rt_on, "Ray Tracing Off (Rec)") {
            app.fps_rt_on = false;
        }
        if widgets::pill(ui, app.fps_rt_on, "Ray Tracing On") {
            app.fps_rt_on = true;
        }
        ui.add_space(tokens::S);
        if widgets::pill(ui, app.fps_proof_only, "Verified Proof Only") {
            app.fps_proof_only = !app.fps_proof_only;
        }
        ui.add_space(tokens::S);
        if widgets::secondary_button(ui, !loading, if loading { "Refreshing..." } else { "Refresh Samples" }).clicked() {
            app.refresh_fps_samples();
        }
        if widgets::pill(ui, false, "Open Website") {
            crate::app_update::open_url("https://portwatch-vi.xyz/fps/");
        }
    });
    ui.add_space(tokens::M);

    if let Some(err) = &app.fps_samples_error {
        theme::card(ui, |ui| {
            ui.label(RichText::new(err).color(theme::bad()).size(tokens::BODY));
        });
        ui.add_space(tokens::M);
    }

    let Some(data) = app.fps_samples.clone() else {
        theme::card(ui, |ui| {
            ui.label(tokens::muted("Fetching PortWatch community FPS samples in the background..."));
        });
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(120));
        return;
    };

    // Auto-select the local GPU after initial load
    if app.fps_selected_gpu.is_empty() {
        if let Some(adapter) = app.adapter_name.as_deref()
            && let Some(matched) = portwatch_board::match_gpu_in_list(adapter, &data.gpus)
        {
            app.fps_selected_gpu = matched;
        } else if let Some(first) = data.gpus.first() {
            app.fps_selected_gpu = first.clone();
        }
    }

    // GPU selector card
    theme::card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::subtitle("Select GPU"));
            if let Some(adapter) = app.adapter_name.as_deref() {
                ui.add_space(tokens::S);
                ui.label(tokens::caption(format!("Detected: {adapter}")));
                if let Some(matched) = portwatch_board::match_gpu_in_list(adapter, &data.gpus)
                    && app.fps_selected_gpu != matched
                    && widgets::pill(ui, false, "Use My GPU")
                {
                    app.fps_selected_gpu = matched;
                    app.fps_gpu_query.clear();
                }
            }
        });
        ui.add_space(tokens::S);

        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("Filter model: "));
            ui.add(
                egui::TextEdit::singleline(&mut app.fps_gpu_query)
                    .desired_width(180.0)
                    .hint_text("e.g. 3070 / 4060 / 9070"),
            );
            ui.add_space(tokens::S);
            egui::ComboBox::from_id_salt("fps_gpu_combo")
                .width(240.0)
                .selected_text(&app.fps_selected_gpu)
                .show_ui(ui, |ui| {
                    let q = app.fps_gpu_query.trim().to_ascii_lowercase();
                    for gpu in &data.gpus {
                        if !q.is_empty() && !gpu.to_ascii_lowercase().contains(&q) {
                            continue;
                        }
                        ui.selectable_value(&mut app.fps_selected_gpu, gpu.clone(), gpu);
                    }
                });
            ui.add_space(tokens::S);
            ui.label(tokens::caption(format!(
                "{} GPUs / {} engines / {} days{}",
                data.gpus.len(),
                data.builds.len(),
                data.days,
                if data.from_cache { " (cached)" } else { " (live)" }
            )));
        });
    });
    ui.add_space(tokens::M);

    let estimates: Vec<BuildEstimate> = portwatch_board::estimate_all(
        &data,
        &app.fps_selected_gpu,
        app.fps_rt_on,
        app.fps_proof_only,
    );

    if estimates.is_empty() {
        theme::card(ui, |ui| {
            ui.label(tokens::muted("No matching samples for this filter. Try disabling \"Verified Proof Only\" or toggling ray tracing."));
        });
        return;
    }

    let max_fps = estimates
        .iter()
        .map(|e| e.median_fps)
        .fold(1.0_f32, f32::max);

    for est in &estimates {
        let ours = portwatch_board::is_our_engine(&est.id, &est.name);
        theme::card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(&est.name)
                        .color(if ours { theme::good() } else { theme::text() })
                        .size(tokens::SUBTITLE)
                        .strong(),
                );
                if ours {
                    badge(ui, "This Launcher's Engine", theme::good());
                }
                if est.exact_gpu {
                    badge(ui, &format!("Exact GPU ({})", est.sample_count), theme::accent());
                } else {
                    badge(ui, &format!("Same Brand Ref ({})", est.sample_count), theme::text_muted());
                }
                if est.vram_out_count > 0 && est.total_attempts > 0 {
                    let pct = (est.vram_out_count as f32 * 100.0 / est.total_attempts as f32).round() as u32;
                    badge(ui, &format!("OOM Rate {pct}%"), theme::warn());
                }
            });

            ui.add_space(tokens::XS);

            ui.horizontal(|ui| {
                let fps_color = if est.median_fps >= 30.0 {
                    theme::good()
                } else if est.median_fps >= 20.0 {
                    theme::accent()
                } else {
                    theme::warn()
                };
                ui.label(
                    RichText::new(format!("{:.1} FPS", est.median_fps))
                        .color(fps_color)
                        .size(tokens::SUBTITLE + 2.0)
                        .strong(),
                );
                ui.add_space(tokens::S);
                let bar_w = (ui.available_width() - 16.0).clamp(100.0, 280.0);
                let (rect, _) = ui.allocate_exact_size(vec2(bar_w, 8.0), egui::Sense::hover());
                ui.painter().rect_filled(rect, 4.0, theme::track_bg());
                let frac = (est.median_fps / max_fps).clamp(0.05, 1.0);
                let fill = egui::Rect::from_min_size(rect.min, vec2(rect.width() * frac, rect.height()));
                ui.painter().rect_filled(fill, 4.0, fps_color);
            });

            ui.add_space(tokens::XS);
            ui.horizontal_wrapped(|ui| {
                ui.label(tokens::caption(format!(
                    "Range (P10-P90): {:.1} - {:.1} FPS",
                    est.p10_fps, est.p90_fps
                )));
                if let Some(low) = est.low_1pct {
                    ui.label(tokens::muted(" · "));
                    ui.label(tokens::caption(format!("1% Low Median: {low:.1} FPS")));
                }
                ui.label(tokens::muted(" · "));
                ui.label(tokens::caption(format!(
                    "Est. w/ 2x FG: ~{:.0} FPS",
                    est.median_fps * 1.85
                )));
            });
        });
        ui.add_space(tokens::S);
    }

    ui.add_space(64.0);
}

fn badge(ui: &mut Ui, text: &str, color: Color32) {
    widgets::soft_badge(ui, text, color);
}

/// Player playtime leaderboard (Cloudflare Workers + D1, custom rounded avatar & nickname).
fn playtime_leaderboard_view(app: &mut App, ui: &mut Ui) {
    if app.player_board.snapshot.is_none()
        && !app.player_board.is_loading()
        && app.player_board.error.is_none()
    {
        app.player_board.refresh_board();
    }

    ui_pages::header(
        ui,
        "Playtime Leaderboard",
        "Powered by Cloudflare Workers + D1. Time only accrues while the game is actually running; profile data is stored in Documents\\JiangChe GTA VI\\data.",
    );

    // 1. Personal profile card (custom rounded avatar + nickname + total playtime & rank)
    let my_id = app.player_board.profile.player_id.clone();
    let my_b64 = app.player_board.profile.avatar_b64.clone();
    let my_secs = app.player_board.profile.total_seconds;
    let my_rank = app.player_board.my_rank;
    let gpu_name = app.hw_report.gpu_name.clone();
    let my_tex = app
        .player_board
        .avatar_texture(ui.ctx(), &my_id, &my_b64)
        .or_else(|| crate::icon::texture(ui.ctx()));

    theme::card(ui, |ui| {
        widgets::bento_header(
            ui,
            "My Player Card",
            "Click your avatar to replace it (auto-cropped to 64x64) or update your nickname to sync globally",
        );
        theme::bento_tile(ui, theme::BentoTint::Lavender, |ui| {
            ui.horizontal_wrapped(|ui| {
                // Rounded avatar
                let (av_rect, av_resp) =
                    ui.allocate_exact_size(vec2(56.0, 56.0), egui::Sense::click());
                if let Some(tex) = &my_tex {
                    egui::Image::new(tex)
                        .corner_radius(egui::CornerRadius::same(16))
                        .paint_at(ui, av_rect);
                } else {
                    ui.painter().rect_filled(
                        av_rect,
                        egui::CornerRadius::same(16),
                        theme::brand(),
                    );
                }
                ui.painter().rect_stroke(
                    av_rect,
                    egui::CornerRadius::same(16),
                    theme::stroke_soft(),
                    egui::StrokeKind::Inside,
                );
                if av_resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text("Click to choose a custom avatar (PNG / JPG)")
                    .clicked()
                {
                    app.player_board.pick_avatar_async();
                }

                ui.add_space(10.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    ui.horizontal(|ui| {
                        ui.label(tokens::caption("Nickname: "));
                        ui.add(
                            egui::TextEdit::singleline(&mut app.player_board.nickname_draft)
                                .desired_width(180.0)
                                .char_limit(24)
                                .hint_text("Enter nickname"),
                        );
                        let syncing = app.player_board.is_syncing();
                        if widgets::secondary_button(
                            ui,
                            !syncing,
                            if syncing { "Syncing..." } else { "Save & Submit" },
                        )
                        .clicked()
                        {
                            app.player_board.save_nickname_and_sync(&gpu_name);
                        }
                        if widgets::pill(ui, false, "Change Avatar") {
                            app.player_board.pick_avatar_async();
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "Total Playtime: {}",
                                crate::player_board::format_playtime(my_secs)
                            ))
                            .size(tokens::BODY)
                            .strong()
                            .color(theme::text()),
                        );
                        ui.label(tokens::muted(" · "));
                        if let Some(r) = my_rank {
                            badge(ui, &format!("Global Rank #{r}"), theme::accent());
                        } else {
                            badge(ui, "Local timer active", theme::good());
                        }
                        if let Some(msg) = &app.player_board.status_msg {
                            ui.label(tokens::caption(msg));
                        }
                    });
                });
            });
        });
    });
    ui.add_space(tokens::M);

    // 2. Global Top 100 playtime leaderboard card
    theme::card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                widgets::bento_header(
                    ui,
                    "Global Playtime Top 100",
                    "Compare exploration time across the JiangChe community",
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let loading = app.player_board.is_loading();
                if widgets::secondary_button(
                    ui,
                    !loading,
                    if loading { "Refreshing..." } else { "Refresh" },
                )
                .clicked()
                {
                    app.player_board.refresh_board();
                }
            });
        });

        if let Some(err) = &app.player_board.error {
            ui.label(RichText::new(err).color(theme::warn()).size(tokens::CAPTION));
            ui.add_space(tokens::S);
        }

        let Some(snap) = app.player_board.snapshot.clone() else {
            ui.label(tokens::muted("Loading global playtime leaderboard..."));
            return;
        };

        if snap.players.is_empty() {
            ui.label(tokens::muted(
                "No entries yet - click \"Save & Submit\" above to claim #1!",
            ));
            return;
        }

        let max_secs = snap
            .players
            .first()
            .map(|p| p.total_seconds.max(60))
            .unwrap_or(60) as f32;

        for row in &snap.players {
            let is_me = row.player_id == my_id;
            let row_tex = app
                .player_board
                .avatar_texture(ui.ctx(), &row.player_id, &row.avatar_b64)
                .or_else(|| crate::icon::texture(ui.ctx()));

            let rank_col = match row.rank {
                1 => Color32::from_rgb(245, 180, 48),
                2 => Color32::from_rgb(156, 172, 196),
                3 => Color32::from_rgb(212, 134, 78),
                _ => theme::text_muted(),
            };
            let tint = if is_me {
                theme::BentoTint::Sky
            } else {
                theme::BentoTint::Neutral
            };
            theme::bento_tile(ui, tint, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    ui.allocate_ui_with_layout(
                        vec2(38.0, 36.0),
                        egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                        |ui| {
                            ui.label(
                                RichText::new(format!("#{}", row.rank))
                                    .size(if row.rank <= 3 { 16.0 } else { 14.0 })
                                    .strong()
                                    .color(rank_col),
                            );
                        },
                    );
                    let (av_rect, _) =
                        ui.allocate_exact_size(vec2(38.0, 38.0), egui::Sense::hover());
                    if let Some(tex) = &row_tex {
                        egui::Image::new(tex)
                            .corner_radius(egui::CornerRadius::same(12))
                            .paint_at(ui, av_rect);
                    } else {
                        ui.painter().rect_filled(
                            av_rect,
                            egui::CornerRadius::same(12),
                            theme::brand(),
                        );
                    }
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(&row.nickname)
                                    .size(14.5)
                                    .strong()
                                    .color(theme::text()),
                            );
                            if is_me {
                                badge(ui, "You", theme::accent());
                            }
                        });
                        if !row.gpu_name.is_empty() {
                            ui.label(
                                RichText::new(&row.gpu_name)
                                    .size(11.5)
                                    .color(theme::text_muted()),
                            );
                        }
                        let frac = (row.total_seconds as f32 / max_secs).clamp(0.04, 1.0);
                        let (bar_rect, _) =
                            ui.allocate_exact_size(vec2(180.0, 5.0), egui::Sense::hover());
                        ui.painter().rect_filled(
                            bar_rect,
                            egui::CornerRadius::same(3),
                            theme::track_bg(),
                        );
                        ui.painter().rect_filled(
                            Rect::from_min_size(
                                bar_rect.min,
                                vec2(bar_rect.width() * frac, bar_rect.height()),
                            ),
                            egui::CornerRadius::same(3),
                            if is_me { theme::brand() } else { theme::accent() },
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(crate::player_board::format_playtime_short(
                                row.total_seconds,
                            ))
                            .size(16.5)
                            .strong()
                            .color(theme::text()),
                        );
                    });
                });
            });
            ui.add_space(4.0);
        }
    });
    ui.add_space(64.0);
}
