//! 「画质建议」页（宽屏重构版）：
//! - 顶部双列看板：综合评分 + 显卡/CPU/内存可视化瓶颈条 | 本机配置 + 实时系统体检 + 社区实测；
//! - 四套一键场景方案（均衡推荐 / 极致流畅 / 清晰画质 / 旗舰拍照），小白按需求直接点；
//! - 四大清爽子分页（逐项推荐详解 / 系统与 BIOS 提帧清单 / 各档显卡速查 / 画面与帧率排错速查），
//!   彻底告别拥挤窄表格与一页堆太长的问题。

use eframe::egui::{self, Color32, CornerRadius, Rect, RichText, Stroke, Ui, vec2};

use crate::advice::{self, Advice, Machine, Row};
use crate::app::{App, Tab};
use crate::options::{Console, DlssPreset, FpsCap, FrameGen, Resolution, ShadowQuality, Sharpen, TextureDetail};
use crate::toolbox::{self, Checks};
use crate::{theme, tokens, ui_pages, widgets};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum AdviceTab {
    #[default]
    Details,
    SystemGuide,
    TierGuide,
    Troubleshoot,
}

impl AdviceTab {
    const ALL: [AdviceTab; 4] = [
        AdviceTab::Details,
        AdviceTab::SystemGuide,
        AdviceTab::TierGuide,
        AdviceTab::Troubleshoot,
    ];

    fn label(self) -> &'static str {
        match self {
            AdviceTab::Details => "逐项推荐详解",
            AdviceTab::SystemGuide => "系统与 BIOS 提帧清单",
            AdviceTab::TierGuide => "各档显卡推荐速查",
            AdviceTab::Troubleshoot => "画面与帧率排错速查",
        }
    }

    fn subtitle(self) -> &'static str {
        match self {
            AdviceTab::Details => {
                "把本机推荐配置拆成「画质清晰度」「流畅与显存」「默认优化与实验风险」三块讲透，不再挤在一张窄表里。"
            }
            AdviceTab::SystemGuide => {
                "比改画质更关键的硬件/系统级优化：Resizable BAR、HAGS、虚拟内存、电源计划、SSD 与后台清理。"
            }
            AdviceTab::TierGuide => {
                "按显卡显存（8 GB / 12 GB / 16 GB / 24 GB+ / A卡与I卡）横向对照参考档位、预期帧数与避坑点。"
            }
            AdviceTab::Troubleshoot => {
                "遇到画面糊、掉帧、发白闪退、阴影方块、黑边或修改器不弹出？按症状直接找对应开关。"
            }
        }
    }
}

pub fn advice(app: &mut App, ui: &mut egui::Ui) {
    // 社区数据与系统自检均走后台异步缓存，避免切到「画质建议」页时阻塞 UI 主线程。
    app.poll_portwatch();
    app.ensure_toolbox_async();
    let checks = app.toolbox.clone().unwrap_or_default();

    let machine = Machine::new(
        app.specs.clone(),
        app.adapter_name.as_deref(),
        app.vram_bytes,
    );
    let advice = advice::advise_with(&machine, app.portwatch.as_ref());

    ui_pages::header(
        ui,
        "画质建议",
        "全面检测本机 6 项核心硬件，按 v10 引擎纸面性能曲线推断预期帧率，并一键套用为本机量身定制的推荐配置。",
    );

    let wide = ui.available_width() >= 860.0;

    // 1. 顶部双列看板（零重复）：左列评分 + v10 纸面帧率推断 + 一键专属推荐，右列 6 项硬件检测 + 系统快速体检。
    if wide {
        ui.columns(2, |cols| {
            score_card(app, &mut cols[0], &advice);
            cols[0].add_space(tokens::M);
            if advice.community.is_some() {
                community_card(app, &mut cols[0], &advice);
            }

            hardware_and_checks_card(app, &mut cols[1], &machine, &checks);
        });
    } else {
        score_card(app, ui, &advice);
        ui.add_space(tokens::M);
        hardware_and_checks_card(app, ui, &machine, &checks);
        if advice.community.is_some() {
            ui.add_space(tokens::M);
            community_card(app, ui, &advice);
        }
    }

    ui.add_space(tokens::L);

    // 2. 四套一键场景预设（宽松卡片，不挤成一排按钮）。
    preset_scenarios(app, ui, &machine, &advice, wide);

    ui.add_space(tokens::L);

    // 3. 四大内容子分页：信息量大但每一屏都很清爽。
    let tab_id = egui::Id::new("advice_active_subtab");
    let mut active_tab: AdviceTab = ui
        .ctx()
        .data(|d| d.get_temp::<AdviceTab>(tab_id))
        .unwrap_or_default();

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(tokens::S, tokens::S);
        let seg_items: Vec<(AdviceTab, &str)> =
            AdviceTab::ALL.iter().map(|&t| (t, t.label())).collect();
        if let Some(picked) = widgets::segmented_tabs(ui, &seg_items, active_tab) {
            active_tab = picked;
        }
        ui.add_space(tokens::S);
        if widgets::secondary_button(ui, true, "在线测帧率 ↗").clicked() {
            crate::app_update::open_url("https://portwatch-vi.xyz/fps/");
        }
        if widgets::secondary_button(ui, true, "帧率排行榜 ↗").clicked() {
            crate::app_update::open_url("https://portwatch-vi.xyz/");
        }
        if widgets::secondary_button(ui, true, "去「启动设置」→").clicked() {
            app.settings_open = false;
            app.tab = Tab::Play;
        }
    });
    let prev_id = egui::Id::new("advice_prev_subtab");
    let anim_id = egui::Id::new("advice_subtab_anim_at");
    let now = ui.input(|i| i.time);
    let prev_tab: AdviceTab = ui.ctx().data(|d| d.get_temp(prev_id)).unwrap_or(active_tab);
    if prev_tab != active_tab {
        ui.ctx().data_mut(|d| {
            d.insert_temp(prev_id, active_tab);
            d.insert_temp(anim_id, now);
        });
    }
    let started: f64 = ui.ctx().data(|d| d.get_temp(anim_id)).unwrap_or(0.0);
    let progress = crate::anim::eased_progress(now, started, 0.20);
    if progress < 1.0 {
        ui.ctx().request_repaint();
        ui.set_opacity(progress);
        ui.add_space((1.0 - progress) * 8.0);
    }
    ui.ctx().data_mut(|d| d.insert_temp(tab_id, active_tab));

    ui.add_space(tokens::XS);
    ui.label(
        RichText::new(active_tab.subtitle())
            .size(tokens::CAPTION)
            .color(theme::text_muted()),
    );
    ui.add_space(tokens::M);

    match active_tab {
        AdviceTab::Details => details_section(ui, &advice, wide),
        AdviceTab::SystemGuide => system_guide_section(app, ui, &machine, &checks, wide),
        AdviceTab::TierGuide => tier_guide_section(ui, &machine, wide),
        AdviceTab::Troubleshoot => troubleshoot_section(app, ui, wide),
    }
}

// ---------------------------------------------------------------------------
// 通用小组件
// ---------------------------------------------------------------------------

fn badge(ui: &mut Ui, text: &str, color: Color32) {
    widgets::soft_badge(ui, text, color);
}

fn progress_bar(ui: &mut Ui, fraction: f32, color: Color32) {
    let w = ui.available_width().max(80.0);
    let (rect, _) = ui.allocate_exact_size(vec2(w, 8.0), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(4), theme::track_bg());
    let fill_w = (w * fraction.clamp(0.0, 1.0)).max(if fraction > 0.0 { 6.0 } else { 0.0 });
    let fill_rect = Rect::from_min_size(rect.min, vec2(fill_w, rect.height()));
    p.rect_filled(fill_rect, CornerRadius::same(4), color);
}

fn hairline(ui: &mut Ui) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, 1.0), egui::Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(1), theme::divider());
}

fn status_row(ui: &mut Ui, ok: bool, warn_only: bool, label: &str, detail: &str) {
    let color = if ok {
        theme::good()
    } else if warn_only {
        theme::warn()
    } else {
        theme::bad()
    };
    let mark = if ok { "✓" } else { "!" };
    ui.horizontal_wrapped(|ui| {
        badge(ui, mark, color);
        ui.label(tokens::body(label).strong());
        ui.label(RichText::new(detail).size(tokens::CAPTION).color(if ok {
            theme::text_muted()
        } else {
            color
        }));
    });
}

// ---------------------------------------------------------------------------
// 1. 顶部看板卡片
// ---------------------------------------------------------------------------

fn score_card(app: &mut App, ui: &mut Ui, advice: &Advice) {
    theme::card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::subtitle("本机性能短板评估"));
            ui.add_space(tokens::XS);
            badge(ui, advice.tier, theme::accent());
        });
        ui.add_space(tokens::M);
        ui.horizontal(|ui| {
            let score_color = match advice.score {
                80..=100 => theme::good(),
                55..=79 => theme::accent(),
                35..=54 => theme::warn(),
                _ => theme::bad(),
            };
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(
                    RichText::new(format!("{}", advice.score))
                        .size(54.0)
                        .strong()
                        .color(score_color),
                );
                ui.label(
                    RichText::new("短板得分 / 100")
                        .size(tokens::CAPTION)
                        .color(theme::text_muted()),
                );
            });
            ui.add_space(tokens::L);
            ui.vertical(|ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(&advice.verdict)
                            .size(tokens::BODY)
                            .color(theme::text()),
                    )
                    .wrap(),
                );
                ui.add_space(tokens::XS);
                ui.label(
                    RichText::new("评分取显卡、CPU、内存三项里的最弱一环（木桶效应），避免大内存掩盖小显存瓶颈。")
                        .size(tokens::CAPTION)
                        .color(theme::text_faint()),
                );
            });
        });

        ui.add_space(tokens::M);
        let weakest = advice
            .parts
            .iter()
            .map(|p| p.percent())
            .min()
            .unwrap_or(0);
        for part in &advice.parts {
            let pct = part.percent();
            let is_weak = pct == weakest;
            let bar_color = if is_weak && pct < 75 {
                theme::warn()
            } else if pct >= 80 {
                theme::good()
            } else {
                theme::accent()
            };
            ui.horizontal(|ui| {
                ui.label(tokens::body(part.name).strong());
                if is_weak {
                    badge(ui, "当前短板", theme::warn());
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{}/{}（{}%）", part.points, part.max, pct))
                            .size(tokens::CAPTION)
                            .color(if is_weak { theme::warn() } else { theme::text_muted() }),
                    );
                });
            });
            ui.add_space(2.0);
            progress_bar(ui, (pct as f32) / 100.0, bar_color);
            ui.add_space(tokens::S);
        }

        if let Some(caution) = advice.caution {
            ui.add_space(tokens::XS);
            let fill = Color32::from_rgba_unmultiplied(
                theme::warn().r(),
                theme::warn().g(),
                theme::warn().b(),
                22,
            );
            egui::Frame::new()
                .fill(fill)
                .stroke(Stroke::new(1.0_f32, theme::warn()))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(egui::Margin::symmetric(12, 10))
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("⚠ 显存临界提醒：{caution}"))
                                .size(tokens::CAPTION)
                                .color(theme::text()),
                        )
                        .wrap(),
                    );
                });
        }

        // 融合：v10 引擎纸面帧率推断 + 一键应用本机专属推荐配置（零重复卡片）
        ui.add_space(tokens::M);
        hairline(ui);
        ui.add_space(tokens::M);
        let est = app.fps_estimate.clone();
        let rec = app.hw_rec.clone();
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::body("v10 引擎纸面帧率推断").strong());
            badge(ui, est.tier_name, theme::brand());
        });
        ui.add_space(tokens::XS);
        ui.add(
            egui::Label::new(
                RichText::new(format!(
                    "· Series S 1080p：原生 {}–{} FPS  /  2x 插帧 {}–{} FPS",
                    est.series_s_1080p_native.0,
                    est.series_s_1080p_native.1,
                    est.series_s_1080p_fg2x.0,
                    est.series_s_1080p_fg2x.1
                ))
                .size(tokens::CAPTION)
                .color(theme::good()),
            )
            .wrap(),
        );
        ui.add(
            egui::Label::new(
                RichText::new(format!(
                    "· Series X 1080p：原生 {}–{} FPS  /  2x 插帧 {}–{} FPS",
                    est.series_x_1080p_native.0,
                    est.series_x_1080p_native.1,
                    (est.series_x_1080p_native.0 as f32 * 1.78).round() as u32,
                    (est.series_x_1080p_native.1 as f32 * 1.82).round() as u32
                ))
                .size(tokens::CAPTION)
                .color(theme::text()),
            )
            .wrap(),
        );
        ui.add(
            egui::Label::new(
                RichText::new(format!(
                    "· Series X 2K (1440p)：原生 {}–{} FPS  /  2x 插帧 {}–{} FPS",
                    est.series_x_2k_native.0,
                    est.series_x_2k_native.1,
                    est.series_x_2k_fg2x.0,
                    est.series_x_2k_fg2x.1
                ))
                .size(tokens::CAPTION)
                .color(theme::text()),
            )
            .wrap(),
        );
        ui.add_space(tokens::XS);
        ui.add(
            egui::Label::new(
                RichText::new(format!("瓶颈提示：{}", est.bottleneck_note))
                    .size(tokens::CAPTION)
                    .color(theme::warn()),
            )
            .wrap(),
        );
        ui.add_space(tokens::XS);
        ui.add(
            egui::Label::new(
                RichText::new(format!("专属推荐：{}", rec.summary_line))
                    .size(tokens::CAPTION)
                    .color(theme::text_muted()),
            )
            .wrap(),
        );
        ui.add_space(tokens::S);
        if widgets::glow_button(
            ui,
            !app.is_busy(),
            "一键应用本机专属推荐配置",
            vec2(220.0, 38.0),
            false,
        )
        .clicked()
        {
            app.apply_hw_recommendation();
        }
    });
}

fn hardware_and_checks_card(app: &mut App, ui: &mut Ui, machine: &Machine, checks: &Checks) {
    let hw = app.hw_report.clone();
    theme::card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::subtitle("本机 6 项核心硬件 & 系统体检"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::secondary_button(ui, true, "去工具箱").clicked() {
                    app.tab = Tab::Toolbox;
                }
                ui.add_space(tokens::XS);
                if widgets::secondary_button(ui, true, "重新检测").clicked() {
                    app.refresh_setup();
                }
            });
        });
        ui.add_space(tokens::S);

        let igpu_text = hw
            .igpu_name
            .clone()
            .unwrap_or_else(|| "无独立核显（纯独显平台）".to_string());
        let vram_text = if hw.gpu_vram_mb > 0 {
            format!("{} GB（{} MB）", hw.gpu_vram_gb, hw.gpu_vram_mb)
        } else {
            "未能读取显存".to_string()
        };
        for (label, value) in [
            ("1. CPU 处理器：", hw.cpu_full.clone()),
            ("2. 独立显卡：", hw.gpu_name.clone()),
            ("3. CPU 核显：", igpu_text),
            ("4. 物理内存：", format!("{} GB   ·   系统：{}", hw.ram_gb, checks.os)),
            (
                "5. 核心 / 线程：",
                format!("{} 物理核心 / {} 逻辑线程", hw.physical_cores, hw.logical_threads),
            ),
            ("6. 独立显存：", vram_text),
        ] {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(label)
                        .size(tokens::CAPTION)
                        .color(theme::text_muted()),
                );
                ui.add(
                    egui::Label::new(RichText::new(value).size(tokens::BODY).color(theme::text()))
                        .wrap(),
                );
            });
        }

        ui.add_space(tokens::M);
        hairline(ui);
        ui.add_space(tokens::M);

        let vc_ok = checks.vc_x64 && checks.vc_x86;
        status_row(
            ui,
            vc_ok,
            false,
            "VC++ 运行库",
            if vc_ok {
                "x64 / x86 齐全"
            } else {
                "缺失运行库，请先去工具箱补齐"
            },
        );
        ui.add_space(tokens::XS);

        let hags_on = checks.hw_sched == Some(2);
        let hags_text = match checks.hw_sched {
            Some(2) => "已开启（RTX 40/50 DLSS 帧生成可用）",
            Some(_) => "未开启！RTX 40/50 系不开它会导致 DLSS 帧生成被禁用",
            None => "未读取到状态（建议在 Windows 图形设置中确认开启）",
        };
        status_row(ui, hags_on, !machine.is_nvidia(), "硬件加速 GPU 计划 (HAGS)", hags_text);
        ui.add_space(tokens::XS);

        let plan_ok = checks.plan.contains("高性能")
            || checks.plan.contains("卓越")
            || checks.plan.contains("High")
            || checks.plan.contains("Ultimate");
        status_row(
            ui,
            plan_ok,
            true,
            "电源计划",
            if checks.plan.is_empty() {
                "未读取到（建议切高性能/卓越性能减少 CPU 掉频）"
            } else if plan_ok {
                &checks.plan
            } else {
                "当前为平衡/节能模式，建议去工具箱一键切高性能"
            },
        );
        ui.add_space(tokens::XS);

        let dvr_off = checks.game_dvr == Some(0);
        status_row(
            ui,
            dvr_off,
            true,
            "Windows 后台录制 (DVR)",
            if dvr_off {
                "已关闭（不白占编码器与显存）"
            } else {
                "可能处于开启状态，建议去工具箱一键关闭省帧数"
            },
        );
        ui.add_space(tokens::XS);

        let rtss_ok = checks.rtss.is_some();
        status_row(
            ui,
            rtss_ok,
            true,
            "RTSS 锁帧稳帧工具",
            if rtss_ok {
                "已安装，帧时间波动时可配合压平帧时"
            } else {
                "未安装（可选，不影响正常游玩）"
            },
        );
        ui.add_space(tokens::XS);

        let ac_ok = checks.anticheat.is_empty();
        let ac_detail = if ac_ok {
            "未检测到正在运行的腾讯 ACE / Riot Vanguard".to_string()
        } else {
            format!(
                "检测到 {} 运行中：若开机几秒 0x80000003 闪退，请彻底关闭反作弊并重启 Windows 后再启动游戏",
                checks.anticheat.join("、")
            )
        };
        status_row(
            ui,
            ac_ok,
            true,
            "内核级反作弊（ACE / Vanguard）",
            &ac_detail,
        );
    });
}

fn community_card(app: &mut App, ui: &mut Ui, advice: &Advice) {
    let Some(c) = &advice.community else { return };
    theme::card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(tokens::subtitle("社区实测参考（PortWatch Lab）"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::secondary_button(ui, true, "刷新数据").clicked() {
                    app.refresh_portwatch();
                }
            });
        });
        ui.add_space(tokens::XS);
        let share = c.out_of_vram * 100 / c.reports.max(1);
        if let Some(card) = &c.card {
            ui.label(tokens::body(format!(
                "你的 {}：{} 份社区报告，原生帧率中位 {:.1} fps。",
                card.name, card.reports, card.median_fps
            )));
        }
        ui.label(tokens::body(format!(
            "同档 {} GB 显存：{} 份报告，中位 {:.1} fps；{} 份（{}%）出现显存告急。",
            c.vram_gb, c.reports, c.median_fps, c.out_of_vram, share
        )));
        ui.add_space(tokens::XS);
        let age = crate::portwatch::age_text(c.at);
        let source = if c.live {
            format!("联网实时数据 · {age}")
        } else if c.bundled {
            "随包离线快照".to_string()
        } else {
            format!("本地缓存 · {age}")
        };
        ui.label(
            RichText::new(format!(
                "说明：社区基准为「1440p 渲染 → 4K 输出、不开插帧」；本整合包开 DLSS + 插帧后实际观感帧率会高出许多。来源：{source}"
            ))
            .color(theme::text_faint())
            .size(tokens::CAPTION),
        );
    });
}

// ---------------------------------------------------------------------------
// 2. 四套一键场景方案
// ---------------------------------------------------------------------------

fn preset_scenarios(
    app: &mut App,
    ui: &mut Ui,
    machine: &Machine,
    advice: &Advice,
    _wide: bool,
) {
    let nvidia = machine.is_nvidia();
    let rec = app.hw_rec.clone();
    theme::card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::subtitle("快捷场景方案（与「启动设置」及游戏内 F1 统一同步）"));
            badge(ui, "一键切换", theme::good());
        });
        ui.add_space(tokens::XS);
        ui.add(
            egui::Label::new(
                RichText::new(format!("当前本机专属推荐：{}", rec.summary_line))
                    .size(tokens::CAPTION)
                    .color(theme::text_muted()),
            )
            .wrap(),
        );
        ui.add_space(tokens::S);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(tokens::S, tokens::S);
            if widgets::glow_button(
                ui,
                !app.is_busy(),
                "本机专属推荐",
                vec2(140.0, 36.0),
                false,
            )
            .on_hover_text(format!("按本机 6 项硬件量身定制：{}", rec.summary_line))
            .clicked()
            {
                app.apply_recommended_settings();
            }

            let vendor_upscaler = match app.gpu {
                crate::host::GpuVendor::Nvidia => crate::options::UpscalerKind::Dlss,
                crate::host::GpuVendor::Intel => crate::options::UpscalerKind::Xess,
                _ => crate::options::UpscalerKind::Fsr,
            };
            let vendor_fg = if app.settings.dlss_framegen {
                FrameGen::Dlss
            } else {
                FrameGen::Fsr3
            };

            if widgets::secondary_button(ui, !app.is_busy(), "极致流畅（Series S · 1080p · 路线A）")
                .on_hover_text("更低显存占用与更高稳帧（路线A 去重度光追阴影，保留室内 RTGI 不发黑），适合 6–8 GB 显卡")
                .clicked()
            {
                let mut picks = advice.picks.clone();
                picks.console = Console::SeriesS;
                picks.resolution = Resolution::P1080;
                picks.upscaler = vendor_upscaler;
                picks.texture_detail = TextureDetail::High;
                picks.sharpen = Sharpen::Crisp;
                picks.fps_cap = FpsCap::Unlimited;
                picks.dlss_mode = crate::options::DlssMode::Performance;
                picks.framegen = vendor_fg;
                apply_clean(app, &picks);
                app.settings.rt_tier = 0;
                app.settings.full_ray_tracing = false;
                if let Some(d) = app.effective_data_dir() {
                    let _ = crate::larp_direct::push_to_larp_ini(&d, &app.settings.options, app.gpu, app.settings.dlss_framegen);
                    app.larp_ini_mtime = crate::larp_direct::larp_ini_max_mtime(&d);
                }
                app.notice = Some("已切换至「极致流畅」：Series S · 1080p · 路线A（去重度光追阴影）。".to_string());
            }

            if widgets::secondary_button(ui, !app.is_busy(), "清晰画质（Series X · 2K）")
                .on_hover_text("兼顾 2K 细节与稳帧，8 GB 卡搭配路线A去重度光追阴影")
                .clicked()
            {
                let mut picks = advice.picks.clone();
                picks.console = Console::SeriesX;
                picks.resolution = Resolution::P1440;
                picks.upscaler = vendor_upscaler;
                picks.texture_detail = if machine.vram_gb >= 12 {
                    TextureDetail::Full
                } else {
                    TextureDetail::High
                };
                picks.sharpen = Sharpen::Off;
                picks.fps_cap = FpsCap::Unlimited;
                picks.dlss_mode = if machine.vram_gb >= 12 {
                    crate::options::DlssMode::Quality
                } else {
                    crate::options::DlssMode::Balanced
                };
                picks.framegen = vendor_fg;
                apply_clean(app, &picks);
                if machine.vram_gb >= 12 {
                    app.settings.rt_tier = 1;
                    app.settings.full_ray_tracing = true;
                } else {
                    app.settings.rt_tier = 0;
                    app.settings.full_ray_tracing = false;
                }
                if let Some(d) = app.effective_data_dir() {
                    let _ = crate::larp_direct::push_to_larp_ini(&d, &app.settings.options, app.gpu, app.settings.dlss_framegen);
                    app.larp_ini_mtime = crate::larp_direct::larp_ini_max_mtime(&d);
                }
                app.notice = Some("已切换至「清晰画质」：Series X · 2K (1440p)。".to_string());
            }

            if widgets::secondary_button(ui, !app.is_busy(), "旗舰原生（16 GB+ 完整光追）")
                .on_hover_text("适合 16–24 GB 旗舰卡：Series X 原尺寸贴图 + 完整光追")
                .clicked()
            {
                let use_4k = machine.vram_gb >= 20;
                let mut picks = advice.picks.clone();
                picks.console = Console::SeriesX;
                picks.resolution = if use_4k { Resolution::P2160 } else { Resolution::P1440 };
                picks.upscaler = vendor_upscaler;
                picks.texture_detail = TextureDetail::Full;
                picks.sharpen = Sharpen::Off;
                picks.fps_cap = FpsCap::Unlimited;
                picks.dlss_mode = crate::options::DlssMode::Quality;
                picks.framegen = vendor_fg;
                apply_clean(app, &picks);
                app.settings.rt_tier = 1;
                app.settings.full_ray_tracing = true;
                if let Some(d) = app.effective_data_dir() {
                    let _ = crate::larp_direct::push_to_larp_ini(&d, &app.settings.options, app.gpu, app.settings.dlss_framegen);
                    app.larp_ini_mtime = crate::larp_direct::larp_ini_max_mtime(&d);
                }
                app.notice = Some(format!(
                    "已切换至「旗舰原生」：Series X · {} · 完整光追。",
                    picks.resolution.label()
                ));
            }
        });
    });
}

#[allow(clippy::too_many_arguments)]
fn scenario_box(
    ui: &mut Ui,
    title: &str,
    tag: &str,
    tag_color: Color32,
    summary: &str,
    desc: &str,
    primary: bool,
    button_label: &str,
    on_click: impl FnOnce(),
) {
    let stroke = if primary {
        Stroke::new(1.2_f32, theme::accent())
    } else {
        theme::stroke_soft()
    };
    egui::Frame::new()
        .fill(theme::subtle_fill())
        .stroke(stroke)
        .corner_radius(CornerRadius::same(14))
        .inner_margin(egui::Margin::symmetric(16, 14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(tokens::body(title).strong());
                badge(ui, tag, tag_color);
            });
            ui.add_space(tokens::XS);
            ui.label(
                RichText::new(summary)
                    .size(tokens::CAPTION)
                    .strong()
                    .color(theme::text()),
            );
            ui.add_space(tokens::XS);
            ui.add(
                egui::Label::new(
                    RichText::new(desc)
                        .size(tokens::CAPTION)
                        .color(theme::text_muted()),
                )
                .wrap(),
            );
            ui.add_space(tokens::S);
            let clicked = if primary {
                widgets::glow_button(ui, true, button_label, vec2(150.0, 34.0), false).clicked()
            } else {
                widgets::secondary_button(ui, true, button_label).clicked()
            };
            if clicked {
                on_click();
            }
        });
}

fn apply_clean(app: &mut App, picks: &advice::Picks) {
    let mut opts = crate::options::LaunchOptions::default();
    advice::apply_to(picks, &mut opts);
    app.settings.options = opts;
    app.settings.overrides.clear();
    app.sync_to_darner(false);
}

// ---------------------------------------------------------------------------
// 3A. 子分页一：逐项推荐详解（双列卡片，彻底告别挤窄表）
// ---------------------------------------------------------------------------

fn details_section(ui: &mut Ui, advice: &Advice, wide: bool) {
    let (mut render_rows, mut memory_rows, mut safety_rows): (Vec<&Row>, Vec<&Row>, Vec<&Row>) =
        (Vec::new(), Vec::new(), Vec::new());

    for row in &advice.rows {
        if row.item.contains("主机")
            || row.item.contains("分辨率") && !row.item.contains("贴图")
            || row.item.contains("超分")
            || row.item.contains("DLSS 模型")
            || row.item.contains("锐化")
        {
            render_rows.push(row);
        } else if row.item.contains("帧生成")
            || row.item.contains("帧率上限")
            || row.item.contains("贴图")
            || row.item.contains("纹理")
            || row.item.contains("阴影")
        {
            memory_rows.push(row);
        } else {
            safety_rows.push(row);
        }
    }

    if wide {
        ui.columns(2, |cols| {
            advice_group_card(&mut cols[0], "核心渲染与清晰度", "决定画面清不清", theme::accent(), &render_rows);
            advice_group_card(&mut cols[1], "流畅度、贴图与显存", "决定稳不稳、爆不爆显存", theme::good(), &memory_rows);
        });
    } else {
        advice_group_card(ui, "核心渲染与清晰度", "决定画面清不清", theme::accent(), &render_rows);
        ui.add_space(tokens::M);
        advice_group_card(ui, "流畅度、贴图与显存", "决定稳不稳、爆不爆显存", theme::good(), &memory_rows);
    }

    ui.add_space(tokens::M);
    if !safety_rows.is_empty() {
        advice_group_card(
            ui,
            "防崩策略与实验性功能取舍",
            "为什么有些默认开、有些默认关",
            theme::warn(),
            &safety_rows,
        );
        ui.add_space(tokens::M);
    }
    experimental_card(ui, wide);
}

fn advice_group_card(ui: &mut Ui, title: &str, tag: &str, tag_color: Color32, rows: &[&Row]) {
    theme::card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::subtitle(title));
            badge(ui, tag, tag_color);
        });
        ui.add_space(tokens::M);
        for (idx, row) in rows.iter().enumerate() {
            if idx > 0 {
                ui.add_space(tokens::S);
                hairline(ui);
                ui.add_space(tokens::S);
            }
            ui.horizontal_wrapped(|ui| {
                ui.label(tokens::body(row.item).strong());
                ui.add_space(tokens::XS);
                let val_color = if row.value.contains("关闭") {
                    theme::text_muted()
                } else if row.value.contains("开启") || row.value.contains("自动") {
                    theme::good()
                } else {
                    theme::accent()
                };
                badge(ui, &row.value, val_color);
            });
            ui.add_space(tokens::XS);
            ui.add(
                egui::Label::new(
                    RichText::new(row.why)
                        .size(tokens::CAPTION)
                        .color(theme::text_muted()),
                )
                .wrap(),
            );
        }
    });
}

fn experimental_card(ui: &mut Ui, wide: bool) {
    let draw_safe = |ui: &mut Ui| {
        theme::card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(tokens::subtitle("已默认开启的底层提帧/防崩优化"));
                badge(ui, "无需手动改", theme::good());
            });
            ui.add_space(tokens::S);
            for (name, desc) in [
                (
                    "Darner 同款 NVIDIA Streamline 帧生成 + Reflex",
                    "开启 DLSS 帧生成时默认自动选用整合包内置的 NVIDIA 官方签名 Streamline 运行库（sl.dlss_g + sl.reflex），亦可在 F1 → 帧生成页随时切回 NGX。",
                ),
                (
                    "NVIDIA 着色器堆自动扩容（1024 / 2048 / 4096 MiB）",
                    "启动器按显存自动写入 0x001ABC0F（≤10 GB→1024、12–20 GB→2048、24 GB+→4096 MiB），彻底防止默认 512 MiB 溢出导致 0x887A0005 设备丢失。",
                ),
                (
                    "上游安全硬修合集（内存防泄漏 / 双显卡优先独显 / DSC 防无信号）",
                    "已合入原生 32:9（5120×1440）输出、长时间游玩内存泄漏修复、双显卡笔记本优先高性能独显、DualSense R2 扳机防卡死与 240Hz+ DSC 防无信号修复。",
                ),
                (
                    "跳过人脸与热浪异常后处理（LARP_LEAVE_OUT）",
                    "跳过已知会导致人脸拖影和热浪花屏的两个主机后处理过程，兼顾清晰度与帧率。",
                ),
                (
                    "强制英文输入法 + F1/F2/F3 全量双向同步 + 安全自定义存档目录",
                    "防按 WASD 弹中文候选框，支持 21:9/32:9 原生铺满，游戏内 F1 改设置后退出自动同步回启动器。",
                ),
            ] {
                ui.label(tokens::body(format!("• {name}")).strong());
                ui.label(RichText::new(desc).size(tokens::CAPTION).color(theme::text_muted()));
                ui.add_space(tokens::XS);
            }
        });
    };

    let draw_risk = |ui: &mut Ui| {
        theme::card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(tokens::subtitle("进阶设置与注意事项"));
                badge(ui, "按需调整", theme::warn());
            });
            ui.add_space(tokens::S);
            for (name, desc) in [
                (
                    "帧生成倍率上限（2x / 3x / 4x）",
                    "larp 引擎最高支持 4x 帧生成；RTX 40 系原生 2x、RTX 50 系支持 4x，RTX 20/30 系需放 mfg\\winmm.dll 走 Streamline 解锁。8 GB 显存卡建议只开 2x。",
                ),
                (
                    "硬件加速 GPU 计划（HAGS）",
                    "NVIDIA Streamline DLSS 帧生成依赖 Windows 系统开启 HAGS（设置 → 系统 → 显示 → 图形 → 默认图形设置）。",
                ),
                (
                    "显存流式预算（stream_budget）",
                    "8 GB 显卡实测 3600 MB 最稳；12 GB+ 可在「启动设置 → 进阶」或 F1 → 内存页改为「默认」或 4500–5000 MB。",
                ),
                (
                    "DLSS 模型预设（M / K / J / E / F）",
                    "默认 M 为最新 Transformer 4.5 模型；若想对比旧版观感，可在启动器或 F1 → 画面页切换 K（Transformer 4.0）等预设（重启生效）。",
                ),
                (
                    "内置预编译着色器（LARP_PRELOAD=1）",
                    "larp 平时在游戏内异步编译；如需一次性全量预热，点启动器「预编译着色器」或 F1 → 工具 → 预编译着色器即可。",
                ),
            ] {
                ui.label(tokens::body(format!("• {name}")).strong());
                ui.label(RichText::new(desc).size(tokens::CAPTION).color(theme::text_muted()));
                ui.add_space(tokens::XS);
            }
        });
    };

    if wide {
        ui.columns(2, |cols| {
            draw_safe(&mut cols[0]);
            draw_risk(&mut cols[1]);
        });
    } else {
        draw_safe(ui);
        ui.add_space(tokens::M);
        draw_risk(ui);
    }
}

// ---------------------------------------------------------------------------
// 3B. 子分页二：系统与 BIOS 级提帧清单（按本机状态动态给建议）
// ---------------------------------------------------------------------------

fn system_guide_section(
    app: &mut App,
    ui: &mut Ui,
    machine: &Machine,
    checks: &Checks,
    wide: bool,
) {
    let ram = machine.specs.ram_gb;
    let vram = machine.vram_gb;
    let hags_on = checks.hw_sched == Some(2);
    let plan_ok = checks.plan.contains("高性能")
        || checks.plan.contains("卓越")
        || checks.plan.contains("High")
        || checks.plan.contains("Ultimate");
    let dvr_off = checks.game_dvr == Some(0);

    let card_rebar = |ui: &mut Ui| {
        guide_card(
            ui,
            "1. 主板 BIOS 开启 Resizable BAR（AMD 叫 SAM）",
            "提帧 +15%～30% · 强烈推荐",
            theme::good(),
            "本引擎的两大核心加速（图形堆双生直传 HEAP_TWIN 与窗口缓冲直放显存）都直接依赖 ReBAR。\n\
             • 16 GB+ 显存卡开启后合计约提帧 20%～30%，并少占约 2 GB 共享显存；\n\
             • 16 GB 内存小主机开启后可显著降低进图几分钟爆共享显存（0x8007000E）闪退的概率。\n\
             怎么开：开机进主板 BIOS → 打开「Above 4G Decoding」与「Resizable BAR / Smart Access Memory」→ 保存重启，用 GPU-Z 看 Resizable BAR 显示 Yes 即生效。",
        );
    };

    let card_hags = |ui: &mut Ui| {
        let (tag, color, body) = if hags_on {
            (
                "本机已开启 ✓",
                theme::good(),
                "检测到你的 Windows 已开启「硬件加速 GPU 计划（HAGS）」，RTX 40 / 50 系列可直接正常启用 DLSS 2x/3x/4x 帧生成，无需再改。",
            )
        } else {
            (
                "本机未开启 ⚠",
                theme::warn(),
                "检测到你的 Windows 尚未开启「硬件加速 GPU 计划（HAGS）」！\n\
                 RTX 40 / 50 系列如果不开启它，Streamline 会直接禁用 DLSS 帧生成（日志会报 OS hardware scheduling disabled）。\n\
                 怎么开：打开 Windows 设置 → 系统 → 显示 → 图形 → 更改默认图形设置 → 打开「硬件加速 GPU 计划」→ 重启电脑（也可在启动器「工具箱」里一键设置）。",
            )
        };
        guide_card(ui, "2. Windows 硬件加速 GPU 计划（HAGS）", tag, color, body);
    };

    let card_pagefile = |ui: &mut Ui| {
        let (tag, color, body) = if ram > 0 && ram <= 16 {
            (
                "16 GB 内存必看 ⚠",
                theme::warn(),
                "检测到本机内存 ≤ 16 GB！Xbox 主机统一内存模型在 PC 上会产生大量提交内存（Commit），虚拟内存设太小极易弹出 WerFault.exe 或进图闪退。\n\
                 建议做法：右键此电脑 → 属性 → 高级系统设置 → 性能设置 → 高级 → 虚拟内存 → 选一块剩余空间充足的固态盘（SSD），设为「系统管理的大小」或手动设 24576～32768 MB，然后重启电脑。",
            )
        } else {
            (
                "32 GB+ 内存宽裕 ✓",
                theme::good(),
                "本机内存充裕，建议保持 Windows 虚拟内存为「系统自动管理」且放在固态盘（SSD）上，不要彻底关闭虚拟内存（完全禁用页面文件仍可能导致提交上限不足闪退）。",
            )
        };
        guide_card(ui, "3. 虚拟内存（页面文件）设置", tag, color, body);
    };

    let card_power_dvr = |app: &mut App, ui: &mut Ui| {
        theme::card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(tokens::subtitle("4. 电源计划与后台录制（减少卡顿毛刺）"));
                if plan_ok && dvr_off {
                    badge(ui, "状态良好 ✓", theme::good());
                } else {
                    badge(ui, "建议优化", theme::warn());
                }
            });
            ui.add_space(tokens::S);
            ui.add(
                egui::Label::new(
                    RichText::new(
                        "• 电源计划：本移植非常吃 CPU 单核提交，平衡/节能模式容易让 CPU 降频导致帧时间忽高忽低，建议切「高性能」或「卓越性能」。\n\
                         • Windows 游戏 DVR（后台录制）：开启时会持续占用显卡视频编码器与显存，建议关闭。\n\
                         • 后台吃显存程序：8～12 GB 显卡进游戏前建议关掉 Wallpaper Engine（动态壁纸）、浏览器多个视频页、OBS/录屏回放，可立省 1～2.5 GB 显存。",
                    )
                    .size(tokens::CAPTION)
                    .color(theme::text_muted()),
                )
                .wrap(),
            );
            ui.add_space(tokens::S);
            if widgets::secondary_button(ui, true, "前往「工具箱」一键切换").clicked() {
                app.tab = Tab::Toolbox;
            }
        });
    };

    let card_ssd_shaders = |app: &mut App, ui: &mut Ui| {
        theme::card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(tokens::subtitle("5. 固态盘存放 & 首次着色器预编译"));
                badge(ui, "消除边玩边卡", theme::accent());
            });
            ui.add_space(tokens::S);
            ui.add(
                egui::Label::new(
                    RichText::new(
                        "• 游戏本体目录与着色器缓存目录务必放在本机 NVMe / SATA 固态盘；放机械硬盘或外接 U 盘会导致加载极慢、开车贴图糊成马赛克。\n\
                         • 首次装好或更新显卡驱动后，建议先去「着色器」页跑一次完整预编译（同游戏内 F1 预编译），后续进图就不再边走边编译掉帧。\n\
                         • 进游戏后按 F2 可开启瓶颈诊断顾问，实时提示当前卡在 GPU、CPU、显存还是编译。",
                    )
                    .size(tokens::CAPTION)
                    .color(theme::text_muted()),
                )
                .wrap(),
            );
            ui.add_space(tokens::S);
            ui.horizontal_wrapped(|ui| {
                if widgets::secondary_button(ui, true, "去「着色器」页预编译").clicked() {
                    app.tab = Tab::Shaders;
                }
                if vram > 0 && vram <= 8 {
                    badge(ui, "8 GB 卡特别建议先关后台再进图", theme::warn());
                }
            });
        });
    };

    let card_cpu_limit = |ui: &mut Ui| {
        guide_card(
            ui,
            "6. 为什么 5080 / 5090 也会遇到帧率天花板？",
            "高配卡必读",
            theme::accent(),
            "本移植把 Xbox Series 主机整套图形指令实时翻译到 PC D3D12，单帧 CPU 提交与内存页同步本身有固定开销（约 30～55 ms，对应原生 18～35 fps 左右），因此就算显卡是 5090 32 GB、GPU 占用不到 60%，原生帧率也会受 CPU 提交线程上限约束。\n\
             高配卡最佳体验姿势：\n\
             1. BIOS 确认开启 Resizable BAR（原生帧率立涨 20%～30%）；\n\
             2. 开启 DLSS 4x（50 系原生支持 2x/3x/4x）把观感丝滑度拉到 90～140+ fps；\n\
             3. 拉高分辨率（1440p / 4K）、贴图原尺寸、DLSS 质量或 DLAA，把闲置的 GPU 算力全部换成极致画质。",
        );
    };

    if wide {
        ui.columns(2, |cols| {
            card_rebar(&mut cols[0]);
            cols[0].add_space(tokens::M);
            card_pagefile(&mut cols[0]);
            cols[0].add_space(tokens::M);
            card_ssd_shaders(app, &mut cols[0]);

            card_hags(&mut cols[1]);
            cols[1].add_space(tokens::M);
            card_power_dvr(app, &mut cols[1]);
            cols[1].add_space(tokens::M);
            card_cpu_limit(&mut cols[1]);
        });
    } else {
        card_rebar(ui);
        ui.add_space(tokens::M);
        card_hags(ui);
        ui.add_space(tokens::M);
        card_pagefile(ui);
        ui.add_space(tokens::M);
        card_power_dvr(app, ui);
        ui.add_space(tokens::M);
        card_ssd_shaders(app, ui);
        ui.add_space(tokens::M);
        card_cpu_limit(ui);
    }
}

fn guide_card(ui: &mut Ui, title: &str, tag: &str, tag_color: Color32, body: &str) {
    theme::card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::subtitle(title));
            badge(ui, tag, tag_color);
        });
        ui.add_space(tokens::S);
        ui.add(
            egui::Label::new(
                RichText::new(body)
                    .size(tokens::CAPTION)
                    .color(theme::text_muted()),
            )
            .wrap(),
        );
    });
}

// ---------------------------------------------------------------------------
// 3C. 子分页三：各档显卡推荐速查（自动高亮本机所在档）
// ---------------------------------------------------------------------------

fn tier_guide_section(ui: &mut Ui, machine: &Machine, wide: bool) {
    let nvidia = machine.is_nvidia();
    let vram = machine.vram_gb;

    let my_tier = if !nvidia {
        4
    } else if vram <= 9 {
        0
    } else if vram <= 13 {
        1
    } else if vram <= 18 {
        2
    } else {
        3
    };

    let tiers: [(&str, &str, &str, &str, &str); 5] = [
        (
            "6～8 GB 显存 N 卡（3060 Ti / 3070 / 4060 / 5060 等）",
            "Series S · 1080p · DLSS 超级性能 (0.33) · 2x 插帧（30系可选 MVFG/FSR3）· 贴图 高 · 流式预算 3600 MB · 着色器堆 1024 MiB",
            "原生约 18～28 fps → 2x 插帧约 36～56 fps",
            "临界显存档：默认推荐超级性能（若觉得阴影/远景略软可切「性能」档）；保持流式预算 3600 MB、着色器堆 1024 MiB，只开 2x 帧生成；务必关闭浏览器和动态壁纸，16 GB 内存建议虚拟内存 24～32 GB。",
            "显存最敏感",
        ),
        (
            "10～12 GB 显存 N 卡（3080 / 4070 / 4070S / 5070 等）",
            "Series X · 1440p（或 1080p）· DLSS 质量 (M/K) · Streamline 2x/4x · 贴图 原尺寸 · 着色器堆 2048 MiB",
            "原生约 18～30 fps → 插帧后约 45～90 fps",
            "甜点均衡档：启动器自动配置 2048 MiB 着色器堆；先用 2x 最稳妥，显存余量充足再试 4x，开启主板 ReBAR 与 Windows HAGS 可显著稳帧。",
            "性价比甜点",
        ),
        (
            "16 GB 显存 N 卡（4070 Ti S / 4080 / 5070 Ti / 5080 等）",
            "Series X · 1440p / 3440×1440 · DLSS 质量 (M/K) · Streamline 4x · 贴图 原尺寸 · 着色器堆 2048 MiB",
            "原生约 22～35 fps → 4x 插帧约 85～130 fps",
            "高配爽玩档：显存流式预算可保持「默认」或调至 4500–5000 MB，强烈建议 BIOS 开 ReBAR 与 Windows 开 HAGS。",
            "主流高配",
        ),
        (
            "24～32 GB 旗舰 N 卡（3090 / 4090 / 5090 等）",
            "Series X · 4K / 5120×1440 · DLAA 原生 1.0 · Streamline 4x · 贴图 原尺寸 · 着色器堆 4096 MiB",
            "原生约 22～38 fps（受 CPU 提交上限）→ 4x 插帧约 90～145 fps",
            "旗舰拉满档：启动器自动配置 4096 MiB 着色器堆，显存完全富余，请放心拉满 4K / 32:9 + DLAA 换画质；想进一步拔高原生帧率请重点确保 BIOS 开启 ReBAR 并切高性能电源计划。",
            "画质拉满",
        ),
        (
            "AMD / Intel 独立显卡（RX 6000 / 7000 / 9000 / Arc）",
            "8 GB 用 Series S 1080p；12 GB+ 用 Series X 1080p/1440p · AMD FSR 3.1/4 或 Intel XeSS 2.0 超分 · FSR 3 (2x) / MVFG (2x–6x) 插帧",
            "原生约 16～32 fps → 开 FSR 3 / MVFG 插帧约 32～90 fps",
            "已内置官方 AMD FidelityFX 3.1 与 Intel XeSS 2.0.2 签名运行库，无需 DLSS 即可独立使用超分与插帧；BIOS 开 SAM/ReBAR 同样可获 +15%～30% 原生提帧。",
            "A/I 卡专配",
        ),
    ];

    let draw_tier = |ui: &mut Ui, idx: usize| {
        let (title, cfg, fps, tip, tag) = tiers[idx];
        let is_mine = idx == my_tier;
        let frame_stroke = if is_mine {
            Stroke::new(1.5_f32, theme::accent())
        } else {
            theme::stroke_soft()
        };
        let frame_fill = if is_mine {
            Color32::from_rgba_unmultiplied(theme::accent().r(), theme::accent().g(), theme::accent().b(), 14)
        } else {
            theme::surface_inset()
        };
        egui::Frame::new()
            .fill(frame_fill)
            .stroke(frame_stroke)
            .corner_radius(tokens::radius(tokens::R_CARD))
            .inner_margin(tokens::card_margin())
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(tokens::subtitle(title));
                    if is_mine {
                        badge(ui, "★ 你的电脑在这一档", theme::good());
                    } else {
                        badge(ui, tag, theme::text_muted());
                    }
                });
                ui.add_space(tokens::S);
                ui.label(tokens::body(format!("推荐组合：{cfg}")).strong());
                ui.add_space(tokens::XS);
                ui.label(
                    RichText::new(format!("预期参考：{fps}"))
                        .size(tokens::CAPTION)
                        .color(theme::accent()),
                );
                ui.add_space(tokens::XS);
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("调优重点：{tip}"))
                            .size(tokens::CAPTION)
                            .color(theme::text_muted()),
                    )
                    .wrap(),
                );
            });
    };

    if wide {
        ui.columns(2, |cols| {
            draw_tier(&mut cols[0], 0);
            cols[0].add_space(tokens::M);
            draw_tier(&mut cols[0], 2);
            cols[0].add_space(tokens::M);
            draw_tier(&mut cols[0], 4);

            draw_tier(&mut cols[1], 1);
            cols[1].add_space(tokens::M);
            draw_tier(&mut cols[1], 3);
        });
    } else {
        for idx in 0..tiers.len() {
            draw_tier(ui, idx);
            ui.add_space(tokens::M);
        }
    }
}

// ---------------------------------------------------------------------------
// 3D. 子分页四：画面与帧率排错速查（对症下药）
// ---------------------------------------------------------------------------

fn troubleshoot_section(app: &mut App, ui: &mut Ui, wide: bool) {
    let items: [(&str, &str, &str, Color32); 14] = [
        (
            "开机几秒闪退（断点 0x80000003 / 着色器库读出全 0）",
            "内核反作弊 / 读盘",
            "常见元凶为腾讯 ACE（SGuard / ACE-Guard）或 Riot Vanguard（拳头反作弊）。\n\
             解决：彻底退出内核反作弊并「重启 Windows」后再进游戏。",
            theme::bad(),
        ),
        (
            "高速飙车时贴图延迟 / 马路消失 / 树木发白",
            "满显存流式加载",
            "显存已满导致高速行驶时贴图排队跟不上。解决：1. 主机档切「Series S」；2. 降低「贴图分辨率（原尺寸→中/低）」；3. 在进阶页或 F1 → 内存页将显存流式预算（stream_budget）设为 3600 MB（8 GB 显卡甜点）。",
            theme::warn(),
        ),
        (
            "水面出现黑暗方块 / 丢光",
            "水面光照",
            "当前引擎已合入 VODKA v0.7.3 最新水体与着色器补丁，如曾用旧版缓存请确认游戏使用的是最新 bin\\JiangCheVI.exe。",
            theme::good(),
        ),
        (
            "开启硬件光追偶发「设备挂起（0x887A0006）」",
            "驱动与显存",
            "请确认已安装最新显卡驱动，并在「工具箱 → 系统优化」应用 NVIDIA 着色器堆（8GB→1024 / 12–16GB→2048 / 24GB+→4096 MiB），同时关闭「社区实验 GPU 优化」保持 CNF 官方稳定路径。",
            theme::warn(),
        ),
        (
            "开启帧生成 + 键鼠转身时人物偶发瞬间抽搐（#298）",
            "上游已知问题",
            "引擎上游已知现象：帧生成配合鼠标快速转向时偶发视角瞬跳，并非鼠标硬件或键位问题；使用手柄游玩或临时关闭帧生成可规避。",
            theme::accent(),
        ),
        (
            "画面发糊 / 远景锯齿 / 拖影鬼影",
            "观感问题",
            "把 DLSS 档位从「性能」切到「质量」，DLSS 模型选「K」，并开启「画面锐化（NIS）→ 柔和或清晰」；若显存 ≥12 GB，主机档切 Series X。",
            theme::accent(),
        ),
        (
            "帧数偏低、显卡占用 99%",
            "GPU 瓶颈",
            "按优先级逐项降低：1. 关闭光追；2. 分辨率 4K→1440p 或 1440p→1080p；3. DLSS 切「性能」；4. 开启 2x/4x 帧生成；5. 主机档切 Series S。",
            theme::accent(),
        ),
        (
            "显卡占用不高（50%～70%）但帧数卡住",
            "CPU 提交瓶颈",
            "属主机翻译层 CPU 单核提交上限（5080/5090 常见）。解决：BIOS 开启 Resizable BAR（原生立涨 20%+）+ 切高性能电源计划 + 开 DLSS 4x 帧生成 + 游戏内按 F2 查看实时瓶颈。",
            theme::accent(),
        ),
        (
            "进世界发白 / 建筑消失 / 玩几分钟闪退",
            "爆显存或内存",
            "1. 贴图分辨率降一档（原尺寸→高/中）；2. 显存贴图预算改「省显存 (70%)」；3. 8 GB 卡插帧只用 2x 或关闭；4. 关掉浏览器和壁纸引擎；5. 16 GB 内存把虚拟内存调到 24～32 GB；6. 游戏中按 F8/F7 手动清显存。",
            theme::warn(),
        ),
        (
            "刚进图或转镜头时剧烈卡顿掉到个位数",
            "着色器编译",
            "引擎正在现场编译未见过的管线。去「着色器」页跑一次「完整预编译（同 F1 菜单）」，并确保缓存目录在 SSD 上；切勿开启「采样优先驻留（SAMPLED_MARKS）」。",
            theme::warn(),
        ),
        (
            "光影/阴影出现马赛克黑块或人物脸部块状阴影",
            "TAA 与超分精度",
            "1. 确认「游戏自带 TAA」为「自动（开超分自动关）」或「0」，避免双重时间抗锯齿引发块状伪影；\n\
             2. 1080p 超级性能内渲染仅 368p，若阴影偏块可把超分提至「性能」或「平衡」；\n\
             3. 如在特定 NVIDIA 驱动下仍异常，可在「进阶与排错」将「NVIDIA 阴影着色器替换」切为「跳过替换」对比。",
            theme::good(),
        ),
        (
            "RTX 20/30 系或 A/I 卡如何开启插帧",
            "通用帧生成",
            "无需 DLSS 硬件光流也能插帧：在「启动设置 → 超分与帧生成 → 帧生成算法覆写」选择「MVFG 通用多帧（全显卡 2x–6x）」或「AMD FSR 3 帧生成（2x）」，搭配 DLSS / FSR / XeSS 2.0 均可直接生效。",
            theme::good(),
        ),
        (
            "带鱼屏左右黑边 / 画面被拉宽变形",
            "超宽屏适配",
            "在「启动设置 → 基础画质 → 输出分辨率」选择原生带鱼屏分辨率（3440×1440 21:9 或 5120×1440 32:9），并在下方「带鱼屏适配」保持「原生宽屏铺满」即可无黑边不拉伸。",
            theme::good(),
        ),
        (
            "按 WASD 弹中文输入法 / 修改器 F4 不弹菜单",
            "操控与修改器",
            "• 弹输入法：在「操控与键鼠」确认「强制英文输入法」已开启；\n• 修改器 F4 不弹菜单：确认「修改器」页已开启 GHST 修改器总开关、mods\\ghst-trainer.dll 未被杀软隔离，并彻底重启游戏。",
            theme::good(),
        ),
    ];

    let draw_item = |ui: &mut Ui, idx: usize| {
        let (symptom, tag, fix, color) = items[idx];
        theme::card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(tokens::body(symptom).strong());
                badge(ui, tag, color);
            });
            ui.add_space(tokens::XS);
            ui.add(
                egui::Label::new(
                    RichText::new(fix)
                        .size(tokens::CAPTION)
                        .color(theme::text_muted()),
                )
                .wrap(),
            );
        });
    };

    if wide {
        ui.columns(2, |cols| {
            for idx in (0..items.len()).step_by(2) {
                draw_item(&mut cols[0], idx);
                cols[0].add_space(tokens::S);
            }
            for idx in (1..items.len()).step_by(2) {
                draw_item(&mut cols[1], idx);
                cols[1].add_space(tokens::S);
            }
        });
    } else {
        for idx in 0..items.len() {
            draw_item(ui, idx);
            ui.add_space(tokens::S);
        }
    }

    ui.add_space(tokens::M);
    ui.horizontal_wrapped(|ui| {
        if widgets::secondary_button(ui, true, "打开「启动设置」调整").clicked() {
            app.settings_open = false;
            app.tab = Tab::Play;
        }
        if widgets::secondary_button(ui, true, "打开「着色器」预编译").clicked() {
            app.tab = Tab::Shaders;
        }
        if widgets::secondary_button(ui, true, "打开「工具箱」系统优化").clicked() {
            app.tab = Tab::Toolbox;
        }
    });
}
