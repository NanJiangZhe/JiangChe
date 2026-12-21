//! Full hardware profiling, FPS estimation based on v10 engine measurements, and adaptive engine presets.
//!
//! Covers 6 hardware checks:
//! 1. CPU model
//! 2. Discrete GPU model
//! 3. Integrated GPU (iGPU)
//! 4. System RAM (GB)
//! 5. CPU physical cores / logical threads
//! 6. Discrete GPU VRAM (GB / MB)

use crate::host::{Adapter, GpuVendor};
use crate::options::{
    Console, DlssMode, DlssPreset, FpsCap, FrameGen, Resolution, RtTlasPrune, TextureDetail,
    UpscalerKind,
};
use crate::specs::{Specs, round_gb};

/// Full hardware detection report shared by the UI, FPS estimator, and adaptive tuning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HardwareReport {
    pub cpu_full: String,
    pub cpu_short: String,
    pub physical_cores: usize,
    pub logical_threads: usize,
    pub ram_gb: u32,
    pub gpu_name: String,
    pub gpu_vendor: GpuVendor,
    pub gpu_vram_mb: u64,
    pub gpu_vram_gb: u32,
    /// Integrated GPU name; `None` if absent (e.g. F/KF SKUs) or disabled in BIOS.
    pub igpu_name: Option<String>,
    /// Primary display resolution (prevents recommending oversized modes that disable ALLOW_TEARING).
    pub screen_width: u32,
    pub screen_height: u32,
}

/// Estimated FPS ranges based on v10 engine benchmarks (native and with 2x frame generation).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FpsEstimate {
    pub tier_name: &'static str,
    pub series_s_1080p_native: (u32, u32),
    pub series_s_1080p_fg2x: (u32, u32),
    pub series_x_1080p_native: (u32, u32),
    pub series_x_2k_native: (u32, u32),
    pub series_x_2k_fg2x: (u32, u32),
    pub bottleneck_note: String,
}

/// Adaptive preset computed from the 6 hardware attributes (including v10 engine switches).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdaptiveRecommendation {
    pub console: Console,
    pub resolution: Resolution,
    pub upscaler: UpscalerKind,
    pub dlss_mode: DlssMode,
    pub dlss_preset: DlssPreset,
    pub frame_gen: FrameGen,
    pub texture_detail: TextureDetail,
    /// `true` = full ray tracing (`rt_tier == 1`); `false` = Path A or RT disabled.
    pub full_ray_tracing: bool,
    /// `0` = Path A (skip heavy RT shadows, keep reflections/GI); `1` = full RT; `2` = all RT off (`LARP_NO_RT=1`).
    pub rt_tier: u8,
    pub subrender_workers: u32,
    /// `0` = native streaming budget (12 GB+ GPUs); `> 0` = capped budget (MB) for 6-10 GB GPUs.
    pub stream_budget_mb: u32,
    pub alias_share: bool,
    pub dsp_reverb: bool,
    pub host_float_mask: u8,
    pub pipeline_wait_ms: u32,
    pub fps_cap: FpsCap,
    pub community_perf_opts: bool,
    pub turbo_mode: bool,
    pub rt_tlas_prune: RtTlasPrune,
    pub volumetrics_half_rate: bool,
    /// Small-object cull threshold: `"2"` for <=6-core CPUs to cut draw calls; default `""` for >=8 cores.
    pub small_cull_threshold: &'static str,
    pub summary_line: String,
}

impl HardwareReport {
    pub fn build(specs: &Specs, adapters: &[Adapter]) -> Self {
        let main = crate::host::main_adapter(adapters);
        let igpu = crate::host::integrated_adapter(adapters);
        let (gpu_name, gpu_vendor, gpu_vram_mb, gpu_vram_gb) = match main {
            Some(a) => (
                a.name.clone(),
                GpuVendor::from_pci_id(a.vendor_id),
                a.dedicated_video_memory >> 20,
                round_gb(a.dedicated_video_memory),
            ),
            None => ("No discrete GPU detected".to_string(), GpuVendor::Unknown, 0, 0),
        };
        let igpu_name = igpu.map(|a| a.name.clone());
        Self {
            cpu_full: if specs.cpu_full.is_empty() {
                specs.cpu.clone()
            } else {
                specs.cpu_full.clone()
            },
            cpu_short: specs.cpu.clone(),
            physical_cores: specs.physical_cores.max(1),
            logical_threads: specs.threads.max(1),
            ram_gb: specs.ram_gb,
            gpu_name,
            gpu_vendor,
            gpu_vram_mb,
            gpu_vram_gb,
            igpu_name,
            screen_width: specs.screen_width,
            screen_height: specs.screen_height,
        }
    }

    /// Hardware fingerprint: tracks CPU/cores/GPU/VRAM only so display or DPI changes do not reset manual settings.
    pub fn fingerprint(&self) -> String {
        format!(
            "{}|{}c{}t|{}|{}gb",
            self.cpu_short,
            self.physical_cores,
            self.logical_threads,
            self.gpu_name,
            self.gpu_vram_gb,
        )
    }

    /// Whether this is an RTX 40/50 series GPU (supports efficient Transformer Preset K).
    pub fn is_rtx_40_or_50(&self) -> bool {
        let up = self.gpu_name.to_ascii_uppercase();
        up.contains("RTX 40") || up.contains("RTX 50")
    }

    /// Rough GPU compute score (RTX 3070 8GB = 100 baseline, calibrated from v10 + PortWatch VI benchmarks).
    pub fn gpu_score(&self) -> u32 {
        let up = self.gpu_name.to_ascii_uppercase();
        if up.contains("5090") { return 210; }
        if up.contains("4090") || up.contains("5080") { return 185; }
        if up.contains("4080") || up.contains("5070 TI") || up.contains("7900 XTX") || up.contains("9070 XT") { return 155; }
        if up.contains("4070 TI") || up.contains("3090") || up.contains("3080 TI") || up.contains("7900 XT") || up.contains("9070") { return 135; }
        if up.contains("4070 SUPER") || up.contains("5070") || up.contains("3080") || up.contains("7800 XT") || up.contains("6900") { return 120; }
        if up.contains("4070") || up.contains("3070 TI") || up.contains("7700 XT") || up.contains("6800") { return 110; }
        if up.contains("3070") || up.contains("4060 TI") || up.contains("5060 TI") || up.contains("6750") || up.contains("6700 XT") { return 100; }
        if up.contains("3060 TI") || up.contains("4060") || up.contains("5060") || up.contains("2080") || up.contains("7600 XT") { return 88; }
        if up.contains("3060") || up.contains("2070") || up.contains("6650") || up.contains("6600 XT") || up.contains("7600") { return 78; }
        if up.contains("2060") || up.contains("4050") || up.contains("3050") || up.contains("6600") || up.contains("B580") { return 64; }
        // Fallback estimate from VRAM size
        match self.gpu_vram_gb {
            16.. => 135,
            12..=15 => 112,
            10..=11 => 102,
            8..=9 => 90,
            6..=7 => 64,
            _ => 42,
        }
    }

    /// CPU command-recording score (i5-12490F 6C/12T = 100 baseline).
    pub fn cpu_score(&self) -> u32 {
        let up = self.cpu_full.to_ascii_uppercase();
        let x3d_bonus: u32 = if up.contains("X3D") { 18 } else { 0 };
        let gen_bonus: u32 = if up.contains("9950") || up.contains("9800") || up.contains("ULTRA 9") || up.contains("14900") {
            16
        } else if up.contains("7800") || up.contains("7700") || up.contains("13700") || up.contains("14700") || up.contains("13600") || up.contains("14600") || up.contains("ULTRA 7") {
            12
        } else if up.contains("12400") || up.contains("12490") || up.contains("12600") || up.contains("5700") || up.contains("5800") || up.contains("7600") {
            4
        } else {
            0
        };
        let core_base = match self.physical_cores {
            12.. => 116,
            8..=11 => 106,
            6..=7 => 96,
            4..=5 => 76,
            _ => 55,
        };
        (core_base + x3d_bonus + gen_bonus).min(145)
    }

    /// Estimates FPS range (calibrated from v10 runs: 3070 8GB + i5-12490F 24-28 city, 32-42 outskirts; 4070 + 7700X 28-36).
    pub fn estimate_fps(&self) -> FpsEstimate {
        let g = self.gpu_score() as f32 / 100.0;
        let c = self.cpu_score() as f32 / 100.0;
        let vram_pen: f32 = if self.gpu_vram_gb < 6 {
            0.65
        } else if self.gpu_vram_gb <= 6 {
            0.84
        } else {
            1.0
        };

        // Translation layer in cities is constrained by both CPU submission and GPU.
        let eff_s = (g.min(c * 1.08) * 0.65 + (g * c).sqrt() * 0.35) * vram_pen;
        let eff_x_1080 = (g.min(c * 1.02) * 0.72 + (g * c).sqrt() * 0.28) * vram_pen;
        let eff_x_2k = (g * 0.78 + c * 0.22) * vram_pen * if self.gpu_vram_gb <= 6 { 0.75 } else { 1.0 };

        let ss_lo = (23.0 * eff_s).round().clamp(10.0, 52.0) as u32;
        let ss_hi = (34.0 * eff_s).round().clamp((ss_lo + 4) as f32, 68.0) as u32;
        let sx1080_lo = (21.0 * eff_x_1080).round().clamp(9.0, 48.0) as u32;
        let sx1080_hi = (31.0 * eff_x_1080).round().clamp((sx1080_lo + 4) as f32, 62.0) as u32;
        let sx2k_lo = (19.0 * eff_x_2k).round().clamp(8.0, 46.0) as u32;
        let sx2k_hi = (29.0 * eff_x_2k).round().clamp((sx2k_lo + 4) as f32, 60.0) as u32;

        let tier_name = if self.gpu_vram_gb >= 12 && self.gpu_score() >= 130 && self.physical_cores >= 8 {
            "Flagship High-Quality Tier"
        } else if self.gpu_vram_gb >= 8 && self.gpu_score() >= 95 {
            "8GB Sweet-Spot Tier"
        } else if self.gpu_vram_gb >= 6 && self.gpu_score() >= 65 {
            "Mainstream Balanced Tier"
        } else {
            "Entry Lightweight Tier"
        };

        let mut hints = Vec::new();
        if self.physical_cores <= 6 {
            hints.push(format!("{} CPU cores: set recording workers={} and disabled DSP reverb", self.physical_cores, self.physical_cores.saturating_sub(1).max(3)));
        }
        if self.gpu_vendor == GpuVendor::Amd {
            hints.push("AMD GPU: enabled Wave32 compat (prevents driver compile crashes), DRED diagnostics, FSR 3.1/4 upscaling + FSR 3 FG, and masked NVIDIA-only options".to_string());
        } else if self.gpu_vendor == GpuVendor::Intel {
            hints.push("Intel GPU: selected built-in Intel XeSS 2.0 (XMX) + FSR 3 FG and masked NVIDIA-only options".to_string());
        }
        if self.gpu_vram_gb <= 8 {
            hints.push(format!("{} GB VRAM: enabled shared alias pool (~1.38 GB saved), streaming cap, and Path A (skips heavy RT shadows, keeps interior RTGI)", self.gpu_vram_gb));
        }
        if self.ram_gb <= 16 {
            hints.push("16 GB RAM: keep a 16-24 GB page file to prevent crashes during scene transitions".to_string());
        }
        if hints.is_empty() {
            hints.push("Plenty of CPU/GPU/VRAM headroom for Series X high quality + 2x frame generation".to_string());
        }

        FpsEstimate {
            tier_name,
            series_s_1080p_native: (ss_lo, ss_hi),
            series_s_1080p_fg2x: ((ss_lo * 19 / 10).max(ss_lo + 8), (ss_hi * 19 / 10).min(120)),
            series_x_1080p_native: (sx1080_lo, sx1080_hi),
            series_x_2k_native: (sx2k_lo, sx2k_hi),
            series_x_2k_fg2x: ((sx2k_lo * 19 / 10).max(sx2k_lo + 7), (sx2k_hi * 19 / 10).min(115)),
            bottleneck_note: hints.join("; "),
        }
    }

    /// Computes tailored adaptive settings for this machine's 6 hardware specs.
    pub fn recommend(&self) -> AdaptiveRecommendation {
        let vram = self.gpu_vram_gb;
        let cores = self.physical_cores;
        let gscore = self.gpu_score();

        let console = if vram >= 10 || (vram >= 8 && gscore >= 95) {
            Console::SeriesX
        } else {
            Console::SeriesS
        };
        let mut resolution = if vram >= 12 && gscore >= 150 {
            Resolution::P2160
        } else if vram >= 8 && gscore >= 98 {
            Resolution::P1440
        } else {
            Resolution::P1080
        };
        // Never recommend a resolution larger than the primary display, otherwise host.rs marks it
        // oversized and disables DXGI_PRESENT_ALLOW_TEARING (locking to refresh rate).
        if self.screen_width > 0 && self.screen_height > 0 {
            let (rw, rh) = match resolution {
                Resolution::P2160 => (3840, 2160),
                Resolution::P1440 => (2560, 1440),
                Resolution::P1080 => (1920, 1080),
                _ => (1280, 720),
            };
            if rw > self.screen_width || rh > self.screen_height {
                resolution = if self.screen_width >= 2560 && self.screen_height >= 1440 {
                    Resolution::P1440
                } else if self.screen_width >= 1920 && self.screen_height >= 1080 {
                    Resolution::P1080
                } else {
                    Resolution::P720
                };
            }
        }
        let upscaler = match self.gpu_vendor {
            GpuVendor::Nvidia => UpscalerKind::Dlss,
            GpuVendor::Amd => UpscalerKind::Fsr,
            GpuVendor::Intel => UpscalerKind::Xess,
            GpuVendor::Unknown | GpuVendor::Other(_) => UpscalerKind::Fsr,
        };
        let dlss_mode = if resolution == Resolution::P1440 && vram <= 8 {
            DlssMode::Balanced
        } else if vram <= 6 {
            DlssMode::Performance
        } else {
            DlssMode::Quality
        };
        let dlss_preset = if self.gpu_vendor == GpuVendor::Nvidia {
            if self.is_rtx_40_or_50() {
                DlssPreset::K
            } else {
                DlssPreset::E
            }
        } else {
            DlssPreset::Default
        };
        let frame_gen = if self.gpu_vendor == GpuVendor::Nvidia && self.is_rtx_40_or_50() {
            FrameGen::Dlss
        } else {
            FrameGen::Fsr3
        };
        let texture_detail = match vram {
            12.. => TextureDetail::Full,
            8..=11 => TextureDetail::High,
            _ => TextureDetail::Medium,
        };
        // <=8 GB defaults to Path A (rt_tier=0: skips 31 heavy RT shadows, keeps reflections/RTGI);
        // 10 GB+ defaults to full ray tracing (rt_tier=1). Users can toggle freely in launch settings.
        let rt_tier: u8 = if vram <= 8 || gscore < 70 {
            0 // Path A (skip heavy RT shadows, keep reflections/RTGI)
        } else {
            1 // Full ray tracing
        };
        let full_ray_tracing = rt_tier == 1;
        // Scale engine multi-threaded command recording by logical threads (5 = stock; 6-8 = patched).
        let threads = self.logical_threads;
        let subrender_workers: u32 = match threads {
            16.. => 8,
            12..=15 => 7,
            8..=11 => 6,
            _ => 5,
        };
        // Keep 8 GB GPUs below the ~6.97 GB DXGI VRAM ceiling while leaving map/settings headroom.
        let stream_budget_mb = match vram {
            8.. => 0,
            6..=7 => 2200,
            _ => 1900,
        };
        // Under 10 GB VRAM: enable shared alias pool (~0.8-1.1 GB saved) to avoid PCIe paging.
        // On 12 GB+: disable by default to avoid water/edge fringing.
        let alias_share = vram < 10;
        let dsp_reverb = cores >= 8;
        // Keep LARP_HOST_FLOAT at default 0 (bit 1 is legacy_mul in VODKA v0.7.3 and causes NaN flicker).
        let host_float_mask = 0;
        let pipeline_wait_ms = match threads {
            16.. => 6,
            12..=15 => 8,
            _ => 10,
        };
        // Leave FPS cap unlimited by default.
        let fps_cap = FpsCap::Unlimited;
        let community_perf_opts = true;
        // Enable Turbo mode to relieve CPU recording overhead on <=6C/12T and above.
        let turbo_mode = true;
        let rt_tlas_prune = if vram <= 8 || gscore < 95 {
            RtTlasPrune::Balanced
        } else {
            RtTlasPrune::Off
        };
        let volumetrics_half_rate = vram <= 8 || gscore < 85;
        let small_cull_threshold = if cores <= 6 { "2" } else { "" };

        let rt_str = crate::larp_direct::rt_tier_short_label(rt_tier);
        let up_str = match upscaler {
            UpscalerKind::Dlss => "DLSS",
            UpscalerKind::Fsr => "AMD FSR",
            UpscalerKind::Xess => "Intel XeSS",
            _ => "Native",
        };
        let budget_str = if stream_budget_mb == 0 {
            "Native".to_string()
        } else {
            format!("{stream_budget_mb} MB")
        };
        let summary_line = format!(
            "{} - {} - {} - {} - {} workers - {} budget",
            if console == Console::SeriesX { "Series X" } else { "Series S" },
            match resolution {
                Resolution::P2160 => "4K",
                Resolution::P1440 => "2K",
                _ => "1080p",
            },
            up_str,
            rt_str,
            subrender_workers,
            budget_str,
        );

        AdaptiveRecommendation {
            console,
            resolution,
            upscaler,
            dlss_mode,
            dlss_preset,
            frame_gen,
            texture_detail,
            full_ray_tracing,
            rt_tier,
            subrender_workers,
            stream_budget_mb,
            alias_share,
            dsp_reverb,
            host_float_mask,
            pipeline_wait_ms,
            fps_cap,
            community_perf_opts,
            turbo_mode,
            rt_tlas_prune,
            volumetrics_half_rate,
            small_cull_threshold,
            summary_line,
        }
    }
}
