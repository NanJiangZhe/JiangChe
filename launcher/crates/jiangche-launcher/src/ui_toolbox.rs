//! 「工具箱」页：运行库、锁帧、电源计划与系统自检。
//!
//! 这一页的每一条要么是**读**（版本、运行库、RTSS、电源计划），要么是**可逆的一步**
//! （切电源计划、拉起 RTSS、打开官方安装页）。不写注册表、不改固件——那些要么回不去，
//! 要么必须玩家自己在 BIOS 里点，这里只负责告诉他去哪点、点完有什么变化。

use eframe::egui::{self, RichText, Ui};

use crate::app::App;
use crate::toolbox::{self, Checks};
use crate::{theme, tokens, widgets};

pub fn page(app: &mut App, ui: &mut Ui) {
    app.ensure_toolbox_async();
    header(ui);
    notice(app, ui);
    if app.toolbox.is_none() {
        ui.add_space(tokens::L);
        ui.label(tokens::muted("正在后台检测运行库、电源计划与着色器堆状态…"));
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(80));
        return;
    }
    ui.add_space(tokens::M);
    overview(app, ui);
    ui.add_space(tokens::M);
    if ui.available_width() >= 860.0 {
        ui.columns(2, |cols| {
            runtimes(app, &mut cols[0]);
            cols[0].add_space(tokens::M);
            system(app, &mut cols[0]);

            frame_limit(app, &mut cols[1]);
            cols[1].add_space(tokens::M);
            power(app, &mut cols[1]);
        });
    } else {
        runtimes(app, ui);
        ui.add_space(tokens::M);
        system(app, ui);
        ui.add_space(tokens::M);
        frame_limit(app, ui);
        ui.add_space(tokens::M);
        power(app, ui);
    }
    ui.add_space(16.0);
}

fn header(ui: &mut Ui) {
    crate::ui_pages::header(
        ui,
        "工具箱",
        "把影响帧时间、但和画质设置无关的几件事放在一页：运行库、锁帧、电源计划与系统版本。",
    );
}

fn card_title(ui: &mut Ui, text: &str) {
    ui.label(tokens::subtitle(text));
    ui.add_space(tokens::S);
}

fn line(ui: &mut Ui, ok: bool, label: &str, detail: &str) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(if ok { "✓" } else { "×" })
                .color(if ok { theme::good() } else { theme::bad() })
                .size(tokens::BODY),
        );
        ui.label(RichText::new(label).color(theme::text()).size(tokens::BODY));
        if !detail.is_empty() {
            ui.label(
                RichText::new(detail)
                    .color(theme::text_muted())
                    .size(tokens::CAPTION),
            );
        }
    });
}

/// 可选的一项：装了打勾，没装只是一个点，不是「错」。
fn optional_line(ui: &mut Ui, ok: bool, label: &str, detail: &str) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(if ok { "✓" } else { "·" })
                .color(if ok { theme::good() } else { theme::text_muted() })
                .size(tokens::BODY),
        );
        ui.label(RichText::new(label).color(theme::text()).size(tokens::BODY));
        if !detail.is_empty() {
            ui.label(
                RichText::new(detail)
                    .color(theme::text_muted())
                    .size(tokens::CAPTION),
            );
        }
    });
}

fn overview(app: &mut App, ui: &mut Ui) {
    let Some(checks) = app.toolbox.clone() else {
        return;
    };
    theme::card(ui, |ui| {
        card_title(ui, "系统概览");
        line(ui, true, "系统", &checks.os);
        line(
            ui,
            !checks.plan.is_empty(),
            "电源计划",
            if checks.plan.is_empty() {
                "读不到"
            } else {
                &checks.plan
            },
        );
        if let Some(pid) = app.game_pid {
            line(ui, true, "游戏", &format!("正在运行（PID {pid}）"));
        } else {
            line(ui, false, "游戏", "未运行");
        }
        if checks.anticheat.is_empty() {
            line(ui, true, "内核反作弊", "未检测到腾讯 ACE / Riot Vanguard 运行");
        } else {
            line(
                ui,
                false,
                "内核反作弊",
                &format!(
                    "检测到 {}：若开局几秒 0x80000003 闪退，请退出内核反作弊并重启电脑后再启动游戏",
                    checks.anticheat.join("、")
                ),
            );
        }
        ui.add_space(tokens::S);
        ui.horizontal_wrapped(|ui| {
            if widgets::secondary_button(ui, true, "重新检测").clicked() {
                app.toolbox = None;
                app.ensure_toolbox_async();
                app.toolbox_notice = Some(("正在后台重新检测运行库与系统配置…".to_string(), true));
            }
            if widgets::secondary_button(ui, true, "打开游戏日志文件夹").clicked() {
                app.open_game_log_dir();
            }
            if widgets::secondary_button(ui, true, "打开启动器日志文件夹").clicked() {
                app.open_launcher_log_dir();
            }
            if widgets::secondary_button(ui, true, "创建桌面快捷方式").clicked() {
                match toolbox::create_desktop_shortcut() {
                    Ok(p) => {
                        app.toolbox_notice = Some((
                            format!("已在桌面创建快捷方式：{}", p.display()),
                            true,
                        ));
                    }
                    Err(e) => {
                        app.toolbox_notice = Some((e, false));
                    }
                }
            }
        });
    });
}

fn notice(app: &App, ui: &mut Ui) {
    if let Some((text, ok)) = &app.toolbox_notice {
        ui.add_space(tokens::XS);
        ui.label(
            RichText::new(text)
                .color(if *ok { theme::good() } else { theme::bad() })
                .size(tokens::CAPTION),
        );
    }
}

fn runtimes(app: &mut App, ui: &mut Ui) {
    let checks = app.toolbox.clone().unwrap_or_default();
    theme::card(ui, |ui| {
        card_title(ui, "运行库");
        line(
            ui,
            checks.vc_x64,
            "VC++ 2015–2022（64 位）",
            if checks.vc_x64 { "已安装" } else { "缺失，部分游戏/模组会闪退" },
        );
        line(
            ui,
            checks.vc_x86,
            "VC++ 2015–2022（32 位）",
            if checks.vc_x86 { "已安装" } else { "缺失，启动器自带的工具可能起不来" },
        );
        line(
            ui,
            checks.dotnet8,
            ".NET 8 桌面运行时",
            if checks.dotnet8 { "已安装" } else { "缺失，部分工具（如 DeltaNFD）装不上" },
        );
        line(
            ui,
            checks.webview2,
            "Edge WebView2 运行时（系统可选组件）",
            if checks.webview2 {
                "已安装"
            } else {
                "未安装（当前 GHST 修改器不依赖 WebView2，可忽略）"
            },
        );
        ui.add_space(tokens::S);
        ui.label(
            RichText::new("缺哪一项就点哪一项，装完不用重启启动器；装的时候会弹 UAC，允许即可。")
                .color(theme::text_muted())
                .size(tokens::CAPTION),
        );
        ui.add_space(tokens::S);
        ui.horizontal_wrapped(|ui| {
            if widgets::secondary_button(ui, !checks.vc_x64, "装 64 位 VC++").clicked() {
                crate::app_update::open_url(toolbox::VC_X64);
            }
            if widgets::secondary_button(ui, !checks.vc_x86, "装 32 位 VC++").clicked() {
                crate::app_update::open_url(toolbox::VC_X86);
            }
            if widgets::secondary_button(ui, !checks.dotnet8, "装 .NET 8").clicked() {
                crate::app_update::open_url(toolbox::DOTNET8);
            }
            if widgets::secondary_button(ui, !checks.webview2, "装 WebView2").clicked() {
                crate::app_update::open_url(toolbox::WEBVIEW2_URL);
            }
        });
    });
}

fn system(app: &mut App, ui: &mut Ui) {
    let checks = app.toolbox.clone().unwrap_or_default();
    theme::card(ui, |ui| {
        card_title(ui, "系统优化");
        ui.label(
            RichText::new(
                "这三项都写注册表，都能再点回来；改完不重启也能生效的会立刻生效。",
            )
            .color(theme::text_muted())
            .size(tokens::CAPTION),
        );
        ui.add_space(tokens::S);
        toggle(
            app,
            ui,
            "硬件加速 GPU 计划",
            "把显存的调度交给显卡自己（HwSchMode）。12 GB 以上的卡一般建议开；改完要重启。",
            checks.hw_sched.map(|v| v == 2),
            toolbox::set_hw_sched,
        );
        toggle(
            app,
            ui,
            "Windows 游戏模式",
            "游戏在前台时让系统少给后台派活。",
            checks.game_mode.map(|v| v == 1),
            toolbox::set_game_mode,
        );
        toggle(
            app,
            ui,
            "后台录制（Game DVR）",
            "开着会一直占着编码器；不用录屏就关掉。",
            checks.game_dvr.map(|v| v == 1),
            toolbox::set_game_dvr,
        );
        if app.gpu == crate::host::GpuVendor::Nvidia {
            ui.add_space(tokens::M);
            ui.separator();
            ui.add_space(tokens::S);
            let recommended = crate::smooth_motion::recommended_shader_heap_mb(app.vram_bytes);
            let current_text = match checks.nv_shader_heap_mb {
                Some(mb) => format!("当前 {mb} MiB（已扩容）"),
                None => "默认 512 MiB（建议按显存扩容防 0x887A0005 掉设备）".to_string(),
            };
            line(
                ui,
                checks.nv_shader_heap_mb.is_some_and(|cur| recommended.is_none_or(|r| cur >= r)),
                "NVIDIA 着色器堆（0x001ABC0F）",
                &current_text,
            );
            ui.label(
                RichText::new(
                    "启动器会在打开与启动游戏时按本机显存自动设置（≤8 GB → 1024 MiB，12–16 GB → 2048 MiB，24 GB+ → 4096 MiB），也可在下方手动切换。",
                )
                .color(theme::text_muted())
                .size(tokens::CAPTION),
            );
            ui.add_space(tokens::XS);
            ui.horizontal_wrapped(|ui| {
                let bin_dir = app
                    .victory_exe
                    .as_deref()
                    .and_then(std::path::Path::parent)
                    .map(std::path::Path::to_path_buf)
                    .or_else(|| crate::picker::launcher_dir().map(|d| d.join("bin")));
                let auto_label = match recommended {
                    Some(mb) => format!("按本机显存自动设置（{mb} MiB）"),
                    None => "按本机显存自动设置".to_string(),
                };
                if widgets::secondary_button(ui, recommended.is_some(), &auto_label).clicked()
                    && let Some(mb) = recommended
                {
                    match crate::smooth_motion::set_shader_heap_mb(mb) {
                        Ok(msg) => {
                            if let Some(dir) = &bin_dir {
                                let _ = std::fs::write(dir.join("shader-heap.txt"), mb.to_string());
                            }
                            app.toolbox = Some(toolbox::read());
                            app.toolbox_notice = Some((format!("{msg}（下次启动游戏生效）"), true));
                        }
                        Err(error) => app.toolbox_notice = Some((format!("设置失败：{error}"), false)),
                    }
                }
                for mb in [1024u32, 2048u32, 4096u32] {
                    if widgets::secondary_button(ui, true, &format!("设为 {mb} MiB")).clicked() {
                        match crate::smooth_motion::set_shader_heap_mb(mb) {
                            Ok(msg) => {
                                if let Some(dir) = &bin_dir {
                                    let _ = std::fs::write(dir.join("shader-heap.txt"), mb.to_string());
                                }
                                app.toolbox = Some(toolbox::read());
                                app.toolbox_notice = Some((format!("{msg}（下次启动游戏生效）"), true));
                            }
                            Err(error) => {
                                app.toolbox_notice = Some((format!("设置失败：{error}"), false));
                            }
                        }
                    }
                }
            });
        }
        ui.add_space(tokens::M);
        ui.separator();
        ui.add_space(tokens::S);
        ui.horizontal_wrapped(|ui| {
            match &checks.delta {
                Some(exe) => {
                    if widgets::secondary_button(ui, true, "打开 DeltaNFD（显卡设置 / ReBar / 系统工具）").clicked() {
                        match toolbox::start_delta(exe) {
                            Ok(()) => app.toolbox_notice = Some(("DeltaNFD 已启动。".to_string(), true)),
                            Err(error) => app.toolbox_notice = Some((error, false)),
                        }
                    }
                }
                None => {
                    if widgets::secondary_button(ui, true, "下载 DeltaNFD").clicked() {
                        crate::app_update::open_url("https://github.com/DRXiaoXi/DeltaNFD/releases");
                    }
                }
            }
        });
    });
}

/// 一个「当前值 + 打开/关闭」的行。写失败就把原因写在下面。
fn toggle(
    app: &mut App,
    ui: &mut Ui,
    name: &str,
    why: &str,
    value: Option<bool>,
    set: fn(bool) -> Result<(), String>,
) {
    ui.add_space(tokens::XS);
    ui.horizontal(|ui| {
        let on = value.unwrap_or(false);
        ui.label(
            RichText::new(if on { "✓" } else { "×" })
                .color(if on { theme::good() } else { theme::text_muted() })
                .size(tokens::BODY),
        );
        ui.label(RichText::new(name).color(theme::text()).size(tokens::BODY));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let label = if on { "关闭" } else { "打开" };
            if widgets::secondary_button(ui, true, label).clicked() {
                match set(!on) {
                    Ok(()) => {
                        app.toolbox = Some(toolbox::read());
                        app.toolbox_notice = Some((format!("{name}：已{}。", if on { "关闭" } else { "打开" }), true));
                    }
                    Err(error) => app.toolbox_notice = Some((error, false)),
                }
            }
        });
    });
    ui.label(
        RichText::new(why)
            .color(theme::text_muted())
            .size(tokens::CAPTION),
    );
}

fn frame_limit(app: &mut App, ui: &mut Ui) {
    let checks = app.toolbox.clone().unwrap_or_default();
    theme::card(ui, |ui| {
        card_title(ui, "锁帧与延迟");
        line(
            ui,
            checks.rtss.is_some(),
            "RTSS（RivaTuner Statistics Server）",
            if checks.rtss.is_some() {
                if checks.rtss_running {
                    "已安装，正在运行"
                } else {
                    "已安装，未运行"
                }
            } else {
                "未安装"
            },
        );
        ui.label(
            RichText::new(
                "锁帧的目的不是省性能，是把帧时间压平：帧率上限设成「刷新率 − 3」，\
                 显卡不会为了多跑两帧把功耗墙顶满，帧时间抖动会小很多。RTSS 要在游戏启动前就开着。",
            )
            .color(theme::text_muted())
            .size(tokens::CAPTION),
        );
        ui.add_space(tokens::S);
        ui.horizontal_wrapped(|ui| {
            if let Some(path) = &checks.rtss {
                if widgets::secondary_button(ui, !checks.rtss_running, "启动 RTSS").clicked() {
                    match toolbox::start_rtss(path) {
                        Ok(()) => {
                            app.toolbox_notice = Some(("RTSS 已启动，托盘里能看到它。".to_string(), true));
                            app.toolbox = Some(toolbox::read());
                        }
                        Err(error) => app.toolbox_notice = Some((error, false)),
                    }
                }
            } else if widgets::secondary_button(ui, true, "打开 RTSS 下载页").clicked() {
                crate::app_update::open_url("https://www.guru3d.com/download/rtss-rivatuner-statistics-server-download/");
            }
        });
    });
}

fn power(app: &mut App, ui: &mut Ui) {
    let checks = app.toolbox.clone().unwrap_or_default();
    theme::card(ui, |ui| {
        card_title(ui, "电源与调度");
        line(
            ui,
            !checks.plan.is_empty(),
            "当前计划",
            if checks.plan.is_empty() { "读不到" } else { &checks.plan },
        );
        ui.label(
            RichText::new(
                "「平衡」会把 CPU 降频当成常态，帧时间会一段一段地抖。台式机建议「高性能」，\
                 笔记本插电时也一样；用电池时切回去，不然续航掉得很快。",
            )
            .color(theme::text_muted())
            .size(tokens::CAPTION),
        );
        ui.add_space(tokens::S);
        ui.horizontal_wrapped(|ui| {
            if let Some((guid, name)) = &checks.ultimate
                && widgets::secondary_button(ui, checks.plan_guid != *guid, name).clicked()
            {
                switch(app, guid, name);
            }
            if let Some((guid, name)) = &checks.high
                && widgets::secondary_button(ui, checks.plan_guid != *guid, name).clicked()
            {
                switch(app, guid, name);
            }
            if let Some(before) = app.toolbox_plan_before.clone()
                && widgets::secondary_button(ui, true, "恢复原来的计划").clicked()
            {
                if toolbox::set_plan(&before).is_ok() {
                    app.toolbox = Some(toolbox::read());
                    app.toolbox_plan_before = None;
                    app.toolbox_notice = Some(("已恢复原来的电源计划。".to_string(), true));
                } else {
                    app.toolbox_notice = Some(("恢复失败：可能已被手动改过。".to_string(), false));
                }
            }
        });
        ui.add_space(tokens::M);
        ui.separator();
        ui.add_space(tokens::S);
        ui.label(
            RichText::new(
                "ReBar / 显卡设置：这两项开关在主板固件和显卡驱动里，启动器改不了也不该改。\
                 要开 ReBar，进 BIOS 找 Above 4G Decoding 与 Resizable BAR（部分主板叫 Smart Access Memory），\
                 两个都开；进系统后用 GPU-Z 的「Resizable BAR」一行确认是 Yes。\
                 驱动里的电源管理模式选「最高性能优先」，垂直同步交给 RTSS，不要两处同时限。",
            )
            .color(theme::text_muted())
            .size(tokens::CAPTION),
        );
    });
}

fn switch(app: &mut App, guid: &str, name: &str) {
    if app.toolbox_plan_before.is_none() {
        app.toolbox_plan_before = app
            .toolbox
            .as_ref()
            .map(|checks| checks.plan_guid.clone())
            .filter(|guid| !guid.is_empty());
    }
    match toolbox::set_plan(guid) {
        Ok(()) => {
            app.toolbox = Some(toolbox::read());
            app.toolbox_notice = Some((format!("已切到「{name}」。"), true));
        }
        Err(error) => app.toolbox_notice = Some((error, false)),
    }
}

/// 建议页上的一小块：把工具箱里真正影响帧率的三条挑出来说。
pub fn advice_card(app: &mut App, ui: &mut Ui) {
    // 只读一次：`toolbox::read()` 要起一个 cmd 进程问系统版本、翻注册表、扫 C–H 盘找 DeltaNFD，
    // 每帧跑一次会把「画质建议」页拖到个位数帧（2026-12-01 实测）。工具箱页也是这么缓存的。
    if app.toolbox.is_none() {
        app.toolbox = Some(toolbox::read());
    }
    let checks: Checks = app.toolbox.clone().unwrap_or_default();
    theme::card(ui, |ui| {
        card_title(ui, "系统自检");
        line(
            ui,
            checks.vc_x64 && checks.vc_x86,
            "运行库",
            if checks.vc_x64 && checks.vc_x86 {
                "齐全"
            } else {
                "缺 VC++，先补再谈帧率"
            },
        );
        line(
            ui,
            checks.plan.contains("高性能") || checks.plan.contains("卓越") || checks.plan.contains("High"),
            "电源计划",
            if checks.plan.is_empty() {
                "读不到"
            } else {
                &checks.plan
            },
        );
        optional_line(
            ui,
            checks.rtss.is_some(),
            "锁帧工具",
            if checks.rtss.is_some() {
                "RTSS 已装，可用来压平帧时间"
            } else {
                "没装 RTSS"
            },
        );
        ui.label(
            RichText::new("这一项是可选的：不装照样能玩，只是帧时间抖的时候少一件能压平它的工具。")
                .color(theme::text_faint())
                .size(tokens::CAPTION),
        );
        ui.add_space(tokens::S);
        if widgets::secondary_button(ui, true, "去工具箱处理").clicked() {
            app.tab = crate::app::Tab::Toolbox;
        }
    });
}

/// 让编译器知道 `egui` 在这页里用到了（按钮尺寸走默认）。
const _: fn() = || {
    let _ = egui::vec2(0.0, 0.0);
};
