//! 启动器内置原生面板：「引擎排行榜」（PortWatch 同款）与「帧率测试」（PortWatch FPS 估算同款）。

use eframe::egui::{self, Color32, Rect, RichText, Stroke, Ui, vec2};

use crate::app::{App, Tab};
use crate::portwatch_board::{self, BuildEstimate};
use crate::{theme, tokens, ui_pages, widgets};

pub fn leaderboard_page(app: &mut App, ui: &mut Ui) {
    // 顶部双榜切换胶囊：玩家游玩时长榜（Cloudflare 免费全服榜） ↔ 引擎性能天梯榜（PortWatch）
    ui.horizontal_wrapped(|ui| {
        if widgets::pill(ui, app.player_board.tab_playtime, "玩家游玩时长榜") {
            app.player_board.tab_playtime = true;
            if app.player_board.snapshot.is_none() && !app.player_board.is_loading() {
                app.player_board.refresh_board();
            }
        }
        if widgets::pill(ui, !app.player_board.tab_playtime, "引擎性能天梯榜") {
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
        "引擎排行榜（PortWatch 实时社区天梯）",
        "实时拉取 portwatch-vi.xyz 社区实测数据（测试标准：1440p 上采样至 4K、无插帧）。本整合包基于 VODKA v0.8.1 统一内核，原生支持 N / A / I 全系显卡。",
    );

    // 顶栏操作区：筛选 + 刷新 + 打开原网页
    ui.horizontal_wrapped(|ui| {
        if widgets::pill(ui, !app.board_playable_only, "全部引擎") {
            app.board_playable_only = false;
        }
        if widgets::pill(ui, app.board_playable_only, "仅看可游玩") {
            app.board_playable_only = true;
        }
        ui.add_space(tokens::S);
        ui.label(tokens::caption("搜索："));
        ui.add(
            egui::TextEdit::singleline(&mut app.board_filter)
                .desired_width(160.0)
                .hint_text("输入引擎名，如 larp"),
        );
        ui.add_space(tokens::S);
        let loading = app.board_rx.is_some();
        if widgets::secondary_button(ui, !loading, if loading { "刷新中…" } else { "刷新榜单" }).clicked() {
            app.refresh_board();
        }
        if widgets::pill(ui, false, "浏览器打开原网页") {
            crate::app_update::open_url("https://portwatch-vi.xyz/");
        }
    });
    ui.add_space(tokens::M);

    if let Some(err) = &app.board_error {
        theme::card(ui, |ui| {
            ui.label(RichText::new(err).color(theme::bad()).size(tokens::BODY));
            ui.add_space(tokens::XS);
            ui.label(tokens::caption("提示：如网络受限，可稍后点「刷新榜单」或点击「浏览器打开原网页」。"));
        });
        ui.add_space(tokens::M);
    }

    let Some(data) = app.board.clone() else {
        theme::card(ui, |ui| {
            ui.label(tokens::muted("正在后台拉取 PortWatch 实时引擎排行榜…"));
        });
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(120));
        return;
    };

    // 概览统计条
    theme::card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!("已收录 {} 个引擎", data.entries.len()))
                    .color(theme::text())
                    .size(tokens::BODY)
                    .strong(),
            );
            ui.label(tokens::muted(" · "));
            ui.label(tokens::body(format!("累计测试者：{} 人", data.total_testers)));
            ui.label(tokens::muted(" · "));
            ui.label(tokens::body(format!("实测报告：{} 份", data.total_reports)));
            if !data.updated_text.is_empty() {
                ui.label(tokens::muted(" · "));
                let short = data.updated_text.get(..16).unwrap_or(&data.updated_text).replace('T', " ");
                ui.label(tokens::caption(format!(
                    "数据时间：{short} UTC{}",
                    if data.from_cache { "（本地缓存）" } else { "（实时）" }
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
                    badge(ui, "本整合包引擎", theme::good());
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

            // 综合评分进度条
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("综合评分 {:>4.1}", entry.score))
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
                    (Some(f), Some(lo), Some(hi)) => format!("中位帧率：{f:.1} FPS（区间 {lo:.1}–{hi:.1}）"),
                    (Some(f), _, _) => format!("中位帧率：{f:.1} FPS"),
                    _ => "中位帧率：暂无".to_owned(),
                };
                ui.label(tokens::body(fps_txt));
                if let Some(v) = entry.vram_gb {
                    ui.label(tokens::muted(" · "));
                    ui.label(tokens::caption(format!("显存：{v:.1} GB")));
                }
                if let Some(r) = entry.ram_gb {
                    ui.label(tokens::muted(" · "));
                    ui.label(tokens::caption(format!("内存：{r:.0} GB")));
                }
                if let Some(p) = entry.render_pct {
                    ui.label(tokens::muted(" · "));
                    ui.label(tokens::caption(format!("画面完成度：{p:.0}%")));
                }
                ui.label(tokens::muted(" · "));
                ui.label(tokens::caption(format!(
                    "测试者 {} 人 / {} 份报告（{} 份含佐证）",
                    entry.testers, entry.reports, entry.with_evidence
                )));
                ui.add_space(tokens::S);
                if widgets::pill(ui, false, "去测算本机帧率") {
                    app.tab = Tab::FpsTest;
                }
            });
        });
        ui.add_space(tokens::S);
    }

    if shown == 0 {
        theme::card(ui, |ui| {
            ui.label(tokens::muted("没有符合筛选条件的引擎。"));
        });
    }
    ui.add_space(64.0);
}

pub fn fps_test_page(app: &mut App, ui: &mut Ui) {
    app.poll_fps_samples();
    ui_pages::header(
        ui,
        "帧率测试（PortWatch 社区实测估算器）",
        "基于近 30 天全球玩家的真实测试样本，估算各 GTA VI 兼容层引擎在你显卡上的原生帧率（PortWatch 标准为 1440p → 4K 无插帧；使用本整合包 1080p + 超分 + 2x/4x 插帧时实际帧率通常高 1.5–3 倍）。",
    );

    let loading = app.fps_samples_rx.is_some();
    ui.horizontal_wrapped(|ui| {
        if widgets::pill(ui, !app.fps_rt_on, "关闭光追（推荐）") {
            app.fps_rt_on = false;
        }
        if widgets::pill(ui, app.fps_rt_on, "开启光追") {
            app.fps_rt_on = true;
        }
        ui.add_space(tokens::S);
        if widgets::pill(ui, app.fps_proof_only, "仅统计带截图/日志报告") {
            app.fps_proof_only = !app.fps_proof_only;
        }
        ui.add_space(tokens::S);
        if widgets::secondary_button(ui, !loading, if loading { "刷新中…" } else { "刷新样本" }).clicked() {
            app.refresh_fps_samples();
        }
        if widgets::pill(ui, false, "浏览器打开原网页") {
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
            ui.label(tokens::muted("正在后台拉取 PortWatch 社区帧率样本…"));
        });
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(120));
        return;
    };

    // 首次加载完成后自动匹配本机显卡
    if app.fps_selected_gpu.is_empty() {
        if let Some(adapter) = app.adapter_name.as_deref()
            && let Some(matched) = portwatch_board::match_gpu_in_list(adapter, &data.gpus)
        {
            app.fps_selected_gpu = matched;
        } else if let Some(first) = data.gpus.first() {
            app.fps_selected_gpu = first.clone();
        }
    }

    // 显卡选择卡片
    theme::card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::subtitle("选择测试显卡"));
            if let Some(adapter) = app.adapter_name.as_deref() {
                ui.add_space(tokens::S);
                ui.label(tokens::caption(format!("本机探测：{adapter}")));
                if let Some(matched) = portwatch_board::match_gpu_in_list(adapter, &data.gpus)
                    && app.fps_selected_gpu != matched
                    && widgets::pill(ui, false, "一键恢复本机显卡")
                {
                    app.fps_selected_gpu = matched;
                    app.fps_gpu_query.clear();
                }
            }
        });
        ui.add_space(tokens::S);

        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("筛选型号："));
            ui.add(
                egui::TextEdit::singleline(&mut app.fps_gpu_query)
                    .desired_width(180.0)
                    .hint_text("如 3070 / 4060 / 9070"),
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
                "共 {} 款显卡 / {} 个引擎 / 近 {} 天{}",
                data.gpus.len(),
                data.builds.len(),
                data.days,
                if data.from_cache { "（缓存）" } else { "（实时）" }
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
            ui.label(tokens::muted("当前筛选条件下暂无匹配样本，请尝试关闭「仅统计带截图/日志报告」或切换光追模式。"));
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
                    badge(ui, "本整合包引擎", theme::good());
                }
                if est.exact_gpu {
                    badge(ui, &format!("同卡实测 {} 份", est.sample_count), theme::accent());
                } else {
                    badge(ui, &format!("同品牌参考 {} 份", est.sample_count), theme::text_muted());
                }
                if est.vram_out_count > 0 && est.total_attempts > 0 {
                    let pct = (est.vram_out_count as f32 * 100.0 / est.total_attempts as f32).round() as u32;
                    badge(ui, &format!("显存溢出率 {pct}%"), theme::warn());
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
                    "常见区间（P10–P90）：{:.1} – {:.1} FPS",
                    est.p10_fps, est.p90_fps
                )));
                if let Some(low) = est.low_1pct {
                    ui.label(tokens::muted(" · "));
                    ui.label(tokens::caption(format!("1% Low 中位数：{low:.1} FPS")));
                }
                ui.label(tokens::muted(" · "));
                ui.label(tokens::caption(format!(
                    "开启 2x 插帧参考：约 {:.0} FPS",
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

/// 玩家游玩时长排行榜（Cloudflare Workers + D1 免费全服榜 + 自定义圆角头像与昵称名片）。
fn playtime_leaderboard_view(app: &mut App, ui: &mut Ui) {
    if app.player_board.snapshot.is_none()
        && !app.player_board.is_loading()
        && app.player_board.error.is_none()
    {
        app.player_board.refresh_board();
    }

    ui_pages::header(
        ui,
        "玩家游玩时长排行榜",
        "基于你的 Cloudflare Workers + D1 全服实时榜单。启动器仅在游戏真实运行期间累计时长，账号凭证与累计记录存在系统「文档\\JiangChe GTA VI\\data」，删除整合包更新永不丢档。",
    );

    // 1. 顶部个人名片 Bento 卡（自定义圆角头像 + 昵称编辑 + 累计时长与排名）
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
            "我的玩家名片",
            "点击更换头像（自动裁圆压缩为 64×64）或修改昵称并同步到全服榜单",
        );
        theme::bento_tile(ui, theme::BentoTint::Lavender, |ui| {
            ui.horizontal_wrapped(|ui| {
                // 圆角头像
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
                    .on_hover_text("点击更换自定义头像（PNG / JPG）")
                    .clicked()
                {
                    app.player_board.pick_avatar_async();
                }

                ui.add_space(10.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    ui.horizontal(|ui| {
                        ui.label(tokens::caption("玩家昵称："));
                        ui.add(
                            egui::TextEdit::singleline(&mut app.player_board.nickname_draft)
                                .desired_width(180.0)
                                .char_limit(24)
                                .hint_text("输入你的昵称"),
                        );
                        let syncing = app.player_board.is_syncing();
                        if widgets::secondary_button(
                            ui,
                            !syncing,
                            if syncing { "同步中…" } else { "保存并上榜" },
                        )
                        .clicked()
                        {
                            app.player_board.save_nickname_and_sync(&gpu_name);
                        }
                        if widgets::pill(ui, false, "更换头像") {
                            app.player_board.pick_avatar_async();
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "累计游玩：{}",
                                crate::player_board::format_playtime(my_secs)
                            ))
                            .size(tokens::BODY)
                            .strong()
                            .color(theme::text()),
                        );
                        ui.label(tokens::muted(" · "));
                        if let Some(r) = my_rank {
                            badge(ui, &format!("全服第 #{r} 名"), theme::accent());
                        } else {
                            badge(ui, "本机已开启自动计时", theme::good());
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

    // 2. 全服游玩时长榜单 Bento 卡片（参考图 Friends Score 风格）
    theme::card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                widgets::bento_header(
                    ui,
                    "全服时长天梯 Top 100",
                    "与江彻玩家实时比拼洛圣都 / 罪恶都市探索时长",
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let loading = app.player_board.is_loading();
                if widgets::secondary_button(
                    ui,
                    !loading,
                    if loading { "刷新中…" } else { "刷新榜单" },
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
            ui.label(tokens::muted("正在拉取全服玩家游玩时长榜单…"));
            return;
        };

        if snap.players.is_empty() {
            ui.label(tokens::muted(
                "榜单目前还没有玩家记录——点击上方「保存并上榜」成为全服第 #1 名！",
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
                                badge(ui, "我", theme::accent());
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
