//! 「联机」独立页面：江彻自研 6 位房间码联机合作控制台。
//!
//! 管理 `mods\jc-coop.ini` 配置、`bin\jc-relay.exe` 本机中继启停、
//! 中继延迟检测，并实时展示 `mods\jc-coop-status.json` 中的房间码、
//! 传输方式（P2P 直连 / UDP 中继）、队友列表与方案 A 房主托管 NPC 状态。

use std::net::{ToSocketAddrs, UdpSocket};
use std::path::Path;
use std::process::Child;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, RichText, Ui};

use crate::app::App;
use crate::widgets::Status;
use crate::{theme, tokens, widgets};

#[derive(Clone, Debug, Default)]
struct LivePeer {
    id: u64,
    name: String,
    is_host: bool,
    p2p: bool,
    in_veh: bool,
    pos: [f64; 3],
}

#[derive(Clone, Debug, Default)]
struct LiveStatus {
    connected: bool,
    room_code: String,
    transport: String,
    ping_ms: u64,
    peer_count: u64,
    synced_npcs: u64,
    last_error: String,
    peers: Vec<LivePeer>,
}

struct CoopState {
    loaded: bool,
    enabled: bool,
    mode: String, // "host" | "join" | "loopback"
    room_code: String,
    relay_addr: String,
    nickname: String,
    sync_hz: u32,
    host_npcs: bool,
    max_host_npcs: u32,
    empty_ambient: bool,
    sync_vehicles: bool,
    sync_passenger: bool,
    sync_weather: bool,
    show_nametags: bool,
    note: Option<(String, bool)>,
    probe_result: Option<(String, bool)>,
    probe_rx: Option<std::sync::mpsc::Receiver<(String, bool)>>,
    last_poll: Instant,
    live: LiveStatus,
    relay_child: Option<Child>,
    // ReVIvedMP 专用服直连（类 FiveM）状态
    revived: crate::larp_direct::RevivedConfig,
    revived_note: Option<(String, bool)>,
    revived_live_text: String,
    revived_live_ok: bool,
}

impl Default for CoopState {
    fn default() -> Self {
        Self {
            loaded: false,
            enabled: false,
            mode: "host".into(),
            room_code: String::new(),
            relay_addr: "127.0.0.1:26910".into(),
            nickname: "玩家".into(),
            sync_hz: 20,
            host_npcs: true,
            max_host_npcs: 24,
            empty_ambient: true,
            sync_vehicles: true,
            sync_passenger: true,
            sync_weather: true,
            show_nametags: true,
            note: None,
            probe_result: None,
            probe_rx: None,
            last_poll: Instant::now() - Duration::from_secs(5),
            live: LiveStatus::default(),
            relay_child: None,
            revived: crate::larp_direct::RevivedConfig::default(),
            revived_note: None,
            revived_live_text: String::new(),
            revived_live_ok: false,
        }
    }
}

static STATE: OnceLock<Mutex<CoopState>> = OnceLock::new();

fn load_ini(st: &mut CoopState, path: &Path) {
    st.loaded = true;
    let Ok(text) = std::fs::read_to_string(path) else {
        return;
    };
    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') || t.starts_with(';') || t.starts_with('[') {
            continue;
        }
        let Some((k, v)) = t.split_once('=') else {
            continue;
        };
        let val = v.trim();
        let on = val == "1" || val.eq_ignore_ascii_case("true") || val.eq_ignore_ascii_case("yes");
        match k.trim().to_ascii_lowercase().as_str() {
            "enabled" => st.enabled = on,
            "mode" if !val.is_empty() => st.mode = val.to_ascii_lowercase(),
            "room_code" => st.room_code = val.to_string(),
            "relay_addr" if !val.is_empty() => st.relay_addr = val.to_string(),
            "nickname" if !val.is_empty() => st.nickname = val.to_string(),
            "sync_hz" => {
                if let Ok(n) = val.parse::<u32>() {
                    st.sync_hz = n.clamp(10, 30);
                }
            }
            "host_npcs" => st.host_npcs = on,
            "max_host_npcs" => {
                if let Ok(n) = val.parse::<u32>() {
                    st.max_host_npcs = n.clamp(8, 32);
                }
            }
            "empty_ambient" => st.empty_ambient = on,
            "sync_vehicles" => st.sync_vehicles = on,
            "sync_passenger" => st.sync_passenger = on,
            "sync_weather" => st.sync_weather = on,
            "show_nametags" => st.show_nametags = on,
            _ => {}
        }
    }
}

fn save_ini(st: &CoopState, path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let body = format!(
        "# 江彻 GTA VI 联机模块配置（默认关闭，0 开销）\n\
         enabled = {}\n\
         mode = {}\n\
         room_code = {}\n\
         relay_addr = {}\n\
         nickname = {}\n\
         sync_hz = {}\n\
         host_npcs = {}\n\
         max_host_npcs = {}\n\
         empty_ambient = {}\n\
         sync_vehicles = {}\n\
         sync_passenger = {}\n\
         sync_weather = {}\n\
         show_nametags = {}\n",
        u8::from(st.enabled),
        st.mode,
        st.room_code.trim(),
        st.relay_addr.trim(),
        st.nickname.trim(),
        st.sync_hz,
        u8::from(st.host_npcs),
        st.max_host_npcs,
        u8::from(st.empty_ambient),
        u8::from(st.sync_vehicles),
        u8::from(st.sync_passenger),
        u8::from(st.sync_weather),
        u8::from(st.show_nametags),
    );
    std::fs::write(path, body).map_err(|e| format!("写入 mods\\jc-coop.ini 失败：{e}"))
}

fn poll_status(st: &mut CoopState, status_path: &Path, revived_status_path: &Path) {
    if st.last_poll.elapsed() < Duration::from_millis(800) {
        return;
    }
    st.last_poll = Instant::now();
    // 清理已经退出的本机中继句柄。
    if let Some(child) = &mut st.relay_child
        && matches!(child.try_wait(), Ok(Some(_)))
    {
        st.relay_child = None;
    }
    // 轮询 ReVIvedMP 客户端状态（mods\revived-lan-status.json）
    // 实测结构：{"revived":"0.1.173","phase":"joined","player_id":1,"in_world":true,"rtt_ms":3.04,"ghosts":[...]}
    if let Ok(raw) = std::fs::read_to_string(revived_status_path)
        && let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw)
    {
        let phase = v["phase"].as_str().or_else(|| v["state"].as_str()).unwrap_or("");
        let connected = v["connected"].as_bool().unwrap_or(false)
            || phase.eq_ignore_ascii_case("joined")
            || phase.eq_ignore_ascii_case("connected")
            || phase.eq_ignore_ascii_case("playing");
        let player_id = v["player_id"].as_u64();
        let ghosts = v["ghosts"].as_array().map(|a| a.len() as u64);
        let rtt = v["rtt_ms"]
            .as_f64()
            .map(|x| x.round() as u64)
            .or_else(|| v["ping_ms"].as_u64());
        st.revived_live_ok = connected;
        st.revived_live_text = if connected {
            let mut parts = vec!["已连入专用服".to_string()];
            if let Some(id) = player_id {
                parts.push(format!("#{id}"));
            }
            if let Some(ms) = rtt {
                parts.push(format!("{ms} ms"));
            }
            if let Some(g) = ghosts {
                parts.push(format!("同服其他玩家 {g} 人"));
            }
            parts.join(" · ")
        } else if !phase.is_empty() {
            format!("客户端状态：{phase}")
        } else {
            String::new()
        };
    } else {
        st.revived_live_ok = false;
        st.revived_live_text.clear();
    }
    let Ok(raw) = std::fs::read_to_string(status_path) else {
        st.live = LiveStatus::default();
        return;
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return;
    };
    let mut live = LiveStatus {
        connected: v["connected"].as_bool().unwrap_or(false),
        room_code: v["room_code"].as_str().unwrap_or("").to_string(),
        transport: v["transport"].as_str().unwrap_or("offline").to_string(),
        ping_ms: v["ping_ms"].as_u64().unwrap_or(0),
        peer_count: v["peer_count"].as_u64().unwrap_or(0),
        synced_npcs: v["synced_npcs"].as_u64().unwrap_or(0),
        last_error: v["last_error"].as_str().unwrap_or("").to_string(),
        peers: Vec::new(),
    };
    if let Some(arr) = v["peers"].as_array() {
        for p in arr {
            let pos = p["pos"]
                .as_array()
                .map(|a| {
                    [
                        a.first().and_then(|x| x.as_f64()).unwrap_or(0.0),
                        a.get(1).and_then(|x| x.as_f64()).unwrap_or(0.0),
                        a.get(2).and_then(|x| x.as_f64()).unwrap_or(0.0),
                    ]
                })
                .unwrap_or([0.0; 3]);
            live.peers.push(LivePeer {
                id: p["id"].as_u64().unwrap_or(0),
                name: p["name"].as_str().unwrap_or("玩家").to_string(),
                is_host: p["host"].as_bool().unwrap_or(false),
                p2p: p["p2p"].as_bool().unwrap_or(false),
                in_veh: p["in_veh"].as_bool().unwrap_or(false),
                pos,
            });
        }
    }
    st.live = live;
}

/// 发送一次 JCC1 探活包测试中继可达性与地址解析。
fn probe_relay(addr_str: &str) -> (String, bool) {
    let Ok(mut addrs) = addr_str.trim().to_socket_addrs() else {
        return ("地址格式无效，请使用 IP:端口（如 127.0.0.1:26910）".into(), false);
    };
    let Some(target) = addrs.next() else {
        return ("无法解析中继服务器地址".into(), false);
    };
    let bind = if target.is_ipv6() { "[::]:0" } else { "0.0.0.0:0" };
    let Ok(sock) = UdpSocket::bind(bind) else {
        return ("本机 UDP 端口绑定失败".into(), false);
    };
    let _ = sock.set_read_timeout(Some(Duration::from_millis(900)));
    // 构造一个极简 JoinRoom("000000") 探针，只要中继在线就会秒回 RoomError("房间不存在")。
    let mut pkt = Vec::with_capacity(16);
    pkt.extend_from_slice(b"JCC1");
    pkt.push(1); // VERSION
    pkt.push(3); // Kind::JoinRoom
    pkt.extend_from_slice(b"000000");
    pkt.push(1);
    pkt.push(b'p');
    let t0 = Instant::now();
    if let Err(e) = sock.send_to(&pkt, target) {
        return (format!("UDP 发送失败：{e}"), false);
    }
    let mut buf = [0u8; 256];
    match sock.recv_from(&mut buf) {
        Ok((n, _)) if n >= 6 && &buf[0..4] == b"JCC1" => {
            let ms = t0.elapsed().as_millis();
            (format!("中继在线（{target}），UDP 往返延迟 {ms} ms"), true)
        }
        Ok(_) => ("收到非 JCC1 协议响应，请检查端口是否正确".into(), false),
        Err(_) => (
            format!("未收到响应（{target}）：请确认中继服务端已运行且 UDP 端口未被防火墙拦截"),
            false,
        ),
    }
}

pub fn page(app: &mut App, ui: &mut Ui) {
    let Some(root) = crate::picker::launcher_dir() else {
        ui.label(tokens::muted("未能定位启动器根目录。"));
        return;
    };
    let ini_path = root.join("mods").join("jc-coop.ini");
    let dll_ok = root.join("mods").join("jc-coop.dll").is_file();
    let relay_exe = root.join("bin").join("jc-relay.exe");
    let status_path = root.join("mods").join("jc-coop-status.json");
    let revived_status_path = root.join("mods").join("revived-lan-status.json");

    let mutex = STATE.get_or_init(|| Mutex::new(CoopState::default()));
    let mut launch_revived_now = false;
    {
        let Ok(mut st) = mutex.lock() else { return };
        if !st.loaded {
            load_ini(&mut st, &ini_path);
            st.revived = crate::larp_direct::load_revived_config(&root);
        }
        poll_status(&mut st, &status_path, &revived_status_path);

        // 页头
        ui.label(tokens::title("多人联机"));
        ui.add_space(tokens::XS);
        ui.label(
            RichText::new(
                "内置 ReVIvedMP 专用服直连（类 FiveM 模式 · 支持自建服务器、Lua 插件与近距离语音）以及江彻 6 位房间码轻量联机。两者均默认关闭，单人游玩零开销。",
            )
            .color(theme::text_muted())
            .size(tokens::BODY),
        );
        ui.add_space(tokens::L);

        // ════════════════════════════════════════════════════════════════
        // 板块一：ReVIvedMP 专用服直连（类 FiveM 模式 · v0.1.173）
        // ════════════════════════════════════════════════════════════════
        let revived_dll = crate::larp_direct::find_revived_dll(&root);
        let mut revived_dirty = false;
        theme::card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(tokens::subtitle("ReVIvedMP 专用服直连（FiveM 模式 · v0.1.173）"));
                ui.add_space(tokens::S);
                widgets::chip(
                    ui,
                    if revived_dll.is_some() { Status::Good } else { Status::Bad },
                    match &revived_dll {
                        Some((_, true)) => "revived-lan.dll 已激活",
                        Some((_, false)) => "revived-lan.dll 已就绪（默认关闭）",
                        None => "缺少 mods\\revived-*-lan.dll",
                    },
                    "无需 ReVIved 官方启动器与账号，由江彻启动器直连专用服",
                );
                ui.add_space(tokens::S);
                let (r_status, r_text) = if st.revived_live_ok {
                    (Status::Good, st.revived_live_text.clone())
                } else if !st.revived_live_text.is_empty() {
                    (Status::Warn, st.revived_live_text.clone())
                } else if st.revived.enabled {
                    (Status::Good, format!("已启用 · 目标 {}", st.revived.server.trim()))
                } else {
                    (Status::Warn, "未启用（单人模式零开销）".into())
                };
                widgets::chip(ui, r_status, &r_text, "实时读取 mods\\revived-lan-status.json");
            });

            ui.add_space(tokens::S);
            ui.label(
                RichText::new(
                    "直接连接任意 ReVIvedMP 0.1.173 专用服务器（UDP 默认 7777），支持多人同步、载具、公共车流/行人、近距离语音聊天与服务端 Lua 插件。关闭开关时自动置为 .disabled，不干扰单人存档与帧率。",
                )
                .size(tokens::CAPTION)
                .color(theme::text_muted()),
            );

            ui.add_space(tokens::M);
            if ui
                .checkbox(
                    &mut st.revived.enabled,
                    RichText::new("启用 ReVIvedMP 专用服直连（下次启动游戏自动进服）")
                        .size(tokens::BODY)
                        .strong(),
                )
                .changed()
            {
                revived_dirty = true;
            }

            ui.add_space(tokens::S);
            ui.horizontal_wrapped(|ui| {
                ui.label(tokens::caption("服务器地址 (IP:端口)："));
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut st.revived.server)
                            .desired_width(210.0)
                            .hint_text("127.0.0.1:7777 或 公网IP:7777"),
                    )
                    .changed()
                {
                    revived_dirty = true;
                }
                if widgets::pill(ui, false, "江彻官方测试服") {
                    st.revived.server = "d95ff38918e6.ofalias.net:35728".to_string();
                    revived_dirty = true;
                }
                if widgets::pill(ui, false, "本机 (127.0.0.1:7777)") {
                    st.revived.server = "127.0.0.1:7777".to_string();
                    revived_dirty = true;
                }
                ui.add_space(tokens::S);
                ui.label(tokens::caption("玩家昵称："));
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut st.revived.name)
                            .desired_width(130.0)
                            .hint_text("1~24 字节"),
                    )
                    .changed()
                {
                    revived_dirty = true;
                }
                ui.add_space(tokens::S);
                ui.label(tokens::caption("房间密码（可选）："));
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut st.revived.password)
                            .desired_width(110.0)
                            .password(true)
                            .hint_text("无密码留空"),
                    )
                    .changed()
                {
                    revived_dirty = true;
                }
            });

            ui.add_space(tokens::S);
            ui.horizontal_wrapped(|ui| {
                if ui
                    .checkbox(&mut st.revived.ambient, "同步服务器公共车流（ambient）")
                    .changed()
                {
                    revived_dirty = true;
                }
                ui.add_space(tokens::M);
                if ui
                    .checkbox(&mut st.revived.ambient_peds, "同步服务器公共行人（ambient_peds）")
                    .changed()
                {
                    revived_dirty = true;
                }
            });

            ui.add_space(tokens::M);
            ui.horizontal_wrapped(|ui| {
                ui.add_enabled_ui(revived_dll.is_some(), |ui| {
                    if widgets::pill(ui, true, "保存并一键进服") {
                        st.revived.enabled = true;
                        revived_dirty = true;
                        launch_revived_now = true;
                    }
                });
                if widgets::pill(ui, false, "仅保存配置") {
                    revived_dirty = true;
                }
                if widgets::pill(ui, false, "查看客户端日志") {
                    let log_path = root.join("mods").join("revived-lan-client.log");
                    if log_path.is_file() {
                        crate::app_update::open_url(&log_path.display().to_string());
                    } else {
                        st.revived_note = Some(("尚未生成 mods\\revived-lan-client.log（请先启动一次联机游戏）。".into(), false));
                    }
                }
                if widgets::pill(ui, false, "编辑 revived-mp.ini") {
                    let cfg_path = root.join("mods").join("revived-mp.ini");
                    if !cfg_path.is_file() {
                        let _ = crate::larp_direct::save_revived_config(&root, &st.revived);
                    }
                    crate::app_update::open_url(&cfg_path.display().to_string());
                }
            });

            if let Some((msg, ok)) = &st.revived_note {
                ui.add_space(tokens::XS);
                ui.label(
                    RichText::new(msg)
                        .size(tokens::CAPTION)
                        .color(if *ok { theme::good() } else { theme::bad() }),
                );
            }
        });

        if revived_dirty {
            let active = crate::larp_direct::sync_revived_mod(&root, st.revived.enabled);
            st.revived_note = match crate::larp_direct::save_revived_config(&root, &st.revived) {
                Ok(()) => Some((
                    if st.revived.enabled && active {
                        format!(
                            "已保存并激活 ReVIvedMP 直连（目标：{} · 昵称：{}），启动游戏即自动连入。",
                            st.revived.server.trim(),
                            crate::larp_direct::sanitize_revived_name(&st.revived.name)
                        )
                    } else if st.revived.enabled {
                        "配置已保存，但未找到 mods\\revived-*-lan.dll（请检查 mods 目录）。".into()
                    } else {
                        "已关闭 ReVIvedMP 并停用客户端 DLL（单人游玩零开销）。".into()
                    },
                    !st.revived.enabled || active,
                )),
                Err(e) => Some((e, false)),
            };
        }

        ui.add_space(tokens::L);

        // ════════════════════════════════════════════════════════════════
        // 板块二：江彻自研 6 位房间码轻量联机框架（jc-coop）
        // ════════════════════════════════════════════════════════════════
        ui.label(tokens::subtitle("江彻 6 位房间码轻量联机（jc-coop）"));
        ui.add_space(tokens::XS);
        ui.label(
            RichText::new(
                "轻量化自由漫游联机框架（mods\\jc-coop.dll + bin\\jc-relay.exe）：6 位房间码配对、UDP P2P 打洞优先 + 自动中继兜底、最高 8 人 20 Hz 速度插值同步。",
            )
            .color(theme::text_muted())
            .size(tokens::CAPTION),
        );
        ui.add_space(tokens::S);

        // 顶部状态总览卡
        let mut dirty = false;
        theme::card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                widgets::chip(
                    ui,
                    if dll_ok { Status::Good } else { Status::Bad },
                    if dll_ok { "jc-coop.dll 已就绪" } else { "缺少 mods\\jc-coop.dll" },
                    "由 larp 引擎原生 mods\\ 自动加载，默认关闭零开销",
                );
                ui.add_space(tokens::S);
                widgets::chip(
                    ui,
                    if relay_exe.is_file() { Status::Good } else { Status::Warn },
                    if st.relay_child.is_some() {
                        "本机中继运行中 (UDP 26910)"
                    } else if relay_exe.is_file() {
                        "jc-relay.exe 已内置"
                    } else {
                        "未找到 bin\\jc-relay.exe"
                    },
                    "房主可一键在本机启动，也可单独复制到云服务器运行",
                );
                ui.add_space(tokens::S);
                let (conn_status, conn_text) = if st.live.connected {
                    let trans = match st.live.transport.as_str() {
                        "p2p" => "P2P 直连",
                        "relay" => "UDP 中继",
                        "loopback" => "本地回环 [::1]",
                        _ => "已连接",
                    };
                    (
                        Status::Good,
                        format!("{trans} · {} ms · 队友 {} 人 · 托管 NPC {}", st.live.ping_ms, st.live.peer_count, st.live.synced_npcs),
                    )
                } else if !st.live.last_error.is_empty() {
                    (Status::Bad, format!("连接失败：{}", st.live.last_error))
                } else if st.enabled {
                    (Status::Warn, "已启用 · 等待启动游戏自动连入".into())
                } else {
                    (Status::Warn, "未启用（默认关闭，0 开销）".into())
                };
                widgets::chip(ui, conn_status, &conn_text, "实时读取 mods\\jc-coop-status.json");
            });

            ui.add_space(tokens::M);
            ui.horizontal_wrapped(|ui| {
                if ui
                    .checkbox(&mut st.enabled, RichText::new("启用联机合作模式（下次启动游戏生效）").size(tokens::BODY).strong())
                    .changed()
                {
                    dirty = true;
                }
                if st.live.connected && !st.live.room_code.is_empty() {
                    ui.add_space(tokens::L);
                    ui.label(
                        RichText::new(format!("当前 6 位房间码：{}", st.live.room_code))
                            .size(tokens::SUBTITLE)
                            .strong()
                            .color(theme::accent()),
                    );
                    if widgets::pill(ui, false, "复制房间码") {
                        ui.ctx().copy_text(st.live.room_code.clone());
                        st.note = Some((format!("已复制房间码：{}", st.live.room_code), true));
                    }
                }
            });
        });

        ui.add_space(tokens::M);

        // 双列主配置区：左列房间与中继网络，右列同步策略与方案 A 房主托管 NPC
        let wide = ui.available_width() >= 920.0;
        if wide {
            ui.columns(2, |cols| {
                room_network_card(&mut st, &mut cols[0], &relay_exe, &mut dirty);
                sync_npc_card(&mut st, &mut cols[1], &mut dirty);
            });
        } else {
            room_network_card(&mut st, ui, &relay_exe, &mut dirty);
            ui.add_space(tokens::M);
            sync_npc_card(&mut st, ui, &mut dirty);
        }

        ui.add_space(tokens::M);

        // 底部：实时房间成员表 + 操作按钮 + 上手指南
        live_room_card(&mut st, ui, &root, &ini_path, &mut dirty);

        if dirty {
            st.note = match save_ini(&st, &ini_path) {
                Ok(()) => Some(("联机配置已保存至 mods\\jc-coop.ini（启动游戏自动生效）。".into(), true)),
                Err(e) => Some((e, false)),
            };
        }
    }

    if launch_revived_now {
        app.start(false);
    }

    ui.add_space(96.0);
}

fn room_network_card(st: &mut CoopState, ui: &mut Ui, relay_exe: &Path, dirty: &mut bool) {
    theme::card(ui, |ui| {
        ui.label(tokens::subtitle("房间模式与中继网络"));
        ui.add_space(tokens::S);

        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("联机模式："));
            for (val, label) in [
                ("host", "创建房间（房主）"),
                ("join", "输入 6 位码加入"),
                ("loopback", "单人回环测试 [::1]"),
            ] {
                let sel = st.mode == val;
                if ui.selectable_label(sel, label).clicked() && !sel {
                    st.mode = val.to_string();
                    *dirty = true;
                }
            }
        });

        ui.add_space(tokens::S);
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("玩家昵称："));
            if ui
                .add(egui::TextEdit::singleline(&mut st.nickname).desired_width(140.0))
                .changed()
            {
                *dirty = true;
            }
            if st.mode == "join" {
                ui.add_space(tokens::S);
                ui.label(tokens::caption("6 位房间码："));
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut st.room_code)
                            .desired_width(96.0)
                            .hint_text("如 842916"),
                    )
                    .changed()
                {
                    *dirty = true;
                }
            }
        });

        ui.add_space(tokens::S);
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("中继服务器地址："));
            if ui
                .add(
                    egui::TextEdit::singleline(&mut st.relay_addr)
                        .desired_width(210.0)
                        .hint_text("IP:26910 或 域名:26910"),
                )
                .changed()
            {
                *dirty = true;
            }
            // 轮询后台异步 UDP 测速结果（不阻塞 UI 主线程）
            if let Some(rx) = &st.probe_rx {
                match rx.try_recv() {
                    Ok(res) => {
                        st.probe_result = Some(res);
                        st.probe_rx = None;
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        st.probe_rx = None;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        ui.ctx().request_repaint_after(Duration::from_millis(80));
                    }
                }
            }
            let probing = st.probe_rx.is_some();
            if widgets::secondary_button(
                ui,
                !probing,
                if probing { "测速中…" } else { "测试延迟" },
            )
            .clicked()
            {
                let addr = st.relay_addr.clone();
                let (tx, rx) = std::sync::mpsc::channel();
                st.probe_rx = Some(rx);
                st.probe_result = Some(("正在后台发送 UDP 探测包…".into(), true));
                std::thread::spawn(move || {
                    let _ = tx.send(probe_relay(&addr));
                });
            }
            if widgets::pill(ui, false, "本机默认") {
                st.relay_addr = "127.0.0.1:26910".into();
                *dirty = true;
            }
        });

        if let Some((msg, ok)) = &st.probe_result {
            ui.add_space(tokens::XS);
            ui.label(
                RichText::new(msg)
                    .size(tokens::CAPTION)
                    .color(if *ok { theme::good() } else { theme::warn() }),
            );
        }

        ui.add_space(tokens::M);
        ui.separator();
        ui.add_space(tokens::S);
        ui.label(tokens::body("本机中继服务端管理（bin\\jc-relay.exe）"));
        ui.label(
            RichText::new(
                "支持双栈 IPv6/IPv4、优先 UDP 打洞直连（0 流量）、打洞失败自动走中继转发。把 bin\\jc-relay.exe 放到任意云服务器并放行 UDP 26910 端口即可多人公网开黑。",
            )
            .size(tokens::CAPTION)
            .color(theme::text_muted()),
        );
        ui.add_space(tokens::S);
        ui.horizontal_wrapped(|ui| {
            let running = st.relay_child.is_some();
            if relay_exe.is_file() && !running && widgets::pill(ui, false, "启动本机中继 (UDP 26910)") {
                match std::process::Command::new(relay_exe).spawn() {
                    Ok(child) => {
                        st.relay_child = Some(child);
                        st.note = Some(("本机中继服务端 jc-relay.exe 已启动（UDP 26910）。".into(), true));
                    }
                    Err(e) => {
                        st.note = Some((format!("启动中继失败：{e}"), false));
                    }
                }
            }
            if running && widgets::secondary_button(ui, true, "停止本机中继").clicked() {
                if let Some(mut child) = st.relay_child.take() {
                    let _ = child.kill();
                    let _ = child.wait();
                }
                st.note = Some(("已停止本机中继服务端。".into(), true));
            }
        });
    });
}

fn sync_npc_card(st: &mut CoopState, ui: &mut Ui, dirty: &mut bool) {
    theme::card(ui, |ui| {
        ui.label(tokens::subtitle("同步策略与方案 A（房主托管关键 NPC）"));
        ui.add_space(tokens::S);

        ui.label(tokens::body("玩家与载具同步"));
        ui.add_space(tokens::XS);
        if ui
            .checkbox(&mut st.sync_vehicles, "载具平滑同步（100 ms 速度插值 + 转向/配色/警笛）")
            .changed()
        {
            *dirty = true;
        }
        if ui
            .checkbox(&mut st.sync_passenger, "允许同车副驾 / 后座共乘（由司机端驱动位移）")
            .changed()
        {
            *dirty = true;
        }
        if ui
            .checkbox(&mut st.sync_weather, "同步房主世界时钟与天气")
            .changed()
        {
            *dirty = true;
        }
        if ui
            .checkbox(&mut st.show_nametags, "显示 3D 队友头顶名牌与距离")
            .changed()
        {
            *dirty = true;
        }

        ui.add_space(tokens::XS);
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("同步频率："));
            for (hz, label) in [
                (10u32, "10 Hz（极省流量）"),
                (20u32, "20 Hz（推荐 · 约 2.5 KB/s）"),
                (30u32, "30 Hz（局域网超丝滑）"),
            ] {
                let sel = st.sync_hz == hz;
                if ui.selectable_label(sel, label).clicked() && !sel {
                    st.sync_hz = hz;
                    *dirty = true;
                }
            }
        });

        ui.add_space(tokens::M);
        ui.separator();
        ui.add_space(tokens::S);
        ui.label(tokens::body("方案 A：房主权威托管关键 NPC（合作枪战 / 通缉 / 波次）"));
        ui.add_space(tokens::XS);
        if ui
            .checkbox(&mut st.host_npcs, "启用房主托管关键 NPC（敌人 / 警察 / 波次怪 / 保镖）")
            .changed()
        {
            *dirty = true;
        }
        if ui
            .checkbox(&mut st.empty_ambient, "调低/清空本地随机路人与车流（推荐开启，避免各端穿模）")
            .changed()
        {
            *dirty = true;
        }
        if st.host_npcs {
            ui.add_space(tokens::XS);
            ui.horizontal_wrapped(|ui| {
                ui.label(tokens::caption("托管 NPC 上限："));
                for cap in [8u32, 16, 24, 32] {
                    let sel = st.max_host_npcs == cap;
                    if ui.selectable_label(sel, format!("{cap} 个")).clicked() && !sel {
                        st.max_host_npcs = cap;
                        *dirty = true;
                    }
                }
            });
            ui.label(
                RichText::new("房主统一计算这批关键 NPC 的 AI 与血量并以 10 Hz 分批下发；队友命中伤害自动回传房主结算。")
                    .size(tokens::CAPTION)
                    .color(theme::text_muted()),
            );
        }
    });
}

fn live_room_card(st: &mut CoopState, ui: &mut Ui, root: &Path, ini_path: &Path, dirty: &mut bool) {
    theme::card(ui, |ui| {
        ui.label(tokens::subtitle("实时房间成员与快捷操作"));
        ui.add_space(tokens::S);

        if st.live.peers.is_empty() {
            ui.label(
                RichText::new(if st.live.connected {
                    "当前房间只有你一人，把上方 6 位房间码发给好友加入即可。"
                } else {
                    "尚未进入联机房间。勾选上方「启用联机合作模式」后启动游戏，即可自动建房或按 6 位码加入（单人测试可选「单人回环测试 [::1]」）。"
                })
                .size(tokens::CAPTION)
                .color(theme::text_muted()),
            );
        } else {
            for p in &st.live.peers {
                egui::Frame::new()
                    .fill(theme::surface_inset())
                    .stroke(theme::stroke_soft())
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            let role = if p.is_host { "[房主]" } else { "[队友]" };
                            ui.label(
                                RichText::new(format!("{role} #{} {}", p.id, p.name))
                                    .size(tokens::CAPTION)
                                    .strong()
                                    .color(theme::text()),
                            );
                            let link_color = if p.p2p { theme::good() } else { theme::accent() };
                            ui.label(
                                RichText::new(if p.p2p { "P2P 直连" } else { "UDP 中继" })
                                    .size(tokens::CAPTION)
                                    .color(link_color),
                            );
                            ui.label(
                                RichText::new(if p.in_veh { "· 驾车中" } else { "· 步行" })
                                    .size(tokens::CAPTION)
                                    .color(theme::text_muted()),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "· 坐标 ({:.1}, {:.1}, {:.1})",
                                    p.pos[0], p.pos[1], p.pos[2]
                                ))
                                .size(tokens::CAPTION)
                                .color(Color32::from_white_alpha(150)),
                            );
                        });
                    });
                ui.add_space(tokens::XS);
            }
        }

        ui.add_space(tokens::S);
        ui.horizontal_wrapped(|ui| {
            if widgets::pill(ui, false, "立即保存配置") {
                *dirty = true;
            }
            if widgets::pill(ui, false, "打开 mods 目录") {
                let mods_dir = root.join("mods");
                let _ = std::fs::create_dir_all(&mods_dir);
                crate::app_update::open_url(&mods_dir.display().to_string());
            }
            if widgets::pill(ui, false, "编辑 jc-coop.ini") {
                if !ini_path.is_file() {
                    let _ = save_ini(st, ini_path);
                }
                crate::app_update::open_url(&ini_path.display().to_string());
            }
            if widgets::pill(ui, false, "恢复默认配置") {
                let keep_relay = st.relay_child.take();
                *st = CoopState::default();
                st.loaded = true;
                st.relay_child = keep_relay;
                *dirty = true;
            }
        });

        if let Some((msg, ok)) = &st.note {
            ui.add_space(tokens::XS);
            ui.label(
                RichText::new(msg)
                    .size(tokens::CAPTION)
                    .color(if *ok { theme::good() } else { theme::bad() }),
            );
        }

        ui.add_space(tokens::M);
        ui.separator();
        ui.add_space(tokens::S);
        ui.label(
            RichText::new(
                "快速上手：① 房主启动本机中继（或填写云服务器 IP:26910）→ 选「创建房间」并勾选启用 → 启动游戏即可自动生成 6 位房间码；\n\
                 ② 好友填写相同中继地址 → 选「输入 6 位码加入」填码 → 启动游戏自动汇合（先自动 UDP 打洞直连，被防火墙拦住自动走中继）；\n\
                 ③ 单人体验：直接选「单人回环测试 [::1]」启动游戏，无需中继即可看到实时环绕模拟队友与 4 个托管 NPC 遥测。",
            )
            .size(tokens::CAPTION)
            .color(theme::text_muted()),
        );
    });
}
