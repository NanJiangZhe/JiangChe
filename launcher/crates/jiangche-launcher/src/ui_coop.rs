//! Co-op standalone page: JiangChe 6-digit room-code multiplayer console.
//!
//! Manages `mods\jc-coop.ini`, local `bin\jc-relay.exe` start/stop, relay latency probing,
//! and live status from `mods\jc-coop-status.json` (room code, transport, peers, host-managed NPCs).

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
    // ReVIvedMP dedicated server direct connect (FiveM-style) state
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
            nickname: "Player".into(),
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
        "# JiangChe GTA VI co-op module config (disabled by default, 0 overhead)\n\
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
    std::fs::write(path, body).map_err(|e| format!("Failed to write mods\\jc-coop.ini: {e}"))
}

fn poll_status(st: &mut CoopState, status_path: &Path, revived_status_path: &Path) {
    if st.last_poll.elapsed() < Duration::from_millis(800) {
        return;
    }
    st.last_poll = Instant::now();
    // Clean up local relay process handle if it has exited.
    if let Some(child) = &mut st.relay_child
        && matches!(child.try_wait(), Ok(Some(_)))
    {
        st.relay_child = None;
    }
    // Poll ReVIvedMP client status (mods\revived-lan-status.json)
    // Observed format: {"revived":"0.1.173","phase":"joined","player_id":1,"in_world":true,"rtt_ms":3.04,"ghosts":[...]}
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
            let mut parts = vec!["Connected to dedicated server".to_string()];
            if let Some(id) = player_id {
                parts.push(format!("#{id}"));
            }
            if let Some(ms) = rtt {
                parts.push(format!("{ms} ms"));
            }
            if let Some(g) = ghosts {
                parts.push(format!("{g} other players"));
            }
            parts.join(" · ")
        } else if !phase.is_empty() {
            format!("Client state: {phase}")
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
                name: p["name"].as_str().unwrap_or("Player").to_string(),
                is_host: p["host"].as_bool().unwrap_or(false),
                p2p: p["p2p"].as_bool().unwrap_or(false),
                in_veh: p["in_veh"].as_bool().unwrap_or(false),
                pos,
            });
        }
    }
    st.live = live;
}

/// Send a JCC1 probe packet to test relay reachability and address resolution.
fn probe_relay(addr_str: &str) -> (String, bool) {
    let Ok(mut addrs) = addr_str.trim().to_socket_addrs() else {
        return ("Invalid address format. Use IP:port (e.g. 127.0.0.1:26910)".into(), false);
    };
    let Some(target) = addrs.next() else {
        return ("Failed to resolve relay server address".into(), false);
    };
    let bind = if target.is_ipv6() { "[::]:0" } else { "0.0.0.0:0" };
    let Ok(sock) = UdpSocket::bind(bind) else {
        return ("Failed to bind local UDP socket".into(), false);
    };
    let _ = sock.set_read_timeout(Some(Duration::from_millis(900)));
    // Send a minimal JoinRoom("000000") probe; an online relay replies immediately with RoomError.
    let mut pkt = Vec::with_capacity(16);
    pkt.extend_from_slice(b"JCC1");
    pkt.push(1); // VERSION
    pkt.push(3); // Kind::JoinRoom
    pkt.extend_from_slice(b"000000");
    pkt.push(1);
    pkt.push(b'p');
    let t0 = Instant::now();
    if let Err(e) = sock.send_to(&pkt, target) {
        return (format!("UDP send failed: {e}"), false);
    }
    let mut buf = [0u8; 256];
    match sock.recv_from(&mut buf) {
        Ok((n, _)) if n >= 6 && &buf[0..4] == b"JCC1" => {
            let ms = t0.elapsed().as_millis();
            (format!("Relay online ({target}), UDP RTT {ms} ms"), true)
        }
        Ok(_) => ("Received non-JCC1 response; please verify the port".into(), false),
        Err(_) => (
            format!("No response ({target}): confirm the relay server is running and UDP port is open"),
            false,
        ),
    }
}

pub fn page(app: &mut App, ui: &mut Ui) {
    let Some(root) = crate::picker::launcher_dir() else {
        ui.label(tokens::muted("Launcher root directory not found."));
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

        // Header
        ui.label(tokens::title("Multiplayer Co-op"));
        ui.add_space(tokens::XS);
        ui.label(
            RichText::new(
                "Built-in ReVIvedMP dedicated server direct connect (FiveM-style, custom servers, Lua plugins, proximity voice) and JiangChe 6-digit room-code co-op. Both are off by default with zero single-player overhead.",
            )
            .color(theme::text_muted())
            .size(tokens::BODY),
        );
        ui.add_space(tokens::L);

        // ================================================================
        // Section 1: ReVIvedMP Dedicated Server Direct Connect (v0.1.173)
        // ================================================================
        let revived_dll = crate::larp_direct::find_revived_dll(&root);
        let mut revived_dirty = false;
        theme::card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(tokens::subtitle("ReVIvedMP Direct Connect (FiveM Mode · v0.1.173)"));
                ui.add_space(tokens::S);
                widgets::chip(
                    ui,
                    if revived_dll.is_some() { Status::Good } else { Status::Bad },
                    match &revived_dll {
                        Some((_, true)) => "revived-lan.dll Active",
                        Some((_, false)) => "revived-lan.dll Ready (Off)",
                        None => "Missing mods\\revived-*-lan.dll",
                    },
                    "Connects directly to dedicated servers without the official ReVIved launcher or account",
                );
                ui.add_space(tokens::S);
                let (r_status, r_text) = if st.revived_live_ok {
                    (Status::Good, st.revived_live_text.clone())
                } else if !st.revived_live_text.is_empty() {
                    (Status::Warn, st.revived_live_text.clone())
                } else if st.revived.enabled {
                    (Status::Good, format!("Enabled · Target {}", st.revived.server.trim()))
                } else {
                    (Status::Warn, "Disabled (0 single-player overhead)".into())
                };
                widgets::chip(ui, r_status, &r_text, "Live status from mods\\revived-lan-status.json");
            });

            ui.add_space(tokens::S);
            ui.label(
                RichText::new(
                    "Connect directly to any ReVIvedMP 0.1.173 dedicated server (default UDP 7777) with player/vehicle sync, ambient traffic/peds, proximity voice chat, and server Lua plugins. When turned off, the DLL is automatically renamed to .disabled.",
                )
                .size(tokens::CAPTION)
                .color(theme::text_muted()),
            );

            ui.add_space(tokens::M);
            if ui
                .checkbox(
                    &mut st.revived.enabled,
                    RichText::new("Enable ReVIvedMP direct connect (auto-join on next launch)")
                        .size(tokens::BODY)
                        .strong(),
                )
                .changed()
            {
                revived_dirty = true;
            }

            ui.add_space(tokens::S);
            ui.horizontal_wrapped(|ui| {
                ui.label(tokens::caption("Server (IP:port): "));
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut st.revived.server)
                            .desired_width(210.0)
                            .hint_text("127.0.0.1:7777 or host:7777"),
                    )
                    .changed()
                {
                    revived_dirty = true;
                }
                if widgets::pill(ui, false, "Official Test Server") {
                    st.revived.server = "d95ff38918e6.ofalias.net:35728".to_string();
                    revived_dirty = true;
                }
                if widgets::pill(ui, false, "Local (127.0.0.1:7777)") {
                    st.revived.server = "127.0.0.1:7777".to_string();
                    revived_dirty = true;
                }
                ui.add_space(tokens::S);
                ui.label(tokens::caption("Nickname: "));
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut st.revived.name)
                            .desired_width(130.0)
                            .hint_text("1-24 bytes"),
                    )
                    .changed()
                {
                    revived_dirty = true;
                }
                ui.add_space(tokens::S);
                ui.label(tokens::caption("Password (optional): "));
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut st.revived.password)
                            .desired_width(110.0)
                            .password(true)
                            .hint_text("Leave blank if none"),
                    )
                    .changed()
                {
                    revived_dirty = true;
                }
            });

            ui.add_space(tokens::S);
            ui.horizontal_wrapped(|ui| {
                if ui
                    .checkbox(&mut st.revived.ambient, "Sync server ambient traffic (ambient)")
                    .changed()
                {
                    revived_dirty = true;
                }
                ui.add_space(tokens::M);
                if ui
                    .checkbox(&mut st.revived.ambient_peds, "Sync server ambient peds (ambient_peds)")
                    .changed()
                {
                    revived_dirty = true;
                }
            });

            ui.add_space(tokens::M);
            ui.horizontal_wrapped(|ui| {
                ui.add_enabled_ui(revived_dll.is_some(), |ui| {
                    if widgets::pill(ui, true, "Save & Join Server") {
                        st.revived.enabled = true;
                        revived_dirty = true;
                        launch_revived_now = true;
                    }
                });
                if widgets::pill(ui, false, "Save Config Only") {
                    revived_dirty = true;
                }
                if widgets::pill(ui, false, "View Client Log") {
                    let log_path = root.join("mods").join("revived-lan-client.log");
                    if log_path.is_file() {
                        crate::app_update::open_url(&log_path.display().to_string());
                    } else {
                        st.revived_note = Some(("mods\\revived-lan-client.log has not been generated yet (launch co-op once first).".into(), false));
                    }
                }
                if widgets::pill(ui, false, "Edit revived-mp.ini") {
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
                            "Saved and activated ReVIvedMP direct connect (target: {} · nickname: {}). Auto-joins on launch.",
                            st.revived.server.trim(),
                            crate::larp_direct::sanitize_revived_name(&st.revived.name)
                        )
                    } else if st.revived.enabled {
                        "Config saved, but mods\\revived-*-lan.dll was not found (check the mods folder).".into()
                    } else {
                        "Disabled ReVIvedMP and deactivated client DLL (zero single-player overhead).".into()
                    },
                    !st.revived.enabled || active,
                )),
                Err(e) => Some((e, false)),
            };
        }

        ui.add_space(tokens::L);

        // ================================================================
        // Section 2: JiangChe 6-Digit Room-Code Co-op (jc-coop)
        // ================================================================
        ui.label(tokens::subtitle("JiangChe 6-Digit Room-Code Co-op (jc-coop)"));
        ui.add_space(tokens::XS);
        ui.label(
            RichText::new(
                "Lightweight free-roam co-op framework (mods\\jc-coop.dll + bin\\jc-relay.exe): 6-digit room pairing, UDP P2P hole-punching with relay fallback, up to 8 players at 20 Hz velocity interpolation.",
            )
            .color(theme::text_muted())
            .size(tokens::CAPTION),
        );
        ui.add_space(tokens::S);

        // Top status overview card
        let mut dirty = false;
        theme::card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                widgets::chip(
                    ui,
                    if dll_ok { Status::Good } else { Status::Bad },
                    if dll_ok { "jc-coop.dll Ready" } else { "Missing mods\\jc-coop.dll" },
                    "Auto-loaded natively from mods\\ by the larp engine; off by default with zero overhead",
                );
                ui.add_space(tokens::S);
                widgets::chip(
                    ui,
                    if relay_exe.is_file() { Status::Good } else { Status::Warn },
                    if st.relay_child.is_some() {
                        "Local relay running (UDP 26910)"
                    } else if relay_exe.is_file() {
                        "jc-relay.exe Bundled"
                    } else {
                        "bin\\jc-relay.exe not found"
                    },
                    "Hosts can launch locally in one click or copy jc-relay.exe to a VPS",
                );
                ui.add_space(tokens::S);
                let (conn_status, conn_text) = if st.live.connected {
                    let trans = match st.live.transport.as_str() {
                        "p2p" => "P2P Direct",
                        "relay" => "UDP Relay",
                        "loopback" => "Loopback [::1]",
                        _ => "Connected",
                    };
                    (
                        Status::Good,
                        format!("{trans} · {} ms · {} peers · {} host NPCs", st.live.ping_ms, st.live.peer_count, st.live.synced_npcs),
                    )
                } else if !st.live.last_error.is_empty() {
                    (Status::Bad, format!("Connection failed: {}", st.live.last_error))
                } else if st.enabled {
                    (Status::Warn, "Enabled · Waiting for game launch".into())
                } else {
                    (Status::Warn, "Disabled (default off, 0 overhead)".into())
                };
                widgets::chip(ui, conn_status, &conn_text, "Live status from mods\\jc-coop-status.json");
            });

            ui.add_space(tokens::M);
            ui.horizontal_wrapped(|ui| {
                if ui
                    .checkbox(&mut st.enabled, RichText::new("Enable co-op mode (takes effect next launch)").size(tokens::BODY).strong())
                    .changed()
                {
                    dirty = true;
                }
                if st.live.connected && !st.live.room_code.is_empty() {
                    ui.add_space(tokens::L);
                    ui.label(
                        RichText::new(format!("Room code: {}", st.live.room_code))
                            .size(tokens::SUBTITLE)
                            .strong()
                            .color(theme::accent()),
                    );
                    if widgets::pill(ui, false, "Copy Code") {
                        ui.ctx().copy_text(st.live.room_code.clone());
                        st.note = Some((format!("Copied room code: {}", st.live.room_code), true));
                    }
                }
            });
        });

        ui.add_space(tokens::M);

        // Two-column main config: left = room & relay network, right = sync policy & host-managed NPCs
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

        // Bottom: live room peer list + quick actions + quick-start guide
        live_room_card(&mut st, ui, &root, &ini_path, &mut dirty);

        if dirty {
            st.note = match save_ini(&st, &ini_path) {
                Ok(()) => Some(("Co-op config saved to mods\\jc-coop.ini (takes effect on launch).".into(), true)),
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
        ui.label(tokens::subtitle("Room Mode & Relay Network"));
        ui.add_space(tokens::S);

        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("Mode: "));
            for (val, label) in [
                ("host", "Create Room (Host)"),
                ("join", "Join with 6-Digit Code"),
                ("loopback", "Solo Loopback Test [::1]"),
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
            ui.label(tokens::caption("Nickname: "));
            if ui
                .add(egui::TextEdit::singleline(&mut st.nickname).desired_width(140.0))
                .changed()
            {
                *dirty = true;
            }
            if st.mode == "join" {
                ui.add_space(tokens::S);
                ui.label(tokens::caption("Room Code: "));
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut st.room_code)
                            .desired_width(96.0)
                            .hint_text("e.g. 842916"),
                    )
                    .changed()
                {
                    *dirty = true;
                }
            }
        });

        ui.add_space(tokens::S);
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("Relay Address: "));
            if ui
                .add(
                    egui::TextEdit::singleline(&mut st.relay_addr)
                        .desired_width(210.0)
                        .hint_text("IP:26910 or host:26910"),
                )
                .changed()
            {
                *dirty = true;
            }
            // Poll background UDP ping probe without blocking the UI thread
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
                if probing { "Pinging..." } else { "Test Latency" },
            )
            .clicked()
            {
                let addr = st.relay_addr.clone();
                let (tx, rx) = std::sync::mpsc::channel();
                st.probe_rx = Some(rx);
                st.probe_result = Some(("Sending UDP probe packet in background...".into(), true));
                std::thread::spawn(move || {
                    let _ = tx.send(probe_relay(&addr));
                });
            }
            if widgets::pill(ui, false, "Local Default") {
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
        ui.label(tokens::body("Local Relay Server (bin\\jc-relay.exe)"));
        ui.label(
            RichText::new(
                "Supports dual-stack IPv6/IPv4, P2P UDP hole-punching first (0 relay bandwidth), and automatic relay fallback. Copy bin\\jc-relay.exe to any VPS and open UDP 26910 for internet play.",
            )
            .size(tokens::CAPTION)
            .color(theme::text_muted()),
        );
        ui.add_space(tokens::S);
        ui.horizontal_wrapped(|ui| {
            let running = st.relay_child.is_some();
            if relay_exe.is_file() && !running && widgets::pill(ui, false, "Start Local Relay (UDP 26910)") {
                match std::process::Command::new(relay_exe).spawn() {
                    Ok(child) => {
                        st.relay_child = Some(child);
                        st.note = Some(("Local relay jc-relay.exe started (UDP 26910).".into(), true));
                    }
                    Err(e) => {
                        st.note = Some((format!("Failed to start relay: {e}"), false));
                    }
                }
            }
            if running && widgets::secondary_button(ui, true, "Stop Local Relay").clicked() {
                if let Some(mut child) = st.relay_child.take() {
                    let _ = child.kill();
                    let _ = child.wait();
                }
                st.note = Some(("Local relay server stopped.".into(), true));
            }
        });
    });
}

fn sync_npc_card(st: &mut CoopState, ui: &mut Ui, dirty: &mut bool) {
    theme::card(ui, |ui| {
        ui.label(tokens::subtitle("Sync Policy & Host-Managed Key NPCs"));
        ui.add_space(tokens::S);

        ui.label(tokens::body("Player & Vehicle Sync"));
        ui.add_space(tokens::XS);
        if ui
            .checkbox(&mut st.sync_vehicles, "Smooth vehicle sync (100 ms velocity interpolation, steering, color, sirens)")
            .changed()
        {
            *dirty = true;
        }
        if ui
            .checkbox(&mut st.sync_passenger, "Allow passenger riding (driver controls vehicle movement)")
            .changed()
        {
            *dirty = true;
        }
        if ui
            .checkbox(&mut st.sync_weather, "Sync host world clock and weather")
            .changed()
        {
            *dirty = true;
        }
        if ui
            .checkbox(&mut st.show_nametags, "Show 3D teammate nametags and distance")
            .changed()
        {
            *dirty = true;
        }

        ui.add_space(tokens::XS);
        ui.horizontal_wrapped(|ui| {
            ui.label(tokens::caption("Sync Rate: "));
            for (hz, label) in [
                (10u32, "10 Hz (low bandwidth)"),
                (20u32, "20 Hz (recommended · ~2.5 KB/s)"),
                (30u32, "30 Hz (LAN ultra-smooth)"),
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
        ui.label(tokens::body("Mode A: Host-Authoritative Key NPCs (Co-op Combat / Wanted / Waves)"));
        ui.add_space(tokens::XS);
        if ui
            .checkbox(&mut st.host_npcs, "Enable host-managed key NPCs (enemies, police, wave spawns, bodyguards)")
            .changed()
        {
            *dirty = true;
        }
        if ui
            .checkbox(&mut st.empty_ambient, "Reduce/clear local random peds and traffic (recommended to avoid desync)")
            .changed()
        {
            *dirty = true;
        }
        if st.host_npcs {
            ui.add_space(tokens::XS);
            ui.horizontal_wrapped(|ui| {
                ui.label(tokens::caption("Host NPC Limit: "));
                for cap in [8u32, 16, 24, 32] {
                    let sel = st.max_host_npcs == cap;
                    if ui.selectable_label(sel, format!("{cap}")).clicked() && !sel {
                        st.max_host_npcs = cap;
                        *dirty = true;
                    }
                }
            });
            ui.label(
                RichText::new("Host simulates AI and health for these key NPCs and broadcasts at 10 Hz; client damage reports back to the host.")
                    .size(tokens::CAPTION)
                    .color(theme::text_muted()),
            );
        }
    });
}

fn live_room_card(st: &mut CoopState, ui: &mut Ui, root: &Path, ini_path: &Path, dirty: &mut bool) {
    theme::card(ui, |ui| {
        ui.label(tokens::subtitle("Live Room Members & Quick Actions"));
        ui.add_space(tokens::S);

        if st.live.peers.is_empty() {
            ui.label(
                RichText::new(if st.live.connected {
                    "You are currently alone in the room. Share the 6-digit room code above with friends to join."
                } else {
                    "Not in a co-op room yet. Enable co-op above and launch the game to host or join by code (or pick \"Solo Loopback Test [::1]\" to test alone)."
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
                            let role = if p.is_host { "[Host]" } else { "[Peer]" };
                            ui.label(
                                RichText::new(format!("{role} #{} {}", p.id, p.name))
                                    .size(tokens::CAPTION)
                                    .strong()
                                    .color(theme::text()),
                            );
                            let link_color = if p.p2p { theme::good() } else { theme::accent() };
                            ui.label(
                                RichText::new(if p.p2p { "P2P Direct" } else { "UDP Relay" })
                                    .size(tokens::CAPTION)
                                    .color(link_color),
                            );
                            ui.label(
                                RichText::new(if p.in_veh { "· In Vehicle" } else { "· On Foot" })
                                    .size(tokens::CAPTION)
                                    .color(theme::text_muted()),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "· Pos ({:.1}, {:.1}, {:.1})",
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
            if widgets::pill(ui, false, "Save Config Now") {
                *dirty = true;
            }
            if widgets::pill(ui, false, "Open mods Folder") {
                let mods_dir = root.join("mods");
                let _ = std::fs::create_dir_all(&mods_dir);
                crate::app_update::open_url(&mods_dir.display().to_string());
            }
            if widgets::pill(ui, false, "Edit jc-coop.ini") {
                if !ini_path.is_file() {
                    let _ = save_ini(st, ini_path);
                }
                crate::app_update::open_url(&ini_path.display().to_string());
            }
            if widgets::pill(ui, false, "Reset Defaults") {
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
                "Quick Start: (1) Host starts the local relay (or enters a VPS IP:26910), selects \"Create Room\", enables co-op, and launches to get a 6-digit code;\n\
                 (2) Friends enter the same relay address, choose \"Join with 6-Digit Code\", and launch to connect (UDP P2P first, relay fallback if firewalled);\n\
                 (3) Solo test: select \"Solo Loopback Test [::1]\" and launch to preview a simulated peer and 4 host-managed NPCs without any relay.",
            )
            .size(tokens::CAPTION)
            .color(theme::text_muted()),
        );
    });
}
