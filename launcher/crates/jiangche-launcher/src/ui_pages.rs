//! The four pages of the window: setup checklist, game folder, shader preloading, play.

use eframe::egui::{self, vec2};

use crate::app::{App, Verify};
use crate::setup::State;
use crate::verify::{self, Problem};
use crate::widgets::{self, Status};
use crate::{bar, launch_progress, session, theme, tokens, ui_options, ui_states};
use jiangche_core::run::XgMode;

/// 一行「能点」的文字，下划线**常驻**，位置手工压到视觉基线上。
///
/// `egui::Ui::hyperlink_to` 走 label 的 hovered 样式：平时没有下划线，鼠标压上去才出现，
/// 玩家看不出这一行能点。而 `TextFormat.underline` 那条线是贴着字形描述框底部画的，
/// 中文字形框比拉丁字母高，线会落得偏低、跟正文对不齐。
///
/// 所以文字只管画字，线自己量：取第一个字形的底边作基线，向下固定 [`UNDERLINE_DROP`] 像素。
pub fn link_label(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let job = egui::text::LayoutJob::single_section(
        text.to_owned(),
        egui::TextFormat {
            font_id: egui::FontId::proportional(tokens::CAPTION),
            color: theme::accent(),
            ..Default::default()
        },
    );
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    let (rect, response) = ui.allocate_exact_size(
        vec2(galley.size().x, galley.size().y + UNDERLINE_DROP + 1.0),
        egui::Sense::click(),
    );
    let text_rect = egui::Rect::from_min_size(rect.min, galley.size());
    ui.painter().galley(text_rect.min, galley.clone(), theme::accent());

    // 字形底边（不是整行框底边）才是视觉基线：中文字形的框上缘还有一层空白。
    let baseline = galley
        .rows
        .first()
        .map_or(text_rect.bottom(), |row| text_rect.top() + row.rect().bottom());
    let y = baseline + UNDERLINE_DROP;
    ui.painter().hline(
        text_rect.left()..=text_rect.right(),
        y,
        egui::Stroke::new(1.0_f32, theme::accent()),
    );

    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// 下划线离开字形底边的距离（px）。1 px 会黏在字上，3 px 又像两条线，2 px 刚好。
const UNDERLINE_DROP: f32 = 2.0;

/// Apple Studio 统一页头：24px 粗体主标题 + 1 行克制副标题 + 1px 极细分隔线。
pub fn header(ui: &mut egui::Ui, title: &str, description: &str) {
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new(title)
            .size(24.0)
            .strong()
            .color(theme::text()),
    );
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new(description)
            .size(13.0)
            .color(theme::text_muted()),
    );
    ui.add_space(12.0);
    let width = ui.available_width();
    let (rule, _) = ui.allocate_exact_size(egui::vec2(width, 1.0), egui::Sense::hover());
    ui.painter().rect_filled(rule, 0, theme::divider());
    ui.add_space(14.0);
}

/// Page 1: the checklist, with official links only.
pub fn setup(app: &mut App, ui: &mut egui::Ui) {
    header(
        ui,
        "环境检查",
        "检查本机运行环境。对勾表示已找到，感叹号表示无法确认。",
    );
    for item in &app.setup {
        theme::card(ui, |ui| {
            let (status, text) = match &item.state {
                State::Ok(text) => (Status::Good, format!("已找到：{text}")),
                State::Missing(text) => (Status::Bad, format!("缺少：{text}")),
                State::Unknown(text) => (Status::Warn, format!("无法确认：{text}")),
            };
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(28.0, 28.0), egui::Sense::hover());
                widgets::status_icon(ui.painter(), rect.center(), 12.0, status);
                ui.add_space(tokens::S);
                ui.vertical(|ui| {
                    ui.label(tokens::subtitle(item.title));
                    ui.label(tokens::body(text).color(status.color()));
                    ui.label(tokens::caption(format!("用途：{}", item.needed_for)));
                    if let Some((label, url)) = item.link {
                        // `hyperlink_to` 只在鼠标悬停时画下划线，很多人看不出这行能点。
                        // 这里自己画：下划线常驻，鼠标放上去变手型，点开同一地址。
                        if link_label(ui, label).clicked() {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                        }
                    }
                });
            });
        });
        ui.add_space(tokens::S);
    }
    ui.add_space(tokens::S);
    theme::card(ui, |ui| {
        ui.label(tokens::subtitle("本机信息"));
        ui.add_space(tokens::XS);
        ui.label(tokens::body(format!(
            "系统：{}。显卡：{}（{}）。",
            app.host.label(),
            app.gpu.label(),
            app.adapter_name.as_deref().unwrap_or("未找到显卡")
        )));
        ui.label(tokens::body(format!(
            "配置：{}（{}）。",
            app.profile().name,
            app.profile().status.label()
        )));
        ui.add_space(tokens::S);
        if widgets::secondary_button(ui, true, "重新检测").clicked() {
            app.refresh_setup();
        }
    });
}

/// Page 2: the game folder, its check, and the manifest.
pub fn files(app: &mut App, ui: &mut egui::Ui) {
    header(
        ui,
        "游戏目录",
        "选择位于项目目录之外、包含 game_scarlett_master.exe 的目录。启动器只会读取其中的文件。",
    );
    if app.settings.game_path().is_none() && !app.is_busy() {
        theme::card(ui, |ui| ui_states::empty_folder(app, ui));
        return;
    }
    theme::card(ui, |ui| {
        ui.label(tokens::subtitle("目录"));
        ui.add_space(tokens::S);
        ui.horizontal(|ui| {
            let room = (ui.available_width() - 260.0).max(160.0);
            ui.add(egui::TextEdit::singleline(&mut app.settings.game_dir).desired_width(room));
            if widgets::secondary_button(ui, true, "浏览…").clicked() {
                app.pick_game_folder();
            }
            let idle = !app.is_busy();
            if widgets::glow_button(ui, idle, "检查目录", vec2(0.0, 36.0), false).clicked() {
                app.start_verify();
            }
        });
        ui.label(tokens::caption("也可将目录拖到此窗口。"));
        ui.add_space(tokens::M);
        folder_state(app, ui);
    });
    ui.add_space(tokens::M);
    theme::card(ui, |ui| crate::ui_manifest::section(app, ui));
}

/// The result of the folder check, as one of the page states.
fn folder_state(app: &mut App, ui: &mut egui::Ui) {
    match app.verify.clone() {
        Verify::NotRun => {
            ui.label(tokens::muted("尚未检查。点击“检查目录”可验证文件头。"));
        }
        Verify::Running => ui_states::loading(ui, "正在检查文件，通常需要几秒钟…"),
        Verify::Failed(error) => {
            let log = app.log_text();
            ui_states::outcome_card(ui, Status::Bad, "无法检查目录", &error, |ui| {
                if widgets::secondary_button(ui, true, "复制日志").clicked() {
                    ui.ctx().copy_text(log);
                }
            });
        }
        Verify::Done(report) if report.is_ok() => ui_states::notice_card(
            ui,
            Status::Good,
            "目录检查通过",
            "所有必需文件均已找到，文件头检查通过。",
        ),
        Verify::Done(report) => {
            let lines: Vec<String> = report
                .problems
                .iter()
                .map(|(name, problem)| {
                    let text = match problem {
                        Problem::Missing => "缺失".to_string(),
                        Problem::Corrupted(reason) => format!("已损坏：{reason}"),
                        Problem::Unreadable(reason) => format!("无法读取：{reason}"),
                    };
                    format!("{name}：{text}")
                })
                .collect();
            let message = lines.join("\n");
            ui_states::outcome_card(ui, Status::Bad, "需要修复的文件", &message, |ui| {
                if widgets::secondary_button(ui, true, "复制列表").clicked() {
                    ui.ctx().copy_text(message.clone());
                }
            });
            ui.add_space(tokens::S);
            ui.collapsing("所需文件", |ui| {
                for (name, reason) in verify::required_files() {
                    ui.label(tokens::caption(format!("{name}：{reason}")));
                }
            });
        }
    }
}

/// Page 3: the pipeline warm — the shaders the played scenes drew with, compiled ahead of the game.
pub fn shaders(app: &mut App, ui: &mut egui::Ui) {
    // 打开这一页时顺手问一次引擎（同一套环境只问一次，约 1 秒）。
    app.probe_engine_now();
    header(
        ui,
        "着色器预热",
        "把玩过的场面里用到的着色器管线提前编译进显卡缓存，进游戏就不会一顿一顿的。",
    );
    theme::card(ui, |ui| {
        let backlog = app.backlog;
        // 引擎自己报的「还要做几条」优先：账本会把旧版本/旧设置留下的记录也算成没做。
        let engine = app.engine;
        let translated = app.translated_shaders;
        let (status, text, tip) = match (engine, backlog) {
            (Some(engine), _) if engine.known == 0 => {
                if translated >= crate::pipelines::SHADERS_READY_MIN {
                    (
                        Status::Warn,
                        format!(
                            "已完成着色器翻译（已缓存 {translated} 个）；尚无管线清单，请先进游戏一次后再点完整预编译"
                        ),
                        "引擎需先实际进一次游戏才会生成 known-pipelines.bin 管线清单，届时再点「完整预编译」即可一次性编译全部管线。",
                    )
                } else {
                    (
                        Status::Warn,
                        "当前缓存目录尚无管线清单（请先点预编译翻译着色器，进游戏一次后再编译全部管线）"
                            .to_string(),
                        "全新缓存目录还没有 known-pipelines.bin，需至少进一次游戏让引擎记录管线清单。",
                    )
                }
            }
            (Some(engine), _) if engine.to_make == 0 => (
                Status::Good,
                format!(
                    "已经全做完（引擎这版认得 {} 条，已编译 {} 条）",
                    engine.known, engine.made
                ),
                "数字来自引擎自己报的账，不是估的。",
            ),
            (Some(engine), _) => (
                Status::Warn,
                format!(
                    "还有 {} 条没做（引擎这版认得 {} 条，已编译 {} 条）",
                    engine.to_make, engine.known, engine.made
                ),
                "数字来自引擎自己报的账，不是估的。",
            ),
            (None, Some(backlog)) if backlog.is_empty() && backlog.done > 0 => (
                Status::Good,
                format!("已预热完成（{} 条管线）", backlog.done),
                "数字来自引擎账本。",
            ),
            (None, Some(backlog)) if !backlog.is_empty() => (
                Status::Warn,
                format!("还有 {} 条没做（共用过 {} 条）", backlog.left(), backlog.used),
                "数字来自引擎账本。",
            ),
            (None, _) => {
                let pipes = app.pipelines.map_or(0, |l| l.made);
                if pipes > 0 {
                    (
                        Status::Good,
                        format!("已有 {pipes} 条已编译管线缓存（已翻译 {translated} 个着色器）"),
                        "数字来自当前生效的缓存目录（pipelines 与 shaders 子目录）。",
                    )
                } else if translated >= crate::pipelines::SHADERS_READY_MIN {
                    (
                        Status::Warn,
                        format!("已完成着色器翻译（已缓存 {translated} 个）；尚未预编译管线"),
                        "可点击下方「开始完整预编译」一次性编译管线，减少进游戏后卡顿。",
                    )
                } else {
                    (
                        Status::Warn,
                        "这个缓存目录还没预编译过".to_string(),
                        "全新缓存目录可点击下方按钮一次性预编译着色器与管线。",
                    )
                }
            }
        };
        widgets::chip(ui, status, &text, tip);
        // 账本比引擎多出来的那部分：换过引擎 / 改过波形设置之后的旧记录。
        if let (Some(engine), Some(backlog)) = (engine, backlog)
            && backlog.left() > engine.to_make
        {
            ui.label(
                egui::RichText::new(format!(
                    "另外 {} 条是换引擎 / 改设置前留下的旧记录，这一版引擎不认它们——不会再做，也不影响画面。",
                    backlog.left() - engine.to_make
                ))
                .color(theme::text_muted())
                .size(tokens::CAPTION),
            );
        }
        ui.add_space(tokens::M);
        let cache_pipelines = app
            .cache_dir
            .as_ref()
            .map(|d| d.join("pipelines").display().to_string())
            .unwrap_or_else(|| "当前缓存目录\\pipelines".to_string());
        ui.label(tokens::body(format!(
            "由引擎原生两道后台预编译（直连 bin\\JiangCheVI.exe，支持跳过随时进游戏）：\
             ① 转译主机着色器 → ② 预编译 D3D12 管线 → 写入 {cache_pipelines}。\
             随时可停止，已完成部分自动保留并支持断点续传。"
        )));
        if let Some(backlog) = backlog.filter(|backlog| !backlog.is_empty()) {
            ui.add_space(tokens::S);
            ui.label(tokens::caption(format!(
                "已经做完的 {} 条会直接从显卡缓存里读；剩下的 {} 条可直接一次性补齐。\
                 预热到一半想进游戏也可随时点跳过，剩下的会边玩边编译。",
                backlog.done,
                backlog.left()
            )));
        }
        ui.add_space(tokens::M);
        ui.horizontal(|ui| {
            ui.label(tokens::body("工作线程（0 = 使用所有核心）"));
            ui.add(egui::DragValue::new(&mut app.settings.jobs).range(0..=64));
        });
        ui.add_space(tokens::M);
        let ready = matches!(&app.verify, Verify::Done(report) if report.is_ok());
        if !ready {
            ui.label(tokens::body("请先在“游戏目录”页检查目录。").color(theme::warn()));
            ui.add_space(tokens::S);
        }
        let enabled = ready && !app.is_busy();
        ui.horizontal_wrapped(|ui| {
            if widgets::glow_button(
                ui,
                enabled,
                "开始完整预编译（后台静默）",
                vec2(240.0, 42.0),
                false,
            )
            .clicked()
            {
                app.start_preload_all();
            }
            if app.is_busy() {
                ui.add_space(tokens::S);
                if widgets::secondary_button(ui, true, "停止编译").clicked() {
                    app.cancel_job();
                }
            }
        });
        if app.is_busy() {
            ui.add_space(tokens::M);
            let fmt_secs = |secs: f64| -> String {
                let s = secs.max(0.0).round() as u64;
                if s >= 60 {
                    format!("{} 分 {:02} 秒", s / 60, s % 60)
                } else {
                    format!("{s} 秒")
                }
            };
            let now = app.now_secs();
            let elapsed = app.tracker.elapsed(now);
            let eta = app.tracker.eta(now);
            if let Some(progress) = app.progress() {
                let eta_text = eta
                    .map(|s| format!(" · 预计剩余 {}", fmt_secs(s)))
                    .unwrap_or_default();
                let label = format!(
                    "{} · 已耗时 {}{}",
                    launch_progress::count_line(progress),
                    fmt_secs(elapsed),
                    eta_text
                );
                bar::gradient_bar(ui, Some(progress.fraction()), &label);
            } else {
                let label = format!(
                    "正在后台初始化显卡与扫描管线清单… 已耗时 {}",
                    fmt_secs(elapsed)
                );
                bar::gradient_bar(ui, None, &label);
            }
        }
        if !app.log.is_empty() {
            ui.add_space(tokens::M);
            ui.label(tokens::caption("编译实时详情："));
            ui.add_space(tokens::XS);
            egui::Frame::new()
                .fill(theme::surface_inset())
                .stroke(theme::stroke_soft())
                .corner_radius(egui::CornerRadius::same(8))
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("shaders-compile-log")
                        .max_height(220.0)
                        .stick_to_bottom(true)
                        .show(ui, |ui| {
                            let visible: Vec<&String> = app
                                .log
                                .iter()
                                .filter(|line| crate::progress::parse_progress(line).is_none())
                                .collect();
                            let skip = visible.len().saturating_sub(120);
                            for line in visible.into_iter().skip(skip) {
                                let color = if line.starts_with("!!") {
                                    theme::bad()
                                } else if line.starts_with("==") || line.contains("preload") {
                                    theme::text()
                                } else {
                                    theme::text_muted()
                                };
                                ui.label(
                                    egui::RichText::new(line)
                                        .monospace()
                                        .size(12.0)
                                        .color(color),
                                );
                            }
                        });
                });
        }
    });
    ui.add_space(tokens::M);
    crate::ui_options::cache_card(app, ui);
}

/// Page 4: 存档：在哪、备份、导出、导入（「移植存档」）。
pub fn saves(app: &mut App, ui: &mut egui::Ui) {
    if !app.saves_loaded {
        app.refresh_saves();
        app.saves_loaded = true;
    }
    header(
        ui,
        "存档",
        "默认保存在系统「文档\\JiangChe GTA VI\\data」（与整合包分离，删除旧版更新永不丢档）；换电脑或导入他人存档都在这一页。",
    );
    theme::card(ui, |ui| {
        match &app.saves_root {
            Some(root) => {
                ui.label(tokens::subtitle("存档位置"));
                ui.add_space(tokens::XS);
                ui.label(tokens::caption(root.display().to_string()));
                ui.add_space(tokens::XS);
                ui.label(tokens::body(format!(
                    "{} 个文件。备份和导入都在这个目录上做；导入前会自动备份现在这份。",
                    app.saves_files
                )));
            }
            None => {
                ui.label(tokens::subtitle("还没有存档"));
                ui.add_space(tokens::XS);
                ui.label(tokens::muted("玩一局之后这里就会出现存档；也可以先把别人的存档导进来。"));
            }
        }
        ui.add_space(tokens::XS);
        ui.label(
            tokens::caption("安全说明：更改存档文件夹仅切换游戏读写位置，绝不会自动复制或覆盖目标目录中已有的存档。")
                .color(theme::good()),
        );
        ui.add_space(tokens::M);
        let idle = !app.is_busy();
        let has_custom = !app.settings.save_dir.trim().is_empty();
        ui.horizontal_wrapped(|ui| {
            if widgets::secondary_button(ui, true, "打开文件夹").clicked() {
                app.open_saves_folder();
            }
            if widgets::secondary_button(ui, idle, "更改存档文件夹…").clicked() {
                app.browse_save_dir();
            }
            if has_custom && widgets::secondary_button(ui, idle, "恢复默认位置").clicked() {
                app.reset_save_dir();
            }
            if widgets::secondary_button(ui, true, "刷新").clicked() {
                app.refresh_saves();
            }
        });
    });
    ui.add_space(tokens::M);
    theme::card(ui, |ui| {
        ui.label(tokens::subtitle("带进带出"));
        ui.add_space(tokens::XS);
        ui.label(tokens::muted(
            "导出：把整份存档压成一个 zip，发给别人（或自己留底）。\
             导入：从 zip 或文件夹里装回来——同名覆盖，别的槽位保留；装之前先备份现在这份。",
        ));
        ui.add_space(tokens::M);
        let idle = !app.is_busy();
        ui.horizontal(|ui| {
            if widgets::glow_button(ui, idle, "导出存档…", vec2(150.0, 38.0), false).clicked() {
                app.export_saves();
            }
            if widgets::secondary_button(ui, idle, "从 zip 导入…").clicked() {
                app.import_saves_zip();
            }
            if widgets::secondary_button(ui, idle, "从文件夹导入…").clicked() {
                app.import_saves_folder();
            }
        });
        ui.add_space(tokens::S);
        if widgets::secondary_button(ui, idle, "备份现在这份").clicked() {
            app.backup_saves();
        }
        if let Some(line) = &app.saves_notice {
            ui.add_space(tokens::S);
            ui.label(tokens::body(line).color(theme::text()));
        }
    });
    ui.add_space(tokens::M);
    theme::card(ui, |ui| {
        ui.label(tokens::subtitle("从别处移植要注意什么"));
        ui.add_space(tokens::S);
        for line in [
            "· 更改存档文件夹：可直接指向任意独立目录或历史存档文件夹，不会覆盖里面的已有存档。",
            "· 认的是 storage / saves 这一层：导入 zip 或文件夹前会自动备份当前存档。",
            "· 存档和引擎版本有关：差太多版本可能读不出来，进游戏前先备份。",
            "· 别在游戏运行时切换或导入——先退干净，再操作。",
        ] {
            ui.label(tokens::caption(line));
        }
    });
}

/// Page 5: full-width structured Launch Settings page (novice vs advanced clearly separated).
pub fn play(app: &mut App, ui: &mut egui::Ui) {
    ui_states::banner(app, ui);
    header(
        ui,
        "启动设置",
        "所有改动自动保存并与游戏内 F1/F2/F3 双向同步。新手只需看「基础画质」，其余保持默认即可。",
    );
    ui_options::page(app, ui);
}

/// The confirmation window of the cache clean.
pub fn confirm_clean(app: &mut App, ctx: &egui::Context) {
    if !app.confirm_clean {
        return;
    }
    let target = app
        .cache_dir
        .as_ref()
        .map_or("未知目录".to_string(), |d| d.display().to_string());
    let mut close = false;
    theme::glass_modal(ctx, "confirm-clean-modal", "清除着色器缓存？", 460.0, 260.0, |ui| {
        ui.add(egui::Label::new(tokens::body(format!("将删除 {target}。"))).wrap());
        ui.add_space(tokens::XS);
        ui.add(
            egui::Label::new(tokens::muted(
                "下次启动将重新编译着色器，可能需要几分钟。游戏存档会保留。",
            ))
            .wrap(),
        );
        ui.add_space(tokens::M);
        ui.horizontal(|ui| {
            if widgets::glow_button(ui, true, "删除缓存", vec2(120.0, 36.0), false).clicked() {
                app.clean_cache();
            }
            if widgets::secondary_button(ui, true, "取消").clicked() {
                close = true;
            }
        });
    });
    if close {
        app.confirm_clean = false;
    }
}

/// The XG library row of the launch card.
pub fn xg_row(app: &mut App, ui: &mut egui::Ui) {
    ui.label(tokens::body("XG 库（可选，使用你自己的 xg_xs.dll）"));
    ui.horizontal(|ui| {
        let room = (ui.available_width() - 120.0).max(160.0);
        ui.add(egui::TextEdit::singleline(&mut app.settings.xg_dll).desired_width(room));
        if widgets::secondary_button(ui, true, "浏览…").clicked() {
            app.pick_xg_library();
        }
    });
    ui.horizontal(|ui| {
        ui.radio_value(&mut app.settings.xg_mode, XgMode::Real, "使用原库");
        ui.radio_value(&mut app.settings.xg_mode, XgMode::Compare, "对比模式");
    });
}

/// The plan of the launch: whether it can be made, for the advanced panel.
pub fn plan_lines(app: &App) -> Option<Vec<String>> {
    let profile = app.profile().clone();
    session::make_plan(
        &app.settings,
        &app.repo_or_empty(),
        app.victory_exe.as_deref(),
        &profile,
    )
    .ok()
    .map(|plan| crate::env::describe(&plan.env))
}
