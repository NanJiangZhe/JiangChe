//! 「修改器」页：游戏内修改器 GHST 修改器 中文版（larp 原生适配版）的总开关、
//! 快捷配置、操作指南与目录入口。

use eframe::egui::{RichText, Ui};

use crate::app::App;
use crate::widgets::Status;
use crate::{theme, tokens, widgets};

pub fn page(app: &mut App, ui: &mut Ui) {
    let game = app.settings.game_path();
    let root = crate::picker::launcher_dir();
    app.mods.poll_import();
    app.mods.refresh_if_stale(game.as_deref(), root.as_deref());
    app.subtitles.refresh_if_stale(root.as_deref());

    header(ui);
    ui.add_space(tokens::M);
    status_row(app, ui);
    ui.add_space(tokens::M);

    // 分栏导航：统一采用 Apple Tahoe Segmented Control
    if let Some(picked) = widgets::segmented_tabs(
        ui,
        &[
            (0_u8, "游戏内修改器（Menyoo / GHST）"),
            (1_u8, "电台 / 歌词实时字幕（GtaSub）"),
            (2_u8, "功能速查与说明"),
        ],
        app.mods_subtab,
    ) {
        app.mods_subtab = picked;
    }
    ui.add_space(tokens::M);

    match app.mods_subtab {
        0 => {
            controls_card(app, ui);
        }
        1 => {
            subtitles_card(app, ui, root.as_deref());
        }
        _ => {
            features_card(ui);
            ui.add_space(tokens::M);
            about_card(ui);
        }
    }
    ui.add_space(16.0);
}

/// 独立顶部栏「Mod」页：专门管理 `mods\` 目录下的第三方原生 `.dll` 模组（导入 / 单独开关 / 删除 / 纯净启动）。
pub fn custom_mods_page(app: &mut App, ui: &mut Ui) {
    let game = app.settings.game_path();
    let root = crate::picker::launcher_dir();
    app.mods.poll_import();
    app.mods.refresh_if_stale(game.as_deref(), root.as_deref());

    // 支持直接将 .zip / .dll / .asi 或整个 Mod 文件夹拖入窗口一键安装
    let dropped: Vec<std::path::PathBuf> = ui.ctx().input(|i| {
        i.raw
            .dropped_files
            .iter()
            .filter_map(|f| f.path.clone())
            .collect()
    });
    if !dropped.is_empty() {
        app.mods.import_custom_mods(&dropped);
    }

    crate::ui_pages::header(
        ui,
        "Mod 模组管理",
        "小白式一键安装：支持直接把 .zip 压缩包、.dll / .asi 文件或已解压的 Mod 文件夹拖进本窗口，或点下方按钮自动解压安装到 mods\\ 目录。",
    );

    let custom_total = app.mods.custom_mods.iter().filter(|m| !m.builtin).count();
    let custom_enabled = app
        .mods
        .custom_mods
        .iter()
        .filter(|m| !m.builtin && m.enabled)
        .count();
    let paused = app.settings.options.disable_all_custom_mods;

    ui.horizontal_wrapped(|ui| {
        widgets::chip(
            ui,
            if custom_enabled > 0 && !paused {
                Status::Good
            } else {
                Status::Warn
            },
            &format!("已启用自定义 Mod：{custom_enabled} / {custom_total}"),
            "启动游戏时引擎将自动扫描并加载 mods\\ 下所有启用的 .dll 模组",
        );
        ui.add_space(tokens::S);
        widgets::chip(
            ui,
            if paused { Status::Warn } else { Status::Good },
            if paused {
                "纯净模式：已临时禁用全部自定义 Mod"
            } else {
                "原生 Mod 加载器：已就绪"
            },
            "开启纯净模式后，仅关闭第三方自定义 Mod（不影响内置修改器选择）",
        );
    });
    ui.add_space(tokens::M);

    netease_radio_card(app, ui, root.as_deref());
    ui.add_space(tokens::M);
    custom_mods_card(app, ui);
    ui.add_space(96.0);
}

/// 独立 Bento 液态玻璃卡片：网易云车载电台（NetEaseRadio v0.1.0 + ViceHook.dll）。
fn netease_radio_card(app: &mut App, ui: &mut Ui, root: Option<&std::path::Path>) {
    theme::card(ui, |ui| {
        widgets::bento_header(
            ui,
            "网易云车载电台（NetEaseRadio）",
            "无需开网易云客户端 · 本地网页扫码登录（127.0.0.1:16380）· 进游戏上车听自己歌单",
        );
        let Some(root) = root else {
            ui.label(tokens::muted("未定位到启动器目录。"));
            return;
        };
        let present = crate::mods::netease_radio_present(root);
        let vh_ok = crate::mods::netease_radio_vicehook_ready(root);
        let mut enabled = crate::mods::netease_radio_enabled(root);
        let logged_in = crate::mods::netease_radio_logged_in(root);

        ui.horizontal_wrapped(|ui| {
            widgets::chip(
                ui,
                if present && enabled { Status::Good } else { Status::Warn },
                if !present {
                    "未检测到 NetEaseRadio.asi"
                } else if enabled {
                    "网易云电台：已启用"
                } else {
                    "网易云电台：已停用"
                },
                "位于 mods\\NetEaseRadio.asi，由 ViceHook.dll 自动加载",
            );
            widgets::chip(
                ui,
                if vh_ok { Status::Good } else { Status::Bad },
                if vh_ok {
                    "ViceHook.dll：已就绪"
                } else {
                    "缺少 ViceHook.dll"
                },
                "NetEaseRadio 仅依赖轻量 ViceHook.dll（无需完整 Kerosene）",
            );
            widgets::chip(
                ui,
                if logged_in { Status::Good } else { Status::Warn },
                if logged_in {
                    "网易云账号：已保存 Cookie"
                } else {
                    "网易云账号：未扫码登录"
                },
                "登录 Cookie 仅存在本地 mods\\NetEaseRadio\\cookie.txt，进游戏自动续登",
            );
        });
        ui.add_space(tokens::S);

        // 子卡 1：开关 + 一键打开网页扫码登录控制台
        theme::bento_tile(ui, theme::BentoTint::Peach, |ui| {
            ui.horizontal_wrapped(|ui| {
                if present && widgets::toggle(ui, &mut enabled) {
                    match crate::mods::set_netease_radio_enabled(root, enabled) {
                        Ok(()) => {
                            app.mods.custom_mods = crate::mods::scan_custom_mods(root);
                            app.notice = Some(if enabled {
                                "已启用网易云车载电台（下次启动游戏生效）。".to_string()
                            } else {
                                "已停用网易云车载电台。".to_string()
                            });
                        }
                        Err(err) => app.notice = Some(err),
                    }
                }
                ui.label(
                    RichText::new(if enabled { "启用网易云车载电台" } else { "已停用网易云车载电台" })
                        .size(tokens::BODY)
                        .strong()
                        .color(theme::text()),
                );
                ui.add_space(tokens::S);
                if widgets::pill(ui, true, "打开网页扫码登录控制台") {
                    match crate::mods::launch_netease_web_console(root) {
                        Ok(()) => {
                            app.notice = Some(
                                "已启动本地扫码控制台（http://127.0.0.1:16380），请用手机网易云 App 扫码登录。".to_string(),
                            );
                        }
                        Err(err) => app.notice = Some(err),
                    }
                }
                if logged_in && widgets::pill(ui, false, "清除登录 Cookie") {
                    match crate::mods::clear_netease_cookie(root) {
                        Ok(()) => app.notice = Some("已清除本地网易云登录 Cookie，可重新扫码切换账号。".to_string()),
                        Err(err) => app.notice = Some(err),
                    }
                }
                if widgets::pill(ui, false, "打开电台目录") {
                    let dir = crate::mods::netease_radio_dir(root);
                    let _ = std::fs::create_dir_all(&dir);
                    let _ = std::process::Command::new("explorer.exe").arg(&dir).spawn();
                }
            });
        });
        ui.add_space(6.0);

        // 子卡 2：音质与下车自动暂停 + 快捷键说明
        let (mut quality, mut pause_on_exit) = crate::mods::read_netease_config(root);
        let mut cfg_changed = false;
        theme::bento_tile(ui, theme::BentoTint::Sky, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("默认音质：")
                        .size(tokens::CAPTION + 0.5)
                        .strong()
                        .color(theme::text()),
                );
                for (q, label) in [(0u8, "标准 128k"), (1u8, "高品 320k"), (2u8, "无损 FLAC")] {
                    if widgets::pill(ui, quality == q, label) && quality != q {
                        quality = q;
                        cfg_changed = true;
                    }
                }
                ui.add_space(tokens::M);
                if widgets::toggle(ui, &mut pause_on_exit) {
                    cfg_changed = true;
                }
                ui.label(
                    RichText::new("下车自动暂停")
                        .size(tokens::CAPTION + 0.5)
                        .color(theme::text()),
                );
            });
            ui.add_space(6.0);
            ui.label(
                RichText::new(
                    "使用说明：上车后将游戏原版电台切至「关闭」即自动播放网易云歌单；游戏内按 F5（手柄 RB+十字键左）呼出中文电台菜单，Alt+P 播放/暂停，Alt+←/→ 切歌。",
                )
                .size(tokens::CAPTION)
                .color(theme::text_muted()),
            );
        });
        if cfg_changed {
            match crate::mods::write_netease_config(root, quality, pause_on_exit) {
                Ok(()) => app.notice = Some("已保存网易云车载电台配置到 mods\\NetEaseRadio\\config.ini。".to_string()),
                Err(err) => app.notice = Some(err),
            }
        }
    });
}

fn custom_mods_card(app: &mut App, ui: &mut Ui) {
    theme::card(ui, |ui| {
        ui.label(tokens::subtitle("第三方 Mod 模组列表（mods\\）"));
        ui.add_space(tokens::XS);
        ui.label(
            RichText::new(
                "小白式一键安装：支持直接把 .zip 模组压缩包、.dll / .asi 文件或整个 Mod 文件夹拖进本窗口，或点下方按钮自动解压并保留配套 .ini 配置文件；每个模组均可独立开关或删除。",
            )
            .color(theme::text_muted())
            .size(tokens::CAPTION),
        );
        ui.add_space(tokens::S);

        ui.horizontal_wrapped(|ui| {
            if widgets::glow_button(
                ui,
                app.mods.root.is_some(),
                "+ 一键导入 Mod（ZIP / DLL / ASI）",
                eframe::egui::vec2(236.0, 34.0),
                false,
            )
            .clicked()
            {
                app.mods.open_import_dialog();
            }
            ui.add_space(tokens::S);
            if widgets::secondary_button(ui, app.mods.root.is_some(), "导入 Mod 文件夹…").clicked() {
                app.mods.open_import_folder_dialog();
            }
            ui.add_space(tokens::S);
            if widgets::secondary_button(ui, app.mods.root.is_some(), "打开 mods 目录").clicked()
                && let Some(root) = &app.mods.root
            {
                let dir = crate::mods::mods_dir(root);
                let _ = std::fs::create_dir_all(&dir);
                crate::app_update::open_url(&dir.display().to_string());
            }
            ui.add_space(tokens::S);
            if widgets::secondary_button(ui, app.mods.root.is_some(), "刷新列表").clicked() {
                let game = app.settings.game_path();
                let root = crate::picker::launcher_dir();
                app.mods.refresh(game.as_deref(), root.as_deref());
            }
        });

        ui.add_space(tokens::S);
        ui.horizontal(|ui| {
            widgets::toggle(ui, &mut app.settings.options.disable_all_custom_mods);
            ui.add_space(tokens::S);
            ui.label(
                RichText::new("纯净启动：临时禁用全部第三方自定义 Mod（排错闪退时可一键开启）")
                    .color(if app.settings.options.disable_all_custom_mods {
                        theme::warn()
                    } else {
                        theme::text_muted()
                    })
                    .size(tokens::BODY),
            );
        });

        if let Some((msg, ok)) = &app.mods.status {
            ui.add_space(tokens::S);
            ui.label(
                RichText::new(msg)
                    .color(if *ok { theme::good() } else { theme::warn() })
                    .size(tokens::CAPTION),
            );
        }

        ui.add_space(tokens::M);
        let list = app.mods.custom_mods.clone();
        if list.is_empty() {
            ui.label(
                RichText::new("mods\\ 目录下暂无 DLL 模组。点击上方「+ 导入自定义 DLL 模组」即可一键安装。")
                    .color(theme::text_muted())
                    .size(tokens::BODY),
            );
        } else {
            let mut toggle_idx: Option<usize> = None;
            let mut delete_idx: Option<usize> = None;
            for (idx, item) in list.iter().enumerate() {
                let kb = item.size as f64 / 1024.0;
                let size_str = if kb >= 1024.0 {
                    format!("{:.2} MB", kb / 1024.0)
                } else {
                    format!("{kb:.0} KB")
                };
                ui.horizontal_wrapped(|ui| {
                    if item.builtin {
                        widgets::chip(
                            ui,
                            if item.enabled { Status::Good } else { Status::Warn },
                            if item.enabled { "内置·启用" } else { "内置·禁用" },
                            "由「修改器 / 联机」专页托管",
                        );
                    } else {
                        let mut en = item.enabled;
                        widgets::toggle(ui, &mut en);
                        if en != item.enabled {
                            toggle_idx = Some(idx);
                        }
                    }
                    ui.add_space(tokens::XS);
                    ui.label(
                        RichText::new(&item.name)
                            .strong()
                            .color(if item.enabled { theme::text() } else { theme::text_muted() })
                            .size(tokens::BODY),
                    );
                    ui.label(
                        RichText::new(format!("({size_str})"))
                            .color(theme::text_muted())
                            .size(tokens::CAPTION),
                    );
                    if !item.builtin {
                        ui.add_space(tokens::S);
                        let confirm_id = eframe::egui::Id::new("custom_mod_del_confirm");
                        let armed: Option<String> = ui.ctx().data(|d| d.get_temp(confirm_id));
                        let is_armed = armed.as_deref() == Some(item.name.as_str());
                        if is_armed {
                            if widgets::secondary_button(ui, true, "确认删除?").clicked() {
                                ui.ctx().data_mut(|d| d.remove_temp::<String>(confirm_id));
                                delete_idx = Some(idx);
                            }
                            if widgets::pill(ui, false, "取消") {
                                ui.ctx().data_mut(|d| d.remove_temp::<String>(confirm_id));
                            }
                        } else if widgets::secondary_button(ui, true, "删除").clicked() {
                            ui.ctx().data_mut(|d| d.insert_temp(confirm_id, item.name.clone()));
                        }
                    }
                });
                ui.add_space(tokens::XS);
            }
            if let Some(i) = toggle_idx {
                app.mods.toggle_custom_mod(i);
            }
            if let Some(i) = delete_idx {
                app.mods.delete_custom_mod(i);
            }
        }
    });
}

fn subtitles_card(app: &mut App, ui: &mut Ui, root: Option<&std::path::Path>) {
    let check = app.subtitles.check;
    let busy = app.subtitles.busy;
    theme::card(ui, |ui| {
        ui.label(tokens::subtitle(
            "电台 / 歌词 / 路人 / 警频实时字幕（GtaSub v1.5 + Veyra GameSub）",
        ));
        ui.add_space(tokens::XS);
        ui.label(
            RichText::new(
                "可选组件（不占主包体积）：集成开源 GtaSub v1.5 预装引擎包（免 pip 编译、零依赖报错），支持车载电台/播客、卡拉 OK 式逐句双语歌词、路人/电话对白与警用频道。随游戏自动启动与退出，托盘右键可自由微调字号与位置。",
            )
            .color(theme::text_muted())
            .size(tokens::CAPTION),
        );
        ui.add_space(tokens::S);

        // 状态芯片
        ui.horizontal_wrapped(|ui| {
            widgets::chip(
                ui,
                if check.runtime { Status::Good } else { Status::Warn },
                if check.runtime {
                    "GtaSub v1.5 已安装"
                } else {
                    "未安装引擎"
                },
                "data\\gamesub\\GtaSub.exe 与预装 GameSub 运行时",
            );
            ui.add_space(tokens::S);
            widgets::chip(
                ui,
                if check.any_db() { Status::Good } else { Status::Warn },
                if check.any_db() {
                    "字幕库已就绪"
                } else {
                    "未下载字幕库"
                },
                "至少安装一个官方字幕库（推荐电台库）即可启用",
            );
        });

        ui.add_space(tokens::S);

        // 启用开关 + 显示位置 + 双语切换
        ui.horizontal(|ui| {
            widgets::toggle(ui, &mut app.settings.subtitles_enabled);
            ui.add_space(tokens::S);
            ui.label(
                RichText::new(if app.settings.subtitles_enabled {
                    if check.ready() {
                        "已开启：启动游戏时自动运行本地音频识别并在游戏画面内绘制字幕"
                    } else {
                        "已开启（请先完成下方「步骤 1」运行时安装与「步骤 2」字幕库下载）"
                    }
                } else {
                    "未开启：启动游戏时不运行字幕识别（零后台占用）"
                })
                .color(if app.settings.subtitles_enabled && !check.ready() {
                    theme::warn()
                } else {
                    theme::text_muted()
                })
                .size(tokens::BODY),
            );
        });

        ui.add_space(tokens::XS);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("显示位置：").color(theme::text_muted()).size(tokens::CAPTION));
            if ui
                .selectable_label(app.settings.subtitles_top, "顶部居中（推荐，不挡剧情字幕）")
                .clicked()
            {
                app.settings.subtitles_top = true;
            }
            if ui
                .selectable_label(!app.settings.subtitles_top, "底部居中")
                .clicked()
            {
                app.settings.subtitles_top = false;
            }
            ui.add_space(tokens::M);
            ui.label(RichText::new("字幕语言：").color(theme::text_muted()).size(tokens::CAPTION));
            if ui
                .selectable_label(app.settings.subtitles_bilingual, "中英双语")
                .clicked()
            {
                app.settings.subtitles_bilingual = true;
            }
            if ui
                .selectable_label(!app.settings.subtitles_bilingual, "仅中文")
                .clicked()
            {
                app.settings.subtitles_bilingual = false;
            }
        });

        ui.add_space(tokens::S);

        // 步骤 1：运行时安装
        ui.horizontal_wrapped(|ui| {
            let btn_label = if check.runtime {
                "重装 / 更新 GtaSub v1.5.6 与引擎包"
            } else {
                "步骤 1：一键安装 GtaSub v1.5.6 + 预装引擎包 (97.9 MB · 免 pip)"
            };
            if ui
                .add_enabled(!busy && root.is_some(), eframe::egui::Button::new(btn_label))
                .clicked()
                && let Some(dir) = root
            {
                app.subtitles.install_runtime(dir.to_path_buf());
            }
            if let Some(dir) = root {
                let gs_dir = crate::subtitles::gamesub_root(dir);
                if ui.button("打开字幕目录").clicked() {
                    let _ = std::fs::create_dir_all(&gs_dir);
                    let _ = std::process::Command::new("explorer").arg(&gs_dir).spawn();
                }
                if ui.button("重新检测目录").clicked() {
                    app.subtitles.force_refresh(Some(dir));
                }
                if ui.button("百度网盘（国内镜像 / 警频库）").clicked() {
                    crate::app_update::open_url(crate::subtitles::GTASUB_PAN_URL);
                }
            }
        });

        ui.add_space(tokens::XS);

        // 步骤 2：四库按需下载（支持手动解压到任意子目录自动识别）
        ui.label(
            RichText::new("步骤 2：按需下载官方字幕库（来源：k1447266100-alt/GtaSub v1.5.6 · 支持手动放入/子目录自动识别，网盘提取码 9qgw）")
                .color(theme::text_muted())
                .size(tokens::CAPTION),
        );
        ui.add_space(tokens::XS);
        ui.horizontal_wrapped(|ui| {
            for kind in crate::subtitles::DbKind::ALL {
                let installed = check.has_db(kind);
                let text = if installed {
                    format!("已安装 · {}", kind.label())
                } else {
                    format!("下载 {}", kind.label())
                };
                if ui
                    .add_enabled(!busy && root.is_some(), eframe::egui::Button::new(text))
                    .clicked()
                    && let Some(dir) = root
                {
                    app.subtitles.install_db(dir.to_path_buf(), kind);
                }
            }
        });

        if let Some((msg, ok)) = &app.subtitles.status {
            ui.add_space(tokens::S);
            ui.label(
                RichText::new(msg)
                    .color(if *ok { theme::good() } else { theme::bad() })
                    .size(tokens::CAPTION),
            );
        }
    });
}

fn header(ui: &mut Ui) {
    ui.label(tokens::title("游戏内修改器（GHST / Menyoo DX12 互斥单选）"));
    ui.add_space(tokens::XS);
    ui.label(
        RichText::new(
            "内置两款中文修改器：GHST（F4 · 默认推荐）与 Menyoo DX12（Insert · 中文默认，DX12 画面叠加）。\n\
             下方自动单选切换，未选中的修改器会自动禁用为 .disabled（包含 Menyoo 的 bin\\dxgi.dll），避免 Hook 冲突。",
        )
        .color(theme::text_muted())
        .size(tokens::BODY),
    );
}

fn status_row(app: &mut App, ui: &mut Ui) {
    use crate::mods::TrainerMode;
    let check = app.mods.check;
    let mode = app.settings.trainer_mode;
    let ready = check.ready_for(mode);
    ui.horizontal_wrapped(|ui| {
        widgets::chip(
            ui,
            if check.dll { Status::Good } else { Status::Bad },
            if check.dll {
                "GHST (F4) 已就绪"
            } else {
                "缺少 GHST"
            },
            "mods\\ghst-trainer.dll（或其 .disabled 文件）",
        );
        ui.add_space(tokens::S);
        widgets::chip(
            ui,
            if check.menyoo {
                Status::Good
            } else {
                Status::Warn
            },
            if check.menyoo {
                "Menyoo DX12 (Insert) 已就绪"
            } else {
                "未放置 Menyoo"
            },
            "bin\\dxgi.dll（或其 .disabled）与 bin\\menyooStuff\\rvas.json",
        );
        ui.add_space(tokens::S);
        widgets::chip(
            ui,
            if mode == TrainerMode::Off {
                Status::Warn
            } else if ready {
                Status::Good
            } else {
                Status::Bad
            },
            &format!("当前呼出键：{}", mode.hotkey()),
            "进游戏后按对应按键呼出修改器菜单",
        );
    });

    if !ready {
        ui.add_space(tokens::XS);
        let missing = match mode {
            TrainerMode::Ghst => "mods\\ghst-trainer.dll",
            TrainerMode::Menyoo => "bin\\dxgi.dll 或 bin\\menyooStuff\\rvas.json",
            TrainerMode::Off => "",
        };
        ui.label(
            RichText::new(format!(
                "缺少文件：{missing}（请确认整合包已完整解压，且未被杀毒软件误杀隔离）。"
            ))
            .color(theme::bad())
            .size(tokens::CAPTION),
        );
    }

    if let Some((text, ok)) = &app.mods.status {
        ui.add_space(tokens::S);
        ui.label(
            RichText::new(text)
                .color(if *ok { theme::good() } else { theme::bad() })
                .size(tokens::CAPTION),
        );
    }

    ui.add_space(tokens::S);
    ui.horizontal_wrapped(|ui| {
        for choice in [
            TrainerMode::Ghst,
            TrainerMode::Menyoo,
            TrainerMode::Off,
        ] {
            let selected = app.settings.trainer_mode == choice;
            if ui.selectable_label(selected, choice.label()).clicked() && !selected {
                app.settings.trainer_mode = choice;
                app.settings.mods_enabled = choice != TrainerMode::Off;
                if let Some(root) = app.mods.root.clone() {
                    match crate::mods::sync_trainer_files(&root, choice) {
                        Ok(()) => {
                            let tip = format!(
                                "已切换为「{}」（已自动同步 mods\\ 状态）。",
                                choice.label()
                            );
                            app.mods.status = Some((tip, true));
                        }
                        Err(e) => {
                            app.mods.status = Some((format!("切换修改器状态失败：{e}"), false));
                        }
                    }
                    let gd = app.mods.game_dir.clone();
                    app.mods.refresh(gd.as_deref(), Some(&root));
                }
            }
        }
    });
    if app.settings.trainer_mode == TrainerMode::Menyoo {
        ui.add_space(tokens::XS);
        ui.label(
            RichText::new("Menyoo DX12：进游戏按 Insert 呼出中文菜单，F6 传送至导航点，Ctrl+F7 热重载配置（已自动禁用 GHST，预编译时亦自动隔离 bin\\dxgi.dll）。")
                .color(theme::accent())
                .size(tokens::CAPTION),
        );
    }
}

fn controls_card(app: &mut App, ui: &mut Ui) {
    theme::card(ui, |ui| {
        ui.label(tokens::subtitle("修改器配置与快捷入口"));
        ui.add_space(tokens::XS);
        ui.label(
            RichText::new(
                "以下开关直接读写 mods\\ghst-trainer.ini（下次启动游戏生效）；小键盘 9 个直触快捷键已全部关闭，避免误触。",
            )
            .color(theme::text_muted())
            .size(tokens::CAPTION),
        );
        ui.add_space(tokens::S);

        // 1. 金额功能（[risky] money）
        let mut money = app.mods.money_enabled;
        ui.horizontal(|ui| {
            widgets::toggle(ui, &mut money);
            ui.add_space(tokens::S);
            ui.label(
                RichText::new("开启「玩家 > 金额」修改页（[risky] money = yes，修改金钱前建议先备份存档）")
                    .color(if money { theme::warn() } else { theme::text_muted() })
                    .size(tokens::BODY),
            );
        });
        if money != app.mods.money_enabled {
            app.mods.set_money_enabled(money);
        }

        ui.add_space(tokens::S);

        // 2. 任务补丁（[trainer] mission_patches）
        let mut mission = app.mods.mission_patches;
        ui.horizontal(|ui| {
            widgets::toggle(ui, &mut mission);
            ui.add_space(tokens::S);
            ui.label(
                RichText::new("开启任务兼容补丁（[trainer] mission_patches = yes，推荐保持开启）")
                    .color(theme::text_muted())
                    .size(tokens::BODY),
            );
        });
        if mission != app.mods.mission_patches {
            app.mods.set_mission_patches(mission);
        }

        ui.add_space(tokens::M);
        ui.horizontal_wrapped(|ui| {
            if widgets::secondary_button(ui, app.mods.root.is_some(), "打开 mods 目录").clicked()
                && let Some(root) = &app.mods.root
            {
                let dir = crate::mods::mods_dir(root);
                let _ = std::fs::create_dir_all(&dir);
                crate::app_update::open_url(&dir.display().to_string());
            }
            ui.add_space(tokens::S);
            let ini_exists = app
                .mods
                .root
                .as_deref()
                .is_some_and(|root| crate::mods::config_path(root).is_file());
            if widgets::secondary_button(ui, ini_exists, "编辑 ghst-trainer.ini").clicked()
                && let Some(root) = &app.mods.root
            {
                let ini = crate::mods::config_path(root);
                crate::app_update::open_url(&ini.display().to_string());
            }
            ui.add_space(tokens::S);
            let log_exists = app
                .mods
                .root
                .as_deref()
                .is_some_and(|root| crate::mods::log_path(root).is_file());
            if widgets::secondary_button(ui, log_exists, "查看运行日志").clicked()
                && let Some(root) = &app.mods.root
            {
                let log = crate::mods::log_path(root);
                crate::app_update::open_url(&log.display().to_string());
            }
            if let Some((_, size)) = &app.mods.legacy_viper {
                let mb = *size as f64 / (1024.0 * 1024.0);
                ui.add_space(tokens::S);
                if widgets::secondary_button(
                    ui,
                    true,
                    &format!("清理旧版 VIper 副本（释放 {mb:.0} MB）"),
                )
                .clicked()
                {
                    app.mods.clean_legacy_viper();
                }
            }
        });
    });
}

fn features_card(ui: &mut Ui) {
    const ITEMS: [(&str, &str); 8] = [
        ("玩家与金额", "无敌、通缉等级/永不通缉、体力与状态控制，及「玩家 > 金额」余额修改"),
        ("角色与同伴", "切换角色模型、生成同伴，支持直接输入英文原名或模型 ID 实时筛选"),
        ("武器与弹药", "全武器发放、弹药补充与武器相关修改，名称采用游戏官方简中译名"),
        ("载具 / 船只 / 飞机", "刷车、刷船、刷飞机三大分类，长列表支持 ← → 翻页与打字筛选"),
        ("传送系统", "常用地标传送与标点传送，快速移动至地图各处"),
        ("世界与环境", "时间、天气与世界状态调整"),
        ("键盘操作", "F4 开关菜单；↑↓/小键盘 8、2 选择；←→/4、6 调值翻页；Enter/5 确认；Backspace/0 返回；Tab/Shift+Tab 切标签"),
        ("手柄操作", "方向键移动，A 确认，B 返回，LB / RB 切换顶部 9 个标签页，Y 跳到首字母分组"),
    ];

    theme::card(ui, |ui| {
        ui.label(tokens::subtitle("9 大功能标签与操作速查"));
        ui.add_space(tokens::XS);
        ui.label(
            RichText::new("顶部共 9 个标签页：玩家、角色、武器、载具、船只、飞机、传送、世界、设置。")
                .color(theme::text_muted())
                .size(tokens::CAPTION),
        );
        ui.add_space(tokens::M);
        ui.columns(2, |columns| {
            for (i, (title, desc)) in ITEMS.iter().enumerate() {
                let col = &mut columns[i % 2];
                col.vertical(|ui| {
                    ui.label(RichText::new(*title).size(tokens::BODY).color(theme::text()));
                    ui.label(
                        RichText::new(*desc)
                            .size(tokens::CAPTION)
                            .color(theme::text_muted()),
                    );
                });
                col.add_space(tokens::S);
            }
        });
    });
}

fn about_card(ui: &mut Ui) {
    theme::card(ui, |ui| {
        ui.label(tokens::subtitle("关于与使用提示"));
        ui.add_space(tokens::S);
        ui.label(
            RichText::new(
                "GHST 修改器 中文版基于 ghstace/ghst-trainer（GPL-3.0 开源协议）适配 larp 引擎并完成汉化。\n\
                 • 列表筛选技巧：虽然界面显示的是官方中文译名，但打字筛选请按英文原名或模型 ID 输入（如 Buffalo、Duke、Kalinga），按 Esc 清空筛选。\n\
                 • 快捷键恢复：如需恢复小键盘直触热键，点上方「编辑 ghst-trainer.ini」将对应项从 off 改为按键名（如 spawn_vehicle = f8），重启游戏生效。\n\
                 • 若按 F4 无反应：请确认已开启上方总开关、mods\\ghst-trainer.dll 未被杀软隔离，并彻底重启游戏后重试。",
            )
            .color(theme::text_muted())
            .size(tokens::CAPTION),
        );
    });
}
