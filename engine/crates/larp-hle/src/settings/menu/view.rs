//! Build a picture and its row-to-item map together, only on changes.

use super::*;
use catalog::Kind;
use change::{Steps, default_value, effective, waits_for_start};
use larp_game::settings::{Target as OptionTarget, When};
use larp_overlay::{KeyHint, settings::{Control, Info, PadLook, Row, Setting, Tag}};

pub(super) fn refresh(s: &mut State, now: Instant, mut dirty: bool) {
    let playstation = crate::modules::gameinput::playstation_connected();
    dirty |= std::mem::replace(&mut s.menu.playstation, playstation) != playstation;
    let look = crate::modules::gameinput::pad_look_playstation();
    dirty |= std::mem::replace(&mut s.menu.pad_look_ps, look) != look;
    let generation = overlay::advisor::generation();
    if s.menu
        .sampled
        .is_none_or(|t| now.duration_since(t) >= Duration::from_millis(500))
    {
        let (fps, vram) = overlay::settings_stats();
        let stats = (fps.map(f32::round), vram);
        dirty |= stats != s.menu.stats;
        s.menu.stats = stats;
        let frame_gen = larp_gpu::dlssfg::live();
        dirty |= frame_gen != s.menu.frame_gen;
        s.menu.frame_gen = frame_gen;
        s.menu.sampled = Some(now);
    }
    if !dirty && generation == s.menu.limiter_seen {
        return;
    }
    s.menu.limiter_seen = generation;
    let view = build(s);
    if s.menu.shown.as_ref() != Some(&view) {
        overlay::show_settings(view.clone());
        s.menu.shown = Some(view);
    }
}

fn visible(s: &State, item: Item) -> bool {
    let Item::Option(key) = item else { return true };
    option(s, key).is_some() && catalog::usable(key) && catalog::relevant(key, &|k| {
        option(s, k).and_then(|opt| effective(s, opt)).unwrap_or_default()
    })
}

pub(super) fn build(s: &mut State) -> SettingsView {
    let page = s.menu.page;
    let mut rows = Vec::new();
    let mut items = Vec::new();
    let zh = is_zh();
    if Tab::ALL[page] == Tab::DualSense && !s.menu.playstation {
        rows.push(Row::Heading {
            title: if zh { "适用于 PlayStation 手柄".into() } else { catalog::FOR_PLAYSTATION.into() },
            note: None,
            major: false,
        });
        items.push(None);
    }
    for group in catalog::groups(Tab::ALL[page]) {
        let mut entries = group
            .items
            .iter()
            .copied()
            .filter(|&item| visible(s, item))
            .peekable();
        if entries.peek().is_none() && !group.major {
            continue;
        }
        if !group.title.is_empty() {
            let (title, note) = if zh {
                zh_group(group.title, group.note)
            } else {
                (group.title, group.note.map(str::to_owned))
            };
            rows.push(Row::Heading {
                title: title.into(),
                note,
                major: group.major,
            });
            items.push(None);
        }
        for item in entries {
            rows.push(Row::Setting(setting(s, item)));
            items.push(Some(item));
        }
    }

    let selected = s
        .menu
        .selected()
        .and_then(|item| items.iter().position(|&i| i == Some(item)))
        .or_else(|| items.iter().position(Option::is_some))
        .unwrap_or_default();
    let item = items.get(selected).copied().flatten();
    s.menu.positions[page].item = item;
    s.menu.items = items;
    let tabs = Tab::ALL.map(|t| if zh { zh_tab(t.name()) } else { t.name() }.into());
    let mut view = SettingsView {
        version: overlay::version().into(),
        tabs: tabs.into(),
        tab: page,
        limiter: overlay::advisor::latest().and_then(|d| d.limiter()),
        fps: s.menu.stats.0,
        vram: s.menu.stats.1.clone(),
        selected,
        scroll: s.menu.positions[page].scroll,
        info: item.map(|i| info(s, i)).unwrap_or_default(),
        status: s
            .menu
            .status
            .clone()
            .or_else(|| item.and_then(|i| status(s, i))),
        hints: hints(s.menu.rebind.is_some(), s.menu.pad_rebind.is_some()),
        hover: s.menu.hover,
        rows,
    };
    view.scroll = view.scroll.min(view.scroll_most());
    if std::mem::take(&mut s.menu.reveal) && item.is_some() {
        view.scroll = view.scroll_to(selected);
    }
    s.menu.positions[page].scroll = view.scroll;
    view
}

/// `pad` while an action row listens for a controller button.
fn hints(listening: bool, pad: bool) -> Vec<KeyHint> {
    let hint = |keys: &[&str], action: &str| KeyHint {
        keys: keys.iter().map(|k| (*k).into()).collect(),
        action: action.into(),
    };
    let zh = is_zh();
    let menu = crate::modules::gameinput::mnk::vk_name(crate::modules::gameinput::menu_key());
    if pad {
        return vec![hint(&["Esc"], "Cancel"), hint(&[&menu], "Hide")];
    }
    if listening {
        return vec![
            hint(&["Esc"], if zh { "取消" } else { "Cancel" }),
            hint(&["Delete"], if zh { "清除" } else { "Clear" }),
            hint(&[&menu], if zh { "关闭" } else { "Hide" }),
        ];
    }
    vec![
        hint(&["↑", "↓"], if zh { "移动" } else { "Move" }),
        hint(&["←", "→"], if zh { "调整" } else { "Change" }),
        hint(&["Tab"], if zh { "切换分页" } else { "Next tab" }),
        hint(&[&menu], if zh { "关闭" } else { "Hide" }),
    ]
}

fn value(opt: &Opt, number: Option<f64>) -> String {
    let Some(v) = number else {
        return if opt.def.page == larp_game::settings::Page::Controller { change::default_text(opt) } else { "Game".into() };
    };
    if let Some(c) = opt.def.choices.iter().find(|c| (c.value - v).abs() < 1e-4) {
        return catalog::choice(opt.def.key, c.text).into_owned();
    }
    if opt.def.target == OptionTarget::ColorFilter {
        return format!("{v:.0}%");
    }
    if opt.def.target == OptionTarget::PanelScale {
        return format!("{:.0}%", v * 100.0);
    }
    opt.number(v).replace('x', "×")
}

/// A trigger's own strength that is not chosen: it goes with Trigger strength.
const FOLLOWS: &str = "Match trigger strength";

fn follows(s: &State, opt: &Opt) -> bool {
    opt.env.is_none()
        && s.menu.shown_index(Item::Option(opt.def.key)).or(opt.wanted).is_none()
        && catalog::follows_trigger_strength(opt.def)
}

fn shown_value(s: &State, opt: &Opt, number: Option<f64>) -> String {
    let raw = if framegen::is_auto(s, opt) {
        framegen::auto_label(&s.menu.frame_gen)
    } else {
        value(opt, number)
    };
    if larp_core::i18n::language().eq_ignore_ascii_case("zh-CN") {
        crate::settings::darner::menu_ui::zh_value(&raw)
    } else {
        raw
    }
}

fn setting(s: &State, item: Item) -> Setting {
    let pending = s.menu.shown_index(item);
    match item {
        Item::Option(key) => {
            let opt = option(s, key).unwrap();
            let def = opt.def;
            let current = effective(s, opt);
            let control = if matches!(def.target, OptionTarget::OutputSize { .. }) {
                let (w, h) = output();
                Control::Fixed(if w == 0 {
                    value(opt, current)
                } else {
                    format!("{w}×{h}")
                })
            } else if opt.env.is_some() || opt.held().is_some() {
                Control::Fixed(shown_value(s, opt, current))
            } else {
                let steps = Steps::option(s, opt);
                let index = steps.at.unwrap_or_default();
                let count = steps.order.len();
                match catalog::kind(def) {
                    Kind::Fixed => Control::Fixed(value(opt, current)),
                    Kind::Switch => Control::Switch(current.is_some_and(|v| v != 0.0)),
                    Kind::Slider => Control::Slider {
                        value: value(opt, current),
                        fraction: index as f32 / count.saturating_sub(1).max(1) as f32,
                    },
                    Kind::Stepper => Control::Stepper {
                        value: shown_value(s, opt, current),
                        index,
                        count,
                    },
                }
            };
            let zh = is_zh();
            let saved = change::chosen(s, opt);
            let tag = if let Some(text) = framegen::report(s, key).tag {
                Some(Tag {
                    text: if zh { zh_tag(&text) } else { text },
                    warn: true,
                })
            } else if opt.env.is_some() && !def.at_launch() {
                Some(if zh { "环境变量锁定" } else { "Environment" }.into())
            } else if opt.held().is_some() {
                Some(if zh { "原始反射锁定" } else { "Raw reflections" }.into())
            } else if waits_for_start(s, opt, saved) {
                Some(if zh { "下次启动生效" } else { "Next start" }.into())
            } else if follows(s, opt) {
                // Its slider has only room for a number.
                Some(FOLLOWS.into())
            } else {
                None
            };
            let changed = opt.env.is_none()
                && saved.is_some_and(|i| {
                    default_value(s, opt).is_none_or(|v| (def.choices[i].value - v).abs() >= 1e-4)
                });
            let fallback = catalog::words(key).label;
            let label = if zh {
                crate::settings::darner::menu_ui::zh_setting(key, fallback).0
            } else {
                fallback.to_string()
            };
            Setting {
                label,
                control,
                tag,
                changed,
            }
        }
        Item::Control(id) => {
            let zh = is_zh();
            let (en_label, en_about) = controls::words(id);
            let label = if zh {
                zh_control_words(id, en_label, en_about).0
            } else {
                en_label
            };
            if let Some((_, value)) = controls::fixed(id) {
                return Setting {
                    label: label.into(),
                    control: Control::Fixed(if zh {
                        crate::settings::darner::menu_ui::zh_value(value)
                    } else {
                        value.into()
                    }),
                    tag: Some(if zh { "环境变量锁定" } else { "Environment" }.into()),
                    changed: false,
                };
            }
            let listening = s
                .menu
                .rebind
                .as_ref()
                .is_some_and(|rb| id == Id::Bind(rb.control_idx));
            let control = if id == Id::ResetDefaults && s.menu.armed {
                Control::Button(if zh {
                    "再按一次确认重置"
                } else {
                    "Press again to reset"
                }
                .into())
            } else {
                let raw_ctrl = controls::control(id, pending, listening);
                if zh { zh_control(raw_ctrl) } else { raw_ctrl }
            };
            let changed = !controls::is_default(id);
            let tag = controls::waits_for_start(id, pending)
                .then(|| if zh { "下次启动生效" } else { "Next start" }.into());
            Setting {
                label: label.into(),
                control,
                tag,
                changed,
            }
        }
        Item::Pad(at) => {
            let label = catalog::pad_words(at).label.into();
            let layout = change::Layout::read(s);
            let Some(a) = change::pad_action(at) else {
                let text = if s.menu.armed { "Press again to reset" } else { "Reset" };
                return Setting { label, control: Control::Button(text.into()), tag: None, changed: layout.any_moved() };
            };
            // The buttons that do the action, as a key row shows its keys.
            let listening = s.menu.pad_rebind.as_ref().is_some_and(|p| p.at == at);
            let look = if s.menu.pad_look_ps { PadLook::PlayStation } else { PadLook::Xbox };
            let control = Control::Pad { buttons: layout.pressing(&a), look, listening };
            Setting { label, control, tag: None, changed: layout.moved(&a) }
        }
    }
}

fn fixed_info(title: &str, about: &str, var: &str) -> Info {
    let about = if is_zh() {
        format!("{about} 此项当前由环境变量 {var} 锁定。")
    } else {
        format!("{about} The environment variable {var} fixes this value.")
    };
    Info {
        title: title.into(),
        about,
        ..Info::default()
    }
}

fn info(s: &State, item: Item) -> Info {
    let zh = is_zh();
    let report = match item {
        Item::Option(key) => framegen::report(s, key),
        Item::Control(_) | Item::Pad(_) => Default::default(),
    };
    let mut facts = Vec::new();
    let (title, about, applies, default, reset): (String, String, String, String, bool) =
        match item {
            Item::Option(key) => {
                let opt = option(s, key).unwrap();
                let words = catalog::words(key);
                let (title, about_str) = if zh {
                    let (zh_t, zh_d) = crate::settings::darner::menu_ui::zh_setting(key, words.label);
                    (zh_t, zh_d.to_owned())
                } else {
                    (words.label.to_owned(), words.about.to_owned())
                };
                if opt.def.at_launch() {
                    return Info {
                        title,
                        about: about_str,
                        ..Info::default()
                    };
                }
                if opt.env.is_some()
                    && let Some(var) = opt.def.env
                {
                    let facts = if zh {
                        zh_facts(framegen::facts(s, key))
                    } else {
                        framegen::facts(s, key)
                    };
                    return Info {
                        notice: if zh {
                            report.notice.map(zh_notice)
                        } else {
                            report.notice
                        },
                        facts,
                        ..fixed_info(&title, &about_str, var)
                    };
                }
                if let Some(why) = opt.held() {
                    return Info {
                        title,
                        about: about_str,
                        notice: Some(why.into()),
                        ..Info::default()
                    };
                }
                let applies = match opt.when(s.live) {
                    When::Now => "Now",
                    When::Reset => "Now, the picture resets once",
                    When::Start(_) => "Next start",
                };
                let raw_facts = framegen::facts(s, key);
                facts = if zh { zh_facts(raw_facts) } else { raw_facts };
                let default = if key == framegen::GENERATOR {
                    framegen::auto_label(&s.menu.frame_gen)
                } else {
                    value(opt, default_value(s, opt))
                };
                let default = if zh {
                    crate::settings::darner::menu_ui::zh_value(&default)
                } else {
                    default
                };
                let applies_raw = report.applies.unwrap_or(applies);
                let applies = if zh {
                    zh_applies(applies_raw).into_owned()
                } else {
                    applies_raw.to_owned()
                };
                let reset = s.menu.shown_index(item).or(opt.wanted).is_some();
                (title, about_str, applies, default, reset)
            }
            Item::Control(id) => {
                let (en_label, en_about) = controls::words(id);
                let (label, about) = if zh {
                    zh_control_words(id, en_label, en_about)
                } else {
                    (en_label, en_about)
                };
                if let Some((var, _)) = controls::fixed(id) {
                    return fixed_info(label, about, var);
                }
                if id == Id::ResetDefaults {
                    return Info {
                        title: label.into(),
                        about: about.into(),
                        ..Info::default()
                    };
                }
                let applies = if controls::next_start(id) {
                    if zh { "下次启动生效" } else { "Next start" }
                } else if zh {
                    "立即生效"
                } else {
                    "Now"
                };
                let raw_default = controls::default_text(id);
                let default = if zh {
                    crate::settings::darner::menu_ui::zh_value(&raw_default)
                } else {
                    raw_default
                };
                let reset = s.menu.shown_index(item).is_some() || !controls::is_default(id);
                (
                    label.into(),
                    about.into(),
                    applies.into(),
                    default,
                    reset,
                )
            }
            Item::Pad(at) => {
                let words = catalog::pad_words(at);
                let Some(a) = change::pad_action(at) else {
                    return Info { title: words.label.into(), about: words.about.into(), ..Info::default() };
                };
                let default = crate::modules::gameinput::remap::name(a.button).to_owned();
                let applies = if zh { "立即生效" } else { "Now" };
                (
                    words.label.into(),
                    words.about.to_owned(),
                    applies.into(),
                    default,
                    change::Layout::read(s).moved(&a),
                )
            }
        };
    facts.insert(0, (if zh { "生效时机" } else { "Applies" }.into(), applies));
    facts.push((if zh { "默认值" } else { "Default" }.into(), default));
    Info {
        title,
        notice: if zh {
            report.notice.map(zh_notice)
        } else {
            report.notice
        },
        about,
        facts,
        reset,
    }
}

pub(super) fn status(s: &State, item: Item) -> Option<Status> {
    let zh = is_zh();
    let text = match item {
        Item::Control(_) if s.menu.rebind.is_some() => if zh {
            "请按下任意键盘按键或鼠标按键 (M1–M5)，按 Esc 取消。"
        } else {
            "Press a key or Mouse1 to Mouse5."
        }
        .into(),
        Item::Control(_) => {
            let err = controls::active().err()?;
            if zh { zh_status(err) } else { err.to_owned() }
        }
        Item::Pad(_) if s.menu.pad_rebind.is_some() => if zh {
            "请在 5 秒内按下手柄按键，按 Esc 取消。"
        } else {
            "Press a controller button within 5 seconds. Esc cancels."
        }
        .into(),
        Item::Pad(_) if !crate::mouselook::pad_screens_supported() => if zh {
            "当前游戏版本暂不支持手柄按键重映射，设置已保存。"
        } else {
            "Button remapping is not active on this game version. Your choices are saved."
        }
        .into(),
        Item::Pad(_) => return None,
        Item::Option(key) => {
            let opt = option(s, key)?;
            // Whatever the next start will do: this run needs one.
            if opt.def.target == OptionTarget::RawReflections && larp_gpu::rrraw::overdue() {
                return Some(Status { text: larp_gpu::rrraw::status(), problem: true });
            }
            if s.manager.is_none() && opt.def.target.in_block() && !opt.def.at_launch() {
                return Some(Status {
                    text: if zh {
                        "当前游戏版本不支持调整此设置。"
                    } else {
                        "This game build cannot apply this setting."
                    }
                    .into(),
                    problem: true,
                });
            }
            if framegen::report(s, key).blocked && s.menu.frame_gen.running.is_none() {
                return Some(Status {
                    text: if zh {
                        "当前未在运行帧生成。"
                    } else {
                        "Frame generation is not running."
                    }
                    .into(),
                    problem: true,
                });
            }
            if waits_for_start(s, opt, opt.wanted) {
                let running = opt
                    .running
                    .map(|i| opt.def.choices[i].value)
                    .or_else(|| default_value(s, opt));
                let cur = value(opt, running);
                if zh {
                    format!(
                        "本次运行：{}",
                        crate::settings::darner::menu_ui::zh_value(&cur)
                    )
                } else {
                    format!("This run: {cur}")
                }
            } else {
                let raw = crate::settings::ours_status(opt.def);
                if zh { zh_status(&raw) } else { raw }
            }
        }
    };
    (!text.is_empty()).then_some(Status {
        text,
        problem: false,
    })
}

fn is_zh() -> bool {
    larp_core::i18n::language().eq_ignore_ascii_case("zh-CN")
}

fn zh_tab(name: &'static str) -> &'static str {
    match name {
        "Graphics" => "画面",
        "Display" => "显示",
        "Controls" => "操控",
        "Key bindings" => "键位绑定",
        "Advanced" => "进阶",
        _ => name,
    }
}

fn zh_group(title: &'static str, note: Option<&'static str>) -> (&'static str, Option<String>) {
    let zh_title = match title {
        "Image quality" => "画质与超分",
        "Smoothness and response" => "流畅度与延迟",
        "Detail" => "细节与密度",
        "Effects" => "画面特效",
        "Experimental" => "实验性功能",
        "Screen" => "屏幕",
        "Brightness and HDR" => "亮度与 HDR",
        "Camera" => "视角",
        "Overlays" => "叠加面板",
        "Mouse" => "鼠标",
        "Keyboard" => "键盘",
        "Driving" => "驾驶",
        "Controller" => "手柄",
        "On foot" => "步行",
        "Combat" => "战斗",
        "Vehicles" => "载具",
        "Aircraft" => "飞行器",
        "Phone and menus" => "手机与菜单",
        "Minigames" => "小游戏",
        "Defaults" => "恢复默认",
        "Rendering" => "渲染管线",
        "Engine overrides" => "引擎高级覆写",
        "Shadows and ray tracing" => "阴影与光追",
        "Lighting and fog" => "光照与雾效",
        "Water and reflections" => "水面与反射",
        "Textures and distance" => "贴图与视距",
        "World, vehicles and people" => "世界、载具与人物",
        _ => title,
    };
    let zh_note = note.map(|n| {
        if title == "Engine overrides" {
            "主机原版未在 PC 上测试过的底层参数。部分可能无效，部分可能导致画面异常。".to_owned()
        } else {
            n.to_owned()
        }
    });
    (zh_title, zh_note)
}

fn zh_control_words(id: Id, en_label: &'static str, en_about: &'static str) -> (&'static str, &'static str) {
    use crate::modules::gameinput::mnk;
    match id {
        Id::AimSensitivity => ("瞄准灵敏度", "游玩时也可直接按 [ 和 ] 键微调。"),
        Id::StickSensitivity => ("武器轮灵敏度", "打开武器轮盘及鼠标模拟右摇杆时的移动速度。"),
        Id::InvertY => ("反转 Y 轴", "勾选后鼠标向上移动时视角向下。"),
        Id::WheelWeaponSwitch => ("滚轮切换武器", "同步控制武器轮盘切换，需开启「额外 PC 快捷键」。"),
        Id::SprintMode => ("冲刺触发方式", "控制冲刺键的操作模式，请与游戏内手柄设置保持一致。"),
        Id::NativeActions => ("额外 PC 快捷键", "为原版手柄共用的复合按键（如车灯、潜水、快速投掷）分配独立按键。"),
        Id::AircraftBumperYaw => ("飞行器肩键偏航", "经典 PC 飞行布局：Xbox LB/RB 或 DualSense L1/R1 控制偏航，按住 X/方块打开武器轮盘，A/叉开火与确认。手柄重映射需开启「额外 PC 快捷键」。"),
        Id::AircraftTenkeyless => ("无小键盘飞行布局", "开启「飞行器肩键偏航」时，改用键盘视角键控制俯仰与滚转（默认 I/K 与 J/L）。"),
        Id::AutoPadLayout => ("自动匹配手柄布局", "让步行键位自动对齐你在游戏内选择的手柄操作布局。"),
        Id::PromptStyle => ("按键图标提示", "选择游戏界面显示的按键图标风格（自动 / 键鼠 / Xbox / PlayStation）。"),
        Id::KeyboardDriving => ("键盘驾驶控制", "开启 PC 习惯的载具与飞行按键；游玩时按 F5 可临时切回步行按键。"),
        Id::VehicleAutoCenter => ("载具视角自动回正", "控制驾驶时镜头回正到车头前方的时机。「自动」会在移动鼠标后等待 1.5 秒。"),
        Id::GasRamp => ("键盘油门渐变", "控制汽车与船只使用键盘油门加速到全油门的过渡时间（默认关闭）。"),
        Id::ResetDefaults => ("重置所有键鼠设置", "将所有鼠标参数与键位绑定恢复为默认配置。"),
        Id::Bind(i) => match mnk::CONTROLS.get(i).map(|m| m.key) {
            Some("MoveUp") => ("向前移动 / 油门", "点击按钮后按新按键绑定，Esc 取消。（兼作载具油门）"),
            Some("MoveDown") => ("向后移动 / 刹车", "点击按钮后按新按键绑定，Esc 取消。（兼作载具刹车倒车）"),
            Some("MoveLeft") => ("向左移动 / 左转", "点击按钮后按新按键绑定，Esc 取消。（兼作转向）"),
            Some("MoveRight") => ("向右移动 / 右转", "点击按钮后按新按键绑定，Esc 取消。（兼作转向）"),
            Some("Sprint") => ("自动冲刺", "移动时按住即可按所选模式冲刺。点击后按新键绑定，Esc 取消。"),
            Some("A") => ("冲刺 / 确认", "点击按钮后按新按键绑定，Esc 取消。"),
            Some("X") => ("跳跃 / 攀爬", "点击按钮后按新按键绑定，Esc 取消。"),
            Some("LS") => ("下蹲", "点击按钮后按新按键绑定，Esc 取消。"),
            Some("RS") => ("向后看", "点击按钮后按新按键绑定，Esc 取消。"),
            Some("Dive") => ("水下潜水", "需开启「额外 PC 快捷键」。点击后按新键绑定，Esc 取消。"),
            Some("RT") => ("开火", "点击按钮后按新按键绑定，Esc 取消。"),
            Some("LT") => ("瞄准", "点击按钮后按新按键绑定，Esc 取消。"),
            Some("B") => ("换弹 / 取消", "点击按钮后按新按键绑定，Esc 取消。"),
            Some("LB") => ("武器轮盘", "按住后用鼠标选择武器。点击后按新键绑定，Esc 取消。"),
            Some("RB") => ("进入掩体 / 车内射击", "步行进掩体，车内按此键可射击。点击后按新键绑定，Esc 取消。"),
            Some("QuickThrow") => ("快速投掷 / 引爆", "需开启「额外 PC 快捷键」。点击后按新键绑定，Esc 取消。"),
            Some("SwitchShoulder") => ("切换左右肩视角", "瞄准时生效，需开启「额外 PC 快捷键」。点击后按新键绑定，Esc 取消。"),
            Some("Focus") => ("特殊能力", "一键触发双摇杆同时按下的特殊能力。点击后按新键绑定，Esc 取消。"),
            Some("Y") => ("上下车", "点击按钮后按新按键绑定，Esc 取消。"),
            Some("Handbrake") => ("手刹", "适用于开启「键盘驾驶控制」时的陆地载具。点击后按新键绑定，Esc 取消。"),
            Some("Horn") => ("喇叭", "点击按钮后按新按键绑定，Esc 取消。"),
            Some("Headlights") => ("车灯", "需开启「额外 PC 快捷键」。点击后按新键绑定，Esc 取消。"),
            Some("VehicleAim") => ("车内瞄准", "需开启「额外 PC 快捷键」。点击后按新键绑定，Esc 取消。"),
            Some("AircraftYawLeft") => ("飞机左偏航", "点击按钮后按新按键绑定，Esc 取消。"),
            Some("AircraftYawRight") => ("飞机右偏航", "点击按钮后按新按键绑定，Esc 取消。"),
            Some("AircraftPitchForward") => ("机头下俯", "需同时绑定俯仰两键才会生效。点击后按新键绑定，Esc 取消。"),
            Some("AircraftPitchBack") => ("机头上仰", "需同时绑定俯仰两键才会生效。点击后按新键绑定，Esc 取消。"),
            Some("AircraftGear") => ("起落架", "飞行时优先级高于快速投掷。点击后按新键绑定，Esc 取消。"),
            Some("AircraftRollLeft") => ("飞机左滚转", "需同时绑定左右滚转两键，以在驾驶飞行器时替代共享移动轴。点击后按新键绑定，Esc 取消。"),
            Some("AircraftRollRight") => ("飞机右滚转", "需同时绑定左右滚转两键，以在驾驶飞行器时替代共享移动轴。点击后按新键绑定，Esc 取消。"),
            Some("AircraftFire") => ("飞机开火覆盖", "飞行时独立于偏航键开火。点击后按新键绑定，Esc 取消。"),
            Some("DpadRight") => ("互动", "点击按钮后按新按键绑定，Esc 取消。"),
            Some("DpadUp") => ("手机", "点击按钮后按新按键绑定，Esc 取消。"),
            Some("DpadLeft") => ("十字键左", "兼作菜单内向左移动。点击后按新键绑定，Esc 取消。"),
            Some("View") => ("地图", "点击按钮后按新按键绑定，Esc 取消。"),
            Some("Menu") => ("暂停菜单", "点击按钮后按新按键绑定，Esc 取消。"),
            Some("DpadDown") => ("快捷菜单 / 切视角", "按住并按跳跃键可切换视角。点击后按新键绑定，Esc 取消。"),
            Some("RightStickMouse") => ("鼠标模拟右摇杆", "按住时可用鼠标直接控制右摇杆。点击后按新键绑定，Esc 取消。"),
            Some("LookUp") => ("右摇杆上", "点击按钮后按新按键绑定，Esc 取消。"),
            Some("LookDown") => ("右摇杆下", "点击按钮后按新按键绑定，Esc 取消。"),
            Some("LookLeft") => ("右摇杆左", "点击按钮后按新按键绑定，Esc 取消。"),
            Some("LookRight") => ("右摇杆右", "点击按钮后按新按键绑定，Esc 取消。"),
            _ => (en_label, en_about),
        },
    }
}

fn zh_control(ctrl: Control) -> Control {
    use crate::settings::darner::menu_ui::zh_value;
    match ctrl {
        Control::Stepper { value, index, count } => Control::Stepper {
            value: zh_value(&value),
            index,
            count,
        },
        Control::Key { text, listening } => Control::Key {
            text: zh_value(&text),
            listening,
        },
        Control::Button(text) => Control::Button(zh_value(&text)),
        Control::Fixed(value) => Control::Fixed(zh_value(&value)),
        other => other,
    }
}

fn zh_tag(tag: &str) -> String {
    match tag {
        "Not installed" => "未安装".into(),
        "NVIDIA only" => "仅限 N 卡".into(),
        "Restart required" => "需重启游戏".into(),
        "Unavailable" => "暂不可用".into(),
        "Not running" => "未运行".into(),
        _ if tag.ends_with("x maximum") => {
            let n = tag.trim_end_matches("x maximum").trim();
            format!("最高 {n}x")
        }
        _ => tag.to_owned(),
    }
}

fn zh_applies(s: &str) -> std::borrow::Cow<'_, str> {
    std::borrow::Cow::Borrowed(match s {
        "Now" => "立即生效",
        "Now, the picture resets once" => "立即生效（画面短暂重置）",
        "Next start" => "下次启动生效",
        "After a restart" => "重启游戏后生效",
        "Not in this session" => "当前会话不可用",
        "With upscaling on" => "开启超分后生效",
        _ => s,
    })
}

fn zh_facts(facts: Vec<(String, String)>) -> Vec<(String, String)> {
    facts
        .into_iter()
        .map(|(k, v)| {
            let zk = match k.as_str() {
                "Generating now" => "当前运行".into(),
                "Ready now" => "当前可用后端".into(),
                _ => k,
            };
            let zv = match v.as_str() {
                "Off" => "关".into(),
                "None" => "无".into(),
                _ => v,
            };
            (zk, zv)
        })
        .collect()
}

fn zh_notice(s: String) -> String {
    match s.as_str() {
        "Turn on DLSS, FSR or XeSS upscaling. Frame generation needs it." => {
            "请先开启 DLSS、FSR 或 XeSS 超分辨率，帧生成依赖超分运行。".into()
        }
        "Turn on DLSS, FSR or XeSS upscaling, then restart the game." => {
            "请先开启 DLSS、FSR 或 XeSS 超分辨率，然后重启游戏。".into()
        }
        "Frame generation does not support this game build." => {
            "帧生成暂不支持当前游戏版本。".into()
        }
        _ if s.contains("loads only when the game starts") => {
            "所选帧生成后端仅在启动游戏时载入，请重启游戏使其生效。".into()
        }
        _ if s.contains("Unlock frame generation") && s.contains("INT8") => {
            "所选后端或高倍率需要启动器开启「解锁帧生成 / DLSS INT8」并重启游戏。".into()
        }
        _ if s.contains("frame generation is not installed") => {
            "对应帧生成运行库尚未安装，请在启动器「系统与文件」页安装后重启游戏。".into()
        }
        _ if s.contains("needs an NVIDIA RTX GPU") => {
            "DLSS 帧生成需要 NVIDIA RTX 显卡。".into()
        }
        _ if s.contains("stopped after repeated errors") => {
            "该帧生成后端因连续异常已停止工作，请重启游戏重试。".into()
        }
        _ if s.contains("XeSS stays on until you restart") => {
            "XeSS 会在本局游戏结束前继续生效，重启后切换为自动选择。".into()
        }
        _ if s.contains("XeSS was chosen when the game started") => {
            "本次启动时已加载 XeSS，如需切换其它后端请重启游戏。".into()
        }
        _ if s.contains("is used until you restart the game") => {
            "当前会话将继续使用启动时的帧生成后端，重启后切换为新选项。".into()
        }
        _ if s.starts_with("Runs at ") || s.starts_with("Active at ") => {
            "当前帧生成已按此显卡支持的最大倍率运行。".into()
        }
        _ => s,
    }
}

fn zh_status(s: &str) -> String {
    match s {
        "Keyboard and mouse controls are off." => {
            "当前处于纯手柄或关闭键鼠状态，F1 内建键鼠修改已禁用。".into()
        }
        "No effect while HDR10 is inactive." => {
            "Windows HDR10 未激活时此项不生效。".into()
        }
        _ if s.starts_with("Rain Fix unavailable.") => {
            "雨滴修复在当前游戏版本中不可用（需要 1.0.2.1 天气 Hook）。".into()
        }
        _ => s.to_owned(),
    }
}
