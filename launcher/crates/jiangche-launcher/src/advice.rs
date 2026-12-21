//! Hardware scoring and graphics recommendations: converts VRAM, CPU, and RAM into a
//! bottleneck score and a ready-to-apply set of launch settings.
//!
//! Why this gets its own screen: every knob in this port (console profile, resolution, DLSS,
//! frame generation, FPS cap) involves trade-offs that flip completely across VRAM tiers.
//! Each row explains *why* it is picked and *what to tweak* when something goes wrong,
//! based on our RTX 3070 8 GB measurements and known issue notes.
//!
//! The score only summarizes roughly where a machine sits; actual settings come from `Picks`.

use crate::options::{
    Console, DlssPreset, EngineFeatures, FpsCap, FrameGen, LaunchOptions, Preset, Resolution,
    ShadowQuality, Sharpen, TextureDetail, TextureQuality,
};
use crate::specs::Specs;

/// Hardware profile for this PC (GPU from DXGI, CPU and RAM from `specs`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Machine {
    pub specs: Specs,
    pub gpu: String,
    pub vram_gb: u32,
}

impl Machine {
    pub fn new(specs: Specs, gpu: Option<&str>, vram_bytes: u64) -> Self {
        Self {
            specs,
            gpu: gpu.unwrap_or("No GPU detected").to_string(),
            // 8 GiB cards often report ~7.6 GiB in DXGI; round back to 8 so users do not see "7 GB".
            vram_gb: crate::specs::round_gb(vram_bytes),
        }
    }

    /// Whether this is an NVIDIA GPU (supports DLSS upscaling).
    pub fn is_nvidia(&self) -> bool {
        let upper = self.gpu.to_ascii_uppercase();
        ["NVIDIA", "GEFORCE", "RTX", "GTX", "QUADRO"]
            .iter()
            .any(|mark| upper.contains(mark))
    }

    /// Whether this is an Intel GPU (supports JiangChe's Intel XeSS 2.0 upscaling).
    pub fn is_intel(&self) -> bool {
        let upper = self.gpu.to_ascii_uppercase();
        upper.contains("INTEL") || upper.contains("ARC")
    }

    /// Whether the GPU supports native NVIDIA hardware optical-flow 2x frame generation (RTX 40/50).
    pub fn supports_native_dlss_fg(&self) -> bool {
        self.is_nvidia() && crate::options::dlss_framegen_capable(&self.gpu)
    }

    /// Whether the GPU supports native NVIDIA 4x multi-frame generation (RTX 50).
    pub fn supports_native_mfg(&self) -> bool {
        self.is_nvidia() && crate::options::native_multi_frame(&self.gpu)
    }
}

/// One recommendation row: setting / recommended value / rationale and tuning tip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub item: &'static str,
    pub value: String,
    pub why: &'static str,
}

/// The set of options applied by one-click recommendation (and on first launch).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picks {
    pub preset: Preset,
    pub resolution: Resolution,
    pub console: Console,
    pub framegen: FrameGen,
    /// Frame generator override (`""` = auto by framegen choice; `"mvfg"` = universal motion-vector FG).
    pub frame_generator_override: String,
    /// Upscaler engine (DLSS on NVIDIA, XeSS 2.0 on Intel, FSR on AMD).
    pub upscaler: crate::options::UpscalerKind,
    /// Upscaler quality preset (shared by DLSS / XeSS / FSR):
    /// 20 GB+ flagship NVIDIA gets `Quality`, 16 GB gets `Balanced`, 8 GB gets `UltraPerformance`.
    pub dlss_mode: crate::options::DlssMode,
    pub fps_cap: FpsCap,
    pub dlss_preset: DlssPreset,
    /// Texture budget tier (`VICTORY_TEXTURE_ROOM_PERCENT`).
    pub texture: TextureQuality,
    /// Darner texture detail tier (`DARNER_TEXTURE_QUALITY`, no shader recompile).
    pub texture_detail: TextureDetail,
    /// Darner NIS sharpening (recovers crispness at lower internal resolutions, live).
    pub sharpen: Sharpen,
    /// Sampled texture residency priority (Darner measured 10.7 ms/frame slower even on 3090; off by default).
    pub engine_features: EngineFeatures,
    /// Shadow quality (title settings object +0x188). Defaults to Auto (by VRAM).
    pub shadow_quality: ShadowQuality,
    /// Skip 320+ useless `XboxBvhBuilder` builds per frame when RT is off (on by default, no recompile).
    pub bvh_stub: bool,
    /// Auto-trigger F8/F7 safety flush under low commit memory pressure (on by default, no recompile).
    pub auto_flush: bool,
    /// Transient render-target memory aliasing (`DARNER_ALIAS_TARGETS=2`): experimental, off by default.
    pub alias_targets: bool,
    /// Switch to English IME on game launch (on by default to prevent candidate popups on WASD).
    pub ime_english: bool,
    /// NVIDIA Reflex low latency (`DARNER_REFLEX`). Off by default: only relevant on NVIDIA and
    /// trades slight GPU overhead for latency, so let the user opt in.
    pub reflex: crate::options::ReflexMode,
    /// Texture LOD Bias (`DARNER_MIP_BIAS`, 20 steps). Off by default: let engine and DLSS choose mip levels.
    pub mip_bias: crate::options::MipBias,
    /// Sharpening filter (`DARNER_SHARPENER`). Always NIS: sharpens edges without amplifying grain.
    pub sharpener: crate::options::Sharpener,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Advice {
    /// 0-100, percentage of the **weakest component**, not an average: a PC with a strong GPU
    /// and only 8 GB RAM still stalls on paging even if the average looks good.
    pub score: u32,
    /// Individual scores and maximums for GPU, CPU, and RAM.
    pub parts: Vec<Part>,
    /// Extra caution shown for low-VRAM GPUs (8 GB and below).
    pub caution: Option<&'static str>,
    /// VRAM tier label shown in the UI.
    pub tier: &'static str,
    pub rows: Vec<Row>,
    pub picks: Picks,
    /// One-line summary under the score (includes the bottleneck component name).
    pub verdict: String,
    /// Community benchmark row for this VRAM tier (PortWatch Lab), if available.
    pub community: Option<Community>,
}

/// One scored hardware component: GPU / CPU / RAM.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub name: &'static str,
    pub points: u32,
    pub max: u32,
}

impl Part {
    /// Percentage of the maximum score achieved (rounded to nearest integer).
    pub fn percent(&self) -> u32 {
        if self.max == 0 {
            return 0;
        }
        (self.points * 100 + self.max / 2) / self.max
    }
}

/// Public statistics from PortWatch Lab (`portwatch-vi.xyz/api/lab/stats/victory-nvidia`).
/// Test condition is **1440p render -> 4K output with no frame generation**, so numbers are
/// naturally lower than this launcher's default 720p/1080p + frame gen setup.
#[derive(Debug, Clone, PartialEq)]
pub struct Community {
    pub vram_gb: u32,
    pub reports: u32,
    pub median_fps: f32,
    /// Number of reports hitting out-of-VRAM (PortWatch `out` field).
    pub out_of_vram: u32,
    /// Numbers for this exact GPU model, if matched.
    pub card: Option<CardRow>,
    /// Snapshot timestamp (Unix seconds).
    pub at: u64,
    /// True if fetched live in this session (otherwise cached or bundled snapshot).
    pub live: bool,
    /// True if falling back to the bundled offline snapshot.
    pub bundled: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CardRow {
    pub name: String,
    pub reports: u32,
    pub median_fps: f32,
}

/// Bundled fallback snapshot (captured 2026-11-30: 30 days, 248 testers, 254 reports).
/// Used when live community data is unavailable.
pub fn community_for(vram_gb: u32) -> Option<Community> {
    const ROWS: [(u32, u32, f32, u32); 4] = [
        (8, 43, 7.0, 34),
        (12, 47, 9.4, 18),
        (16, 55, 13.7, 18),
        (24, 10, 19.7, 2),
    ];
    ROWS.iter()
        .filter(|(gb, _, _, _)| *gb <= vram_gb.max(8))
        .next_back()
        .map(|&(vram, reports, median, out)| Community {
            vram_gb: vram,
            reports,
            median_fps: median,
            out_of_vram: out,
            card: None,
            at: 1_796_006_198,
            live: false,
            bundled: true,
        })
}

/// Pick the matching VRAM tier row (plus exact GPU model row if found) from a snapshot.
pub fn community_from(
    snapshot: &crate::portwatch::Snapshot,
    vram_gb: u32,
    gpu: &str,
) -> Option<Community> {
    let row = snapshot.row_for(vram_gb)?;
    Some(Community {
        vram_gb: row.vram_gb,
        reports: row.reports,
        median_fps: row.median_fps,
        out_of_vram: row.out_of_vram,
        card: snapshot.card_for(gpu).map(|card| CardRow {
            name: card.name.clone(),
            reports: card.reports,
            median_fps: card.median_fps,
        }),
        at: snapshot.at,
        live: snapshot.fresh,
        bundled: snapshot.bundled,
    })
}

/// GPU score (max 55): mostly VRAM capacity with a small generation bonus.
fn gpu_points(vram_gb: u32, name: &str) -> u32 {
    let memory = match vram_gb {
        0 => 6,
        1..=6 => 14,
        7..=8 => 20,
        9..=12 => 30,
        13..=16 => 42,
        _ => 48,
    };
    let upper = name.to_ascii_uppercase();
    let generation = if upper.contains("RTX 50") || upper.contains("RTX50") {
        7
    } else if upper.contains("RTX 40") || upper.contains("RTX40") || upper.contains("RX 9") || upper.contains("RX9") {
        5
    } else if upper.contains("RTX 30") || upper.contains("RTX30") {
        3
    } else if upper.contains("RX 7") || upper.contains("RX7") {
        3
    } else if upper.contains("RTX 20") || upper.contains("GTX 16") || upper.contains("RX 6") || upper.contains("RX6") {
        1
    } else {
        0
    };
    (memory + generation).min(55)
}

/// CPU score (max 30): based on thread count plus bonuses for large cache / newer architectures.
fn cpu_points(threads: usize, name: &str) -> u32 {
    let base: u32 = match threads {
        0..=7 => 8,
        8..=11 => 12,
        12..=15 => 17,
        16..=23 => 21,
        _ => 24,
    };
    let upper = name.to_ascii_uppercase();
    let bonus: u32 = if upper.contains("X3D") {
        6
    } else if ["285K", "265K", "14900", "14700"]
        .iter()
        .any(|m| upper.contains(m))
    {
        5
    } else if ["13900", "13700", "13600", "14600", "12700", "12900"]
        .iter()
        .any(|m| upper.contains(m))
    {
        3
    } else {
        0
    };
    // Laptop H/HX parts throttle toward ~80% under sustained load; deduct slightly.
    let mobile: u32 = if upper.contains('H') && !upper.contains("HEDT") {
        2
    } else {
        0
    };
    (base + bonus).saturating_sub(mobile).min(30)
}

/// RAM score (max 15): 16 GB is the baseline for this title; 32 GB gives headroom.
fn ram_points(gb: u32) -> u32 {
    match gb {
        0..=11 => 3,
        12..=15 => 7,
        16..=23 => 12,
        24..=31 => 13,
        _ => 15,
    }
}

fn tier_of(vram_gb: u32) -> &'static str {
    match vram_gb {
        0..=6 => "6 GB tier",
        7..=9 => "8 GB tier",
        10..=13 => "12 GB tier",
        _ => "16 GB tier",
    }
}

/// Compute recommended launch settings from VRAM, GPU vendor/generation (RTX 50 / RTX 40 /
/// RTX 20-30 / Intel Arc / AMD), RAM, and CPU. Shared by first-launch setup and the
/// "Apply Recommended Settings" button.
pub fn picks_for(machine: &Machine) -> Picks {
    let vram_gb = machine.vram_gb;
    let nvidia = machine.is_nvidia();
    let intel = machine.is_intel();
    let _native_dlss_fg = machine.supports_native_dlss_fg();
    let native_mfg = machine.supports_native_mfg();
    // Pick upscaler by GPU vendor: DLSS on NVIDIA, XeSS 2.0 on Intel, FSR on AMD.
    let upscaler = if nvidia {
        crate::options::UpscalerKind::Dlss
    } else if intel {
        crate::options::UpscalerKind::Xess
    } else {
        crate::options::UpscalerKind::Fsr
    };
    // RTX 40/50 use direct NGX DLSS 2x; RTX 20/30 use Streamline + sm86 DLSS 2x;
    // AMD / Intel use FSR 3 2x (neither vodka-077 nor vodka-rdna ships legacy mvfg).
    let _amd = !nvidia && !intel;
    let fg_override = String::new();
    let fg_default = if nvidia { FrameGen::Dlss } else { FrameGen::Fsr3 };
    let fg_high = if !nvidia {
        FrameGen::Fsr3
    } else if native_mfg {
        FrameGen::Dlss4x
    } else {
        FrameGen::Dlss
    };
    let mut picks = match vram_gb {
        0..=6 => Picks {
            preset: Preset::Auto,
            resolution: Resolution::P720,
            console: Console::SeriesS,
            framegen: fg_default,
            frame_generator_override: fg_override,
            upscaler,
            dlss_mode: crate::options::DlssMode::Performance,
            fps_cap: FpsCap::Unlimited,
            dlss_preset: DlssPreset::Default,
            texture: TextureQuality::Save,
            texture_detail: TextureDetail::Low,
            sharpen: Sharpen::Crisp,
            engine_features: EngineFeatures::Off,
            shadow_quality: ShadowQuality::Auto,
            bvh_stub: true,
            auto_flush: true,
            alias_targets: false,
            ime_english: true,
            // Leave both off across all tiers (engine defaults).
            reflex: crate::options::ReflexMode::Off,
            mip_bias: crate::options::MipBias::Off,
            sharpener: crate::options::Sharpener::Nis,
        },
        7..=9 => Picks {
            preset: Preset::Auto,
            resolution: Resolution::P1080,
            console: Console::SeriesS,
            framegen: fg_default,
            frame_generator_override: fg_override,
            upscaler,
            dlss_mode: crate::options::DlssMode::UltraPerformance,
            fps_cap: FpsCap::Unlimited,
            dlss_preset: DlssPreset::Default,
            texture: TextureQuality::Auto,
            // Measured on 8 GB: Medium texture detail (-1 level) sharply reduces VRAM pressure
            // and 0x887A0005 device-lost crashes.
            texture_detail: TextureDetail::Medium,
            sharpen: Sharpen::Soft,
            engine_features: EngineFeatures::Auto,
            shadow_quality: ShadowQuality::Auto,
            bvh_stub: true,
            auto_flush: true,
            alias_targets: false,
            ime_english: true,
            // Leave both off across all tiers (engine defaults).
            reflex: crate::options::ReflexMode::Off,
            mip_bias: crate::options::MipBias::Off,
            sharpener: crate::options::Sharpener::Nis,
        },
        10..=13 => Picks {
            preset: Preset::Auto,
            // 12 GB AMD/Intel stays steadier at 1080p; NVIDIA uses 1440p + Performance (matches VODKA 0.8.1 Series X 50%).
            resolution: if nvidia { Resolution::P1440 } else { Resolution::P1080 },
            console: Console::SeriesX,
            framegen: fg_default,
            frame_generator_override: fg_override,
            upscaler,
            dlss_mode: crate::options::DlssMode::Performance,
            fps_cap: FpsCap::Unlimited,
            dlss_preset: DlssPreset::K,
            texture: TextureQuality::Auto,
            texture_detail: TextureDetail::Full,
            sharpen: Sharpen::Off,
            engine_features: EngineFeatures::Auto,
            shadow_quality: ShadowQuality::Auto,
            bvh_stub: true,
            auto_flush: true,
            alias_targets: false,
            ime_english: true,
            // Leave both off across all tiers (engine defaults).
            reflex: crate::options::ReflexMode::Off,
            mip_bias: crate::options::MipBias::Off,
            sharpener: crate::options::Sharpener::Nis,
        },
        _ => Picks {
            preset: Preset::Auto,
            resolution: Resolution::P1440,
            console: Console::SeriesX,
            framegen: fg_high,
            frame_generator_override: fg_override,
            upscaler,
            // 20 GB+ flagship NVIDIA gets Quality; 16 GB uses Balanced to stay ahead of stock Series X 50%.
            dlss_mode: if nvidia && vram_gb >= 20 {
                crate::options::DlssMode::Quality
            } else {
                crate::options::DlssMode::Balanced
            },
            fps_cap: FpsCap::Unlimited,
            dlss_preset: DlssPreset::K,
            texture: TextureQuality::Ultra,
            texture_detail: TextureDetail::Full,
            sharpen: Sharpen::Off,
            // Upstream Darner measured sampled residency 10.7 ms/frame slower even on RTX 3090 24 GB; Auto stays off.
            engine_features: EngineFeatures::Auto,
            shadow_quality: ShadowQuality::Auto,
            bvh_stub: true,
            auto_flush: true,
            alias_targets: false,
            ime_english: true,
            // Leave both off across all tiers (engine defaults).
            reflex: crate::options::ReflexMode::Off,
            mip_bias: crate::options::MipBias::Off,
            sharpener: crate::options::Sharpener::Nis,
        },
    };
    // Under 16 GB system RAM: step down texture budget and detail by one level to avoid commit exhaustion.
    if machine.specs.ram_gb > 0 && machine.specs.ram_gb < 16 {
        picks.texture = match picks.texture {
            TextureQuality::Ultra => TextureQuality::High,
            TextureQuality::High => TextureQuality::Balanced,
            TextureQuality::Balanced => TextureQuality::Save,
            TextureQuality::Auto => TextureQuality::Save,
            other => other,
        };
        if picks.texture_detail == TextureDetail::Full {
            picks.texture_detail = TextureDetail::High;
        }
    }
    // Under 8 CPU threads: fall back to Series S and cap output at 1080p since submission threads bottleneck first.
    if machine.specs.threads > 0 && machine.specs.threads < 8 {
        picks.console = Console::SeriesS;
        picks.resolution = Resolution::P1080;
    }
    picks
}

/// Apply recommended/default picks to `LaunchOptions` (shared by first-launch setup and the UI button).
pub fn apply_to(picks: &Picks, options: &mut LaunchOptions) {
    options.preset = picks.preset;
    options.resolution = picks.resolution;
    options.console = picks.console;
    options.framegen = picks.framegen;
    options.fg_backend = crate::options::FgBackend::Auto;
    options.frame_generator_override = picks.frame_generator_override.clone();
    options.upscaler = picks.upscaler;
    options.mfg_mode = crate::options::MfgMode::Auto;
    if picks.framegen.multiplier().is_some() || !picks.dlss_mode.is_on() {
        options.smooth_motion = false;
    }
    options.dlss_mode = picks.dlss_mode;
    options.fps_cap = picks.fps_cap;
    options.dlss_preset = picks.dlss_preset;
    options.texture = picks.texture;
    options.texture_detail = picks.texture_detail;
    options.sharpen = picks.sharpen;
    options.engine_features = picks.engine_features;
    options.shadow_quality = picks.shadow_quality;
    options.bvh_stub = picks.bvh_stub;
    options.auto_flush = picks.auto_flush;
    options.alias_targets = picks.alias_targets;
    options.ime_english = picks.ime_english;
    // These four options were added later; reset them here too so "Apply Recommended" always yields a clean baseline.
    options.reflex = picks.reflex;
    options.mip_bias = picks.mip_bias;
    options.sharpener = picks.sharpener;
    // Graphics heap twin: stays off by default (even on capable hardware, matching upstream).
    options.heap_twin = false;
    // Follow system language by default.
    options.ui_language = crate::options::UiLanguage::Auto;
    // Reset streaming VRAM budget to engine auto (avoids +0x2279daa crashes from forcing it too low on 6 GB cards).
    options.vram_budget_mb = 0;
    // Ray tracing is experimental; reset both fields to off in recommended baseline.
    options.raytracing = false;
    options.rt_mode = crate::options::RtMode::Off;
}

fn rows_for(machine: &Machine, picks: &Picks) -> Vec<Row> {
    let vram_gb = machine.vram_gb;
    let nvidia = machine.is_nvidia();
    let eight = vram_gb <= 9;
    vec![
        Row {
            item: "Console profile",
            value: picks.console.label().to_string(),
            why: if eight {
                "Series S renders internally at 1280x720. On 8 GB cards the bottleneck is VRAM bandwidth and commit size, not resolution. \
                 Switch to Series X if textures or distant views look soft; stay on Series S if FPS drops or CPU is maxed."
            } else {
                "With enough VRAM, use Series X: paired with larp's native 1080p/1440p render paths, it delivers sharper detail without forcing 4K."
            },
        },
        Row {
            item: "Output resolution",
            value: picks.resolution.label().to_string(),
            why: if eight {
                "1080p output. Pushing higher only tightens VRAM and lowers frame rates; a steady 1080p beats a stuttering 1440p."
            } else if !nvidia && vram_gb <= 13 {
                "12 GB AMD/Intel GPUs run steadier at native 1080p output."
            } else {
                "1440p output (native 2K instead of the console default 4K). Drop to 1080p if VRAM gets tight."
            },
        },
        Row {
            item: "Upscaler engine & mode",
            value: {
                let engine = match picks.upscaler {
                    crate::options::UpscalerKind::Dlss => "DLSS",
                    crate::options::UpscalerKind::Xess => "Intel XeSS 2.0",
                    crate::options::UpscalerKind::Fsr => "AMD FSR",
                    _ => "Auto upscaler",
                };
                match picks.dlss_mode {
                    crate::options::DlssMode::Dlaa => format!("{engine} Native AA (1.0)"),
                    crate::options::DlssMode::Quality => format!("{engine} Quality (0.67 internal)"),
                    crate::options::DlssMode::Balanced => format!("{engine} Balanced (0.58 internal)"),
                    crate::options::DlssMode::Performance => format!("{engine} Performance (0.5 internal)"),
                    crate::options::DlssMode::UltraPerformance => format!("{engine} Ultra Performance (0.33 internal)"),
                    crate::options::DlssMode::Off => "Off (native render)".to_string(),
                }
            },
            why: if machine.is_intel() {
                "Intel Arc GPUs automatically use JiangChe's Intel XeSS 2.0 hardware upscaling for a big FPS boost with crisp edges."
            } else if !nvidia {
                "AMD GPUs automatically use the AMD FSR upscaling pipeline instead of brute-forcing native resolution."
            } else if picks.dlss_mode == crate::options::DlssMode::Dlaa {
                "20 GB+ flagship cards get native DLAA for the cleanest edges; switch back to Quality anytime if you want higher FPS."
            } else if picks.dlss_mode == crate::options::DlssMode::UltraPerformance {
                "8 GB GPUs default to Ultra Performance (0.33) to sharply lower pixel and VRAM commit pressure. Pair with sharpening for crispness, or switch to Performance if it looks soft."
            } else {
                "Ghosting or shimmering edges -> Quality + preset M/K; need more FPS -> Performance / Ultra Performance."
            },
        },
        Row {
            item: "Frame generation",
            value: if picks.frame_generator_override == "mvfg" {
                "MVFG universal FG (2x)".to_string()
            } else {
                match picks.framegen {
                    FrameGen::Dlss => "DLSS 2x".to_string(),
                    FrameGen::Dlss3x => "DLSS 3x".to_string(),
                    FrameGen::Dlss4x => "DLSS 4x".to_string(),
                    FrameGen::Fsr3 => "FSR 3 (2x)".to_string(),
                    _ => "Off".to_string(),
                }
            },
            why: if picks.frame_generator_override == "mvfg" {
                "No RTX 40/50 hardware optical flow detected (RTX 20/30, AMD, or Intel). Uses universal MVFG 2x motion-vector frame gen to double frame rate; switch to Off or FSR 3 anytime in Settings."
            } else if eight {
                "Stick to 2x on 8 GB cards: 3x/4x needs extra optical-flow buffers that compete with the texture budget and can leave large blank areas after loading."
            } else if vram_gb <= 13 {
                "2x is safest on 12 GB cards (38% of community 12 GB reports hit VRAM warnings); try 4x manually if you have headroom."
            } else {
                "RTX 50 16 GB+ natively supports 4x multi-frame generation; drop to 2x anytime if you prefer lower input latency."
            },
        },
        Row {
            item: "Texture detail (no recompile)",
            value: picks.texture_detail.label().to_string(),
            why: "Native larp texture scaling that never recompiles shaders: Low for <=6 GB, High/Medium for 8 GB to prevent OOM, Full for 12 GB+.",
        },
        Row {
            item: "Sharpening (NIS)",
            value: picks.sharpen.label().to_string(),
            why: "Soft or Crisp sharpening restores edge clarity at low internal resolutions (720p / Series S) with nearly zero cost. Leave Off at native 1440p/Quality. Adjustable live in F1.",
        },
        Row {
            item: "FPS cap",
            value: picks.fps_cap.label().to_string(),
            why: if picks.fps_cap == FpsCap::Unlimited {
                "Unlimited. Works both with and without frame generation (wired to both run and play paths since v2.0.0)."
            } else {
                "Capped at 60 FPS for steadier frame pacing when FPS fluctuates; switch back to Unlimited for minimum latency."
            },
        },
        Row {
            item: "DLSS model",
            value: if nvidia { picks.dlss_preset.label().to_string() } else { "N/A (non-NVIDIA)".to_string() },
            why: "Default preset M (Transformer 4.5) is the newest and most stable; K is the older Transformer model. Switching only affects image quality, not FPS, and can also be changed in F1.",
        },
        Row {
            item: "Frame generation backend",
            value: if nvidia { "Auto (NVIDIA Streamline)".to_string() } else { "FSR Frame Gen".to_string() },
            why: if nvidia {
                "DLSS frame generation automatically selects NVIDIA Streamline (sl.dlss_g + sl.reflex). You can switch back to the native NGX backend anytime in F1 -> Frame Gen."
            } else {
                "Non-NVIDIA GPUs automatically use AMD FSR frame generation without touching the Streamline swap chain."
            },
        },
        Row {
            item: "VRAM streaming budget (stream_budget)",
            value: if vram_gb <= 6 {
                "Auto (do not lower manually)".to_string()
            } else if eight {
                "3600 MB (8 GB sweet spot)".to_string()
            } else {
                "Auto (or 4500-5000 MB)".to_string()
            },
            why: if vram_gb <= 6 {
                "6 GB cards must leave this on Auto so the engine allocates dynamically: forcing stream_budget too low triggers a +0x2279daa crash during cutscene pre-streaming. Lower texture tier and use Series S instead."
            } else if eight {
                "3600 MB tested most stable on 8 GB GPUs (prevents paging/VRAM stalls). Freely adjustable in Advanced Settings or F1 -> Memory."
            } else {
                "12 GB+ GPUs can leave this on Auto or set 4500-5000 MB to keep more textures resident in VRAM."
            },
        },
        Row {
            item: "NVIDIA shader heap (0x001ABC0F)",
            value: if !nvidia {
                "N/A (non-NVIDIA)".to_string()
            } else if vram_gb >= 22 {
                "4096 MiB (24 GB+ auto)".to_string()
            } else if vram_gb >= 11 {
                "2048 MiB (12-16 GB auto)".to_string()
            } else {
                "1024 MiB (8-10 GB auto)".to_string()
            },
            why: "NVIDIA drivers default to a 512 MiB shader heap, which easily causes 0x887A0005 device-lost crashes after a few minutes. The launcher scales this automatically by VRAM; also editable in Toolbox or F1 -> Memory.",
        },
        Row {
            item: "Skip face & heat-haze post-processing",
            value: "On (LARP_LEAVE_OUT)".to_string(),
            why: "Skips two console post-process passes known to cause facial ghosting and heat-haze artifacts, with zero side effects and a slight FPS gain.",
        },
        Row {
            item: "NVIDIA Reflex Low Latency",
            value: if nvidia { "Off (available for lower latency)" } else { "N/A (NVIDIA only)" }.to_string(),
            why: if nvidia {
                "Reduces mouse/controller-to-display latency without hurting FPS. Boost uses a little extra GPU power to keep clocks higher, which may slightly raise FPS with minor variance. Off by default so you decide by feel."
            } else {
                "Reflex is NVIDIA-only; it has no effect on AMD or Intel GPUs."
            },
        },
        Row {
            item: "Texture LOD Bias",
            value: "Off (engine / DLSS auto)".to_string(),
            why: "20 manual offset steps: negative values look sharper but shimmer at low resolution, while positive values soften distant views. Left Off so the engine picks based on render scale.",
        },
        Row {
            item: "Graphics heap twin (experimental)",
            value: if !nvidia { "N/A" } else { "Off (enable only if supported)" }.to_string(),
            why: "Requires Windows 11 24H2 (build 26100+), Resizable BAR enabled in BIOS, and driver 621.14+. With all three it saves >10 ms/frame; missing any one leaves pure write-watch overhead with no twin buffer.",
        },
        Row {
            item: "Shadow quality",
            value: match picks.shadow_quality {
                ShadowQuality::Auto => {
                    if machine.vram_gb >= 12 {
                        ShadowQuality::High
                    } else {
                        ShadowQuality::Low
                    }
                }
                quality => quality,
            }
            .label()
            .to_string(),
            why: "Selects shadow tier automatically by VRAM: Low for 8 GB, High for 12 GB and above.",
        },
        Row {
            item: "Ray tracing",
            value: "Off".to_string(),
            why: "Off by default in recommended presets so experimental ray tracing paths do not hurt stability.",
        },
        Row {
            item: "Sampled texture residency",
            value: picks.engine_features.label().to_string(),
            why: picks.engine_features.description(),
        },
        Row {
            item: "Skip empty BVH builds",
            value: if picks.bvh_stub { "On" } else { "Off" }.to_string(),
            why: "Skips unused BVH builds when ray tracing is off, cutting wasted CPU work each frame.",
        },
        Row {
            item: "Long-session anti-crash flush",
            value: if picks.auto_flush { "On" } else { "Off" }.to_string(),
            why: "Automatically flushes caches under low commit memory pressure to reduce crashes in long sessions.",
        },
        Row {
            item: "Transient target aliasing",
            value: if picks.alias_targets { "On" } else { "Off" }.to_string(),
            why: "Off by default to avoid extra synchronization risks from aliased render target reuse.",
        },
    ]
}

/// Score, classify, and build recommendation rows (using the bundled community snapshot).
pub fn advise(machine: &Machine) -> Advice {
    advise_with(machine, None)
}

/// Extra caution for cards at or below 8 GB VRAM, where both VRAM and RAM run tight.
fn vram_caution(vram_gb: u32) -> Option<&'static str> {
    (vram_gb > 0 && vram_gb <= 8).then_some(
        "8 GB VRAM is the tight threshold for this port: RTX 3060 Ti / 4060 / 5060 logs routinely hit \
         7.0-7.2 GB VRAM with 3.9-6.6 GB spilled to shared memory, followed by 0x887A0005 (device removed) \
         or 0x8007000E (out of memory). Keep Textures on Auto, drop to Save VRAM (70%) if backgrounds turn \
         white/vanish or crash, close VRAM-heavy apps (browsers, Wallpaper Engine), and stick to 2x frame gen.",
    )
}

/// Like [`advise`], preferring a live community snapshot (`portwatch::load`) over the bundled fallback.
pub fn advise_with(machine: &Machine, snapshot: Option<&crate::portwatch::Snapshot>) -> Advice {
    let gpu = gpu_points(machine.vram_gb, &machine.gpu);
    let cpu = cpu_points(machine.specs.threads, &machine.specs.cpu);
    let ram = ram_points(machine.specs.ram_gb);
    let parts = vec![
        Part { name: "GPU", points: gpu, max: 55 },
        Part { name: "CPU", points: cpu, max: 30 },
        Part { name: "RAM", points: ram, max: 15 },
    ];
    // Score is the **weakest component's** percentage: any single bottleneck forces lower settings,
    // whereas an average would hide it (e.g. 8 GB VRAM + 32 GB RAM looking "comfortable").
    let weakest = parts
        .iter()
        .min_by_key(|part| part.percent())
        .cloned()
        .unwrap_or(Part { name: "GPU", points: 0, max: 55 });
    let score = weakest.percent();
    let tier = tier_of(machine.vram_gb);
    let picks = picks_for(machine);
    let rows = rows_for(machine, &picks);
    let summary = match score {
        0..=24 => "Aim for 720p + frame gen just to get running; do not expect high FPS.",
        25..=44 => "Playable at 720p / 1080p; higher resolutions will drop into single digits.",
        45..=64 => "Solid at 1080p; going higher will rely on DLSS/FSR upscaling.",
        65..=84 => "Can step up to 1440p; 4K still needs upscaling.",
        _ => "Handles 4K well; single-core CPU submission becomes the main bottleneck.",
    };
    let verdict = format!(
        "Weakest link is {} ({}/{}, {}%): {summary}",
        weakest.name,
        weakest.points,
        weakest.max,
        weakest.percent()
    );
    Advice {
        score,
        caution: vram_caution(machine.vram_gb),
        parts,
        tier,
        rows,
        picks,
        verdict,
        community: snapshot
            .and_then(|snapshot| community_from(snapshot, machine.vram_gb, &machine.gpu))
            .or_else(|| community_for(machine.vram_gb)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn machine(vram: u32, cpu: &str, threads: usize, ram: u32) -> Machine {
        Machine {
            specs: Specs {
                cpu: cpu.to_string(),
                cpu_full: cpu.to_string(),
                physical_cores: (threads / 2).max(1),
                threads,
                ram_gb: ram,
                screen_width: 1920,
                screen_height: 1080,
            },
            gpu: "NVIDIA GeForce RTX 3070".to_string(),
            vram_gb: vram,
        }
    }

    /// Applying recommendations must also reset the newer settings instead of leaving stale values behind.
    #[test]
    fn applying_the_advice_resets_the_newer_settings_too() {
        for vram in [6u32, 8, 12, 24] {
            let advice = advise(&machine(vram, "i7-13700K", 24, 32));
            // Dirty the options with non-default values first.
            let mut options = crate::options::LaunchOptions::default();
            options.reflex = crate::options::ReflexMode::Boost;
            options.mip_bias = crate::options::MipBias::from_value("-3.00");
            options.heap_twin = true;
            options.ui_language = crate::options::UiLanguage::En;

            apply_to(&advice.picks, &mut options);

            assert_eq!(
                options.reflex,
                crate::options::ReflexMode::Off,
                "{vram} GB: Reflex should reset to Off"
            );
            assert_eq!(
                options.mip_bias,
                crate::options::MipBias::Off,
                "{vram} GB: Texture LOD Bias should reset to Off"
            );
            assert!(!options.heap_twin, "{vram} GB: Graphics heap twin should reset to Off");
            assert_eq!(
                options.ui_language,
                crate::options::UiLanguage::Auto,
                "{vram} GB: UI language should reset to Auto"
            );
        }
    }

    /// All three newer items must appear in the advice table, with NVIDIA-specific notes.
    #[test]
    fn the_advice_page_explains_the_newer_switches() {
        let nv = advise(&machine(12, "i7-13700K", 24, 32));
        for needle in ["NVIDIA Reflex", "Texture LOD Bias", "Graphics heap twin"] {
            assert!(
                nv.rows.iter().any(|r| r.item.contains(needle)),
                "Advice table is missing row for '{needle}'"
            );
        }
        assert!(
            nv.rows.iter().any(|r| r.item.contains("Reflex") && r.value.contains("available")),
            "NVIDIA cards should note that Reflex is available"
        );
    }

    #[test]
    fn eight_gigabytes_gets_series_s_and_two_times() {
        let advice = advise(&machine(8, "i5-12490F", 12, 32));
        assert_eq!(advice.tier, "8 GB tier");
        assert_eq!(advice.picks.console, Console::SeriesS);
        assert_eq!(advice.picks.framegen, FrameGen::Dlss);
        assert_eq!(advice.picks.fps_cap, FpsCap::Unlimited);
        assert_eq!(
            advice.picks.dlss_mode,
            crate::options::DlssMode::UltraPerformance,
            "8 GB cards default to Ultra Performance"
        );
        assert!(advice.rows.iter().any(|r| r.item.contains("Frame generation")));
        assert_eq!(advice.picks.texture_detail, TextureDetail::Medium);
        assert_eq!(advice.picks.sharpen, Sharpen::Soft);
        assert!(advice.picks.bvh_stub);
        assert!(advice.picks.auto_flush);
        assert!(!advice.picks.alias_targets);
    }

    /// Advice rows must cover shadow quality, ray tracing, texture detail, anti-crash flush, and experimental items.
    #[test]
    fn advice_covers_shadow_quality_and_ray_tracing() {
        for (vram, want) in [(8u32, "Low"), (12, "High"), (24, "High")] {
            let advice = advise(&machine(vram, "i7-13700KF", 16, 32));
            assert_eq!(advice.picks.shadow_quality, ShadowQuality::Auto);
            let row = advice
                .rows
                .iter()
                .find(|r| r.item == "Shadow quality")
                .unwrap_or_else(|| panic!("{vram} GB is missing Shadow quality row"));
            assert!(row.value.contains(want), "{vram} GB should be {want}: {}", row.value);
        }
        let advice = advise(&machine(24, "i9-14900K", 32, 64));
        let rt = advice
            .rows
            .iter()
            .find(|r| r.item.contains("Ray tracing"))
            .expect("missing Ray tracing row");
        assert!(rt.value.starts_with("Off"), "{}", rt.value);
        assert!(advice.rows.iter().any(|r| r.item.contains("Texture detail")));
        assert!(advice.rows.iter().any(|r| r.item.contains("Skip empty BVH builds")));
        assert!(advice.rows.iter().any(|r| r.item.contains("Long-session anti-crash flush")));
        assert!(advice.rows.iter().any(|r| r.item.contains("Transient target aliasing")));
    }

    /// AMD cards (e.g. RX 9070 XT 16 GB) automatically get AMD FSR upscaling + FSR 3 2x frame gen.
    #[test]
    fn amd_card_gets_clean_native_recommendations() {
        let amd = Machine {
            specs: Specs {
                cpu: "AMD Ryzen 7 7800X3D".to_string(),
                cpu_full: "AMD Ryzen 7 7800X3D".to_string(),
                physical_cores: 8,
                threads: 16,
                ram_gb: 32,
                screen_width: 2560,
                screen_height: 1440,
            },
            gpu: "AMD Radeon RX 9070 XT".to_string(),
            vram_gb: 16,
        };
        assert!(!amd.is_nvidia());
        let advice = advise(&amd);
        assert_eq!(advice.picks.console, Console::SeriesX);
        assert_eq!(advice.picks.resolution, Resolution::P1440);
        assert_eq!(advice.picks.upscaler, crate::options::UpscalerKind::Fsr);
        assert_eq!(advice.picks.framegen, FrameGen::Fsr3);
        assert_eq!(advice.picks.frame_generator_override, "");
        assert_eq!(advice.picks.dlss_mode, crate::options::DlssMode::Balanced);
        assert_eq!(advice.picks.texture_detail, TextureDetail::Full);
        assert!(advice.picks.bvh_stub);
        assert!(advice.picks.auto_flush);
        assert!(!advice.picks.alias_targets);
        assert!(advice.score >= 80, "7800X3D + RX 9070 XT 16GB should not score low: {}", advice.score);
    }

    /// RTX 3070 8 GB gets DLSS 2x + Ultra Performance; Intel Arc gets XeSS 2.0 + FSR 3 2x.
    #[test]
    fn rtx_30_and_intel_arc_get_tailored_upscaler_and_mvfg() {
        let rtx3070 = Machine {
            specs: Specs {
                cpu: "i5-12490F".to_string(),
                cpu_full: "Intel Core i5-12490F".to_string(),
                physical_cores: 6,
                threads: 12,
                ram_gb: 16,
                screen_width: 1920,
                screen_height: 1080,
            },
            gpu: "NVIDIA GeForce RTX 3070".to_string(),
            vram_gb: 8,
        };
        let a3070 = advise(&rtx3070);
        assert_eq!(a3070.picks.upscaler, crate::options::UpscalerKind::Dlss);
        assert_eq!(a3070.picks.frame_generator_override, "");
        assert_eq!(a3070.picks.framegen, FrameGen::Dlss);
        assert_eq!(a3070.picks.texture_detail, TextureDetail::Medium);
        assert_eq!(a3070.picks.dlss_mode, crate::options::DlssMode::UltraPerformance);

        let arc = Machine {
            specs: Specs {
                cpu: "i5-13600K".to_string(),
                cpu_full: "Intel Core i5-13600K".to_string(),
                physical_cores: 14,
                threads: 20,
                ram_gb: 32,
                screen_width: 2560,
                screen_height: 1440,
            },
            gpu: "Intel(R) Arc(TM) B580 Graphics".to_string(),
            vram_gb: 12,
        };
        let a_arc = advise(&arc);
        assert_eq!(a_arc.picks.upscaler, crate::options::UpscalerKind::Xess);
        assert_eq!(a_arc.picks.frame_generator_override, "");
        assert_eq!(a_arc.picks.framegen, FrameGen::Fsr3);
    }

    #[test]
    fn twelve_gigabytes_moves_to_series_x_and_two_times() {
        let advice = advise(&machine(12, "i7-13700KF", 24, 32));
        assert_eq!(advice.tier, "12 GB tier");
        assert_eq!(advice.picks.console, Console::SeriesX);
        // 38% of community 12 GB reports hit out-of-VRAM; stay on 2x to save optical-flow buffers.
        assert_eq!(advice.picks.framegen, FrameGen::Dlss);
        assert_eq!(advice.picks.resolution, Resolution::P1440);
        assert_eq!(advice.picks.engine_features, EngineFeatures::Auto);
    }

    /// Score equals the weakest part rather than the average, so 8 GB VRAM + 32 GB RAM does not look abundant.
    #[test]
    fn the_score_is_the_weakest_part() {
        let advice = advise(&machine(8, "i5-12490F", 12, 16));
        let weakest = advice
            .parts
            .iter()
            .map(|part| part.percent())
            .min()
            .expect("three parts");
        assert_eq!(advice.score, weakest);
        assert_eq!(advice.parts.len(), 3);
        assert!(advice.verdict.contains("Weakest link"));
    }

    /// This dev box (8 GB VRAM / 16 GB RAM / 12 threads) should not score high.
    #[test]
    fn eight_gigabytes_does_not_score_high() {
        let advice = advise(&machine(8, "i5-12490F", 12, 16));
        assert!(advice.score < 50, "score={}", advice.score);
        assert!(advice.verdict.contains("720p"), "{}", advice.verdict);
    }

    fn a_better_machine_scores_higher() {
        let weak = advise(&machine(8, "i5-12490F", 12, 16)).score;
        let strong = advise(&machine(16, "AMD Ryzen 7 9800X3D", 16, 32)).score;
        assert!(strong > weak, "{strong} should be higher than {weak}");
        assert!(strong <= 100);
    }

    #[test]
    fn a_mobile_chip_is_not_overrated() {
        let desktop = cpu_points(28, "i7-14700K");
        let laptop = cpu_points(28, "i7-14700HX");
        assert!(laptop < desktop, "Laptop HX chip should get a small deduction");
    }

    /// On Darner, `Auto` disables sampled texture residency on both 8 GB and 16 GB cards (even 3090 ran 10.7 ms slower).
    #[test]
    fn eight_gigabytes_leave_the_new_engine_features_off() {
        let advice = advise(&machine(8, "i5-12490F", 12, 32));
        assert_eq!(advice.picks.engine_features, EngineFeatures::Auto);
        assert!(!advice.picks.engine_features.for_vram(8 << 30));
        assert!(
            advice
                .rows
                .iter()
                .any(|r| r.item.contains("Sampled texture residency")),
            "Advice table should include this row"
        );
        assert_eq!(advice.picks.texture, TextureQuality::Auto);
    }

    /// On Darner, even 16 GB / 24 GB cards keep sampled texture residency off.
    #[test]
    fn sixteen_gigabytes_keep_sampled_marks_off_on_darner() {
        assert_eq!(
            advise(&machine(12, "i7-13700KF", 24, 32)).picks.engine_features,
            EngineFeatures::Auto
        );
        assert_eq!(
            advise(&machine(16, "i7-13700KF", 24, 32)).picks.engine_features,
            EngineFeatures::Auto
        );
        assert!(!EngineFeatures::Auto.for_vram(16 << 30));
        assert!(
            advise(&machine(24, "i9-14900K", 32, 64)).picks.dlss_mode == crate::options::DlssMode::Quality,
            "Only 24 GB flagship NVIDIA cards default to Quality"
        );
        assert!(
            advise(&machine(16, "i7-13700KF", 24, 32)).picks.dlss_mode == crate::options::DlssMode::Balanced,
            "16 GB NVIDIA cards default to Balanced for smoother frame rates"
        );
    }

    /// Community data matches VRAM class: 8 GB has 43 reports, 7 fps median, 34 OOM.
    #[test]
    fn the_community_row_matches_the_vram_class() {
        let eight = community_for(8).expect("8 GB");
        assert_eq!((eight.reports, eight.out_of_vram), (43, 34));
        assert!(eight.median_fps < 8.0);
        let sixteen = community_for(16).expect("16 GB");
        assert_eq!(sixteen.reports, 55);
    }

    /// Under 16 GB RAM drops the texture budget by one tier.
    #[test]
    fn little_memory_drops_the_texture_budget() {
        let low = advise(&machine(12, "i7-13700KF", 24, 8));
        let high = advise(&machine(12, "i7-13700KF", 24, 32));
        assert_ne!(low.picks.texture, high.picks.texture);
    }
}
