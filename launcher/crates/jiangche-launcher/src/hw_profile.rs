//! 全量硬件画像、基于 v10 引擎实测数据的帧率推断与按本机硬件自适应的引擎参数推荐。
//!
//! 覆盖 6 项硬件检测：
//! 1. CPU 型号
//! 2. 独立 GPU 型号
//! 3. CPU 集成显卡（核显）
//! 4. 系统内存（GB）
//! 5. CPU 物理核心数 / 逻辑线程数
//! 6. 独立 GPU 显存（GB / MB）

use crate::host::{Adapter, GpuVendor};
use crate::options::{
    Console, DlssMode, DlssPreset, FpsCap, FrameGen, Resolution, RtTlasPrune, TextureDetail,
    UpscalerKind,
};
use crate::specs::{Specs, round_gb};

/// 完整硬件检测结果（供 UI 展示、帧率推断与自适应调优共用）。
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
    /// CPU 集成显卡名称；`None` 表示无核显（如 F/KF 后缀）或主板已屏蔽。
    pub igpu_name: Option<String>,
    /// 主显示器分辨率（用于防止推荐超显示器尺寸导致引擎自动关闭 ALLOW_TEARING 锁帧）。
    pub screen_width: u32,
    pub screen_height: u32,
}

/// 基于 v10 引擎实测曲线推断的大概帧率区间（原生帧与开 2x 帧生成后的流畅帧）。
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

/// 按本机 6 项硬件自动生成的「千人千面」全套推荐设置（含 v10 底层引擎开关）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdaptiveRecommendation {
    pub console: Console,
    pub resolution: Resolution,
    pub upscaler: UpscalerKind,
    pub dlss_mode: DlssMode,
    pub dlss_preset: DlssPreset,
    pub frame_gen: FrameGen,
    pub texture_detail: TextureDetail,
    /// `true` = 启用完整光追（`rt_tier == 1`）；`false` = 路线 A 或彻底关光追。
    pub full_ray_tracing: bool,
    /// `0` = 路线A（去重度光追阴影，保反射/GI）；`1` = 完整光追；`2` = 彻底关闭全部光追（`LARP_NO_RT=1`，冲高帧）。
    pub rt_tier: u8,
    pub subrender_workers: u32,
    /// `0` = 使用游戏原生流式预算（12 GB+ 显卡）；`> 0` = 针对 6–10 GB 显卡精确限流（MB）。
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
    /// 小物体剔除阈值推荐：≤6 核 CPU 推荐 `"2"` 降低主城 DrawCall 负担，≥8 核保持默认 `""`。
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
            None => ("未检测到独立显卡".to_string(), GpuVendor::Unknown, 0, 0),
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

    /// 硬件指纹：仅绑定 CPU/核心数/GPU/显存，不绑定屏幕分辨率/DPI，
    /// 避免插拔副屏或改 Windows 缩放比例误触发硬件变更而覆盖玩家 13 项手动设置。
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

    /// 判断是否为 RTX 40/50 系（支持高效率 Transformer Preset K）。
    pub fn is_rtx_40_or_50(&self) -> bool {
        let up = self.gpu_name.to_ascii_uppercase();
        up.contains("RTX 40") || up.contains("RTX 50")
    }

    /// 粗略 GPU 算力指数（以 RTX 3070 8GB = 100 为基准，校准自 v10 + PortWatch VI 实测）。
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
        // 按显存兜底估算
        match self.gpu_vram_gb {
            16.. => 135,
            12..=15 => 112,
            10..=11 => 102,
            8..=9 => 90,
            6..=7 => 64,
            _ => 42,
        }
    }

    /// CPU 录制提交能力指数（以 i5-12490F 6C/12T = 100 为基准）。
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

    /// 推断大概帧率（严格校准自 v10 实测：3070 8GB + i5-12490F 主城 24–28、外围 32–42；4070 + 7700X 28–36）。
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

        // 转译层主城受 CPU 提交与 GPU 共同制约：综合系数偏向木桶短板。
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
            "旗舰高画质畅玩档"
        } else if self.gpu_vram_gb >= 8 && self.gpu_score() >= 95 {
            "8GB 甜点稳帧高画质档"
        } else if self.gpu_vram_gb >= 6 && self.gpu_score() >= 65 {
            "主流均衡流畅档"
        } else {
            "入门轻量兼容档"
        };

        let mut hints = Vec::new();
        if self.physical_cores <= 6 {
            hints.push(format!("CPU 为 {} 核，已自动设录制线程={} 并关音频混响减负", self.physical_cores, self.physical_cores.saturating_sub(1).max(3)));
        }
        if self.gpu_vendor == GpuVendor::Amd {
            hints.push("AMD 显卡已自动开启 Wave32 兼容模式（防驱动编译崩溃）、DRED 诊断、FSR 3.1/4 超分 + FSR 3 插帧，并屏蔽 N 卡专有参数".to_string());
        } else if self.gpu_vendor == GpuVendor::Intel {
            hints.push("Intel 显卡已自动选用内置 Intel XeSS 2.0 超分（XMX 加速）+ FSR 3 插帧，并屏蔽 N 卡专有参数".to_string());
        }
        if self.gpu_vram_gb <= 8 {
            hints.push(format!("显存 {} GB，已自动开启共享别名池（省 ~1.38 GB）、流式预算防爆与路线A（去重度光追阴影、保留室内 RTGI）", self.gpu_vram_gb));
        }
        if self.ram_gb <= 16 {
            hints.push("内存 16 GB，建议保持 16–24 GB 虚拟内存避免切场景闪退".to_string());
        }
        if hints.is_empty() {
            hints.push("CPU/显卡/显存余量充足，可直接开启 Series X 高画质 + 2x 帧生成".to_string());
        }

        FpsEstimate {
            tier_name,
            series_s_1080p_native: (ss_lo, ss_hi),
            series_s_1080p_fg2x: ((ss_lo * 19 / 10).max(ss_lo + 8), (ss_hi * 19 / 10).min(120)),
            series_x_1080p_native: (sx1080_lo, sx1080_hi),
            series_x_2k_native: (sx2k_lo, sx2k_hi),
            series_x_2k_fg2x: ((sx2k_lo * 19 / 10).max(sx2k_lo + 7), (sx2k_hi * 19 / 10).min(115)),
            bottleneck_note: hints.join("；"),
        }
    }

    /// 按本机 6 项硬件计算全套自适应优化参数（绝不「一刀切」）。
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
        // 防锁帧关键保护：推荐分辨率绝不超过主显示器原生尺寸，
        // 否则引擎 host.rs 会判定 oversized 并禁用 DXGI_PRESENT_ALLOW_TEARING，导致被锁在显示器刷新率。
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
        // ≤ 8 GB 显卡默认推荐路线A（rt_tier=0：跳过 31 个重度光追阴影，保留反射与 RTGI，室内明亮不发黑且省显存提帧）；
        // 10 GB+ 显卡默认完整光追（rt_tier=1：原版全光影）。玩家随时可在启动设置两档自由切换。
        let rt_tier: u8 = if vram <= 8 || gscore < 70 {
            0 // 路线A（去重度光追阴影 · 保留反射/RTGI，室内明亮不发黑且省显存提帧）
        } else {
            1 // 完整光追（原版光影，零阴影偏移）
        };
        let full_ray_tracing = rt_tier == 1;
        // 按逻辑线程数解锁引擎多线程录制（5 = 游戏原版未加速；6~8 = 启用引擎二进制多线程录制补丁）：
        // 6 核 12 线程 → 7，8 核 16 线程及以上 → 满血 8，老 4 核 4 线程保持 5 不抢核。
        let threads = self.logical_threads;
        let subrender_workers: u32 = match threads {
            16.. => 8,
            12..=15 => 7,
            8..=11 => 6,
            _ => 5,
        };
        // 严格守住 8 GB 显卡 ~6.97 GB DXGI 显存红线，同时比自动 2416 MB 多留 ~230 MB 地图/设置余量（不爆显存、不掉 Low 帧）
        let stream_budget_mb = match vram {
            8.. => 0,
            6..=7 => 2200,
            _ => 1900,
        };
        // 10 GB 以下（6/8 GB 显卡）默认开启共享别名池省 ~0.8–1.1 GB 显存，避免 97% 爆显存走 PCIe 换页掉帧；
        // 12 GB+ 显卡显存充裕默认关闭，彻底规避水面/边缘彩边（玩家也可在启动器手动强制关闭共享）。
        let alias_share = vram < 10;
        let dsp_reverb = cores >= 8;
        // N 卡仅开 bit0+bit1（=3），去掉 bit2（legacy_mul）避免 NaN 传播引发全屏闪烁
        // VODKA v0.7.3 中 LARP_HOST_FLOAT bit 1 即为 legacy_mul（会关闭 0*NaN=0 保护导致植被/树木/材质闪屏），
        // 统一保持默认 0，杜绝任何 NaN / 半精度材质闪烁。
        let host_float_mask = 0;
        let pipeline_wait_ms = match threads {
            16.. => 6,
            12..=15 => 8,
            _ => 10,
        };
        // 帧率上限默认不限（绝不暗中锁 60 帧）
        let fps_cap = FpsCap::Unlimited;
        let community_perf_opts = true;
        // 6 核 12 线程及以下 CPU 录制更易成为瓶颈，自动开启 Turbo 加速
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
            _ => "原生",
        };
        let budget_str = if stream_budget_mb == 0 {
            "原生不限".to_string()
        } else {
            format!("{stream_budget_mb} MB")
        };
        let summary_line = format!(
            "{} · {} · {} · {} · 录制线程 {} · 流式预算 {}",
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
