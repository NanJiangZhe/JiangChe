//! 配置评分与画质建议：把显存、CPU、内存折算成一个分数和一套「照这个设就行」的参数。
//!
//! 为什么值得单独做一屏：这个移植的每一档参数（主机档、分辨率、DLSS、帧生成、帧率上限）
//! 都要玩家自己猜，而它们的取舍在不同显存上完全相反。表里每一行都给「为什么」和
//! 「出问题怎么调」，来源是我们在 RTX 3070 8 GB 上的实测，以及 `已知问题与代价.txt` 各条。
//!
//! 打分只用于排序「这台机器大概在哪一档」，不参与任何运行决策；真正落地的是 `Picks`。

use crate::options::{
    Console, DlssPreset, EngineFeatures, FpsCap, FrameGen, LaunchOptions, Preset, Resolution,
    ShadowQuality, Sharpen, TextureDetail, TextureQuality,
};
use crate::specs::Specs;

/// 这台机器的画像（显卡来自 DXGI，CPU 与内存来自 `specs`）。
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
            gpu: gpu.unwrap_or("未检测到显卡").to_string(),
            // 8 GiB 的卡在 DXGI 里常报 7.6 GiB，四舍五入回 8，别让人看到「7 GB」。
            vram_gb: crate::specs::round_gb(vram_bytes),
        }
    }

    /// 是否为 NVIDIA 显卡（支持 DLSS 超分）。
    pub fn is_nvidia(&self) -> bool {
        let upper = self.gpu.to_ascii_uppercase();
        ["NVIDIA", "GEFORCE", "RTX", "GTX", "QUADRO"]
            .iter()
            .any(|mark| upper.contains(mark))
    }

    /// 是否为 Intel 显卡（支持江彻独家 Intel XeSS 2.0 超分）。
    pub fn is_intel(&self) -> bool {
        let upper = self.gpu.to_ascii_uppercase();
        upper.contains("INTEL") || upper.contains("ARC")
    }

    /// 是否支持 NVIDIA 原生硬件光流 2x 帧生成（RTX 40 / 50 系）。
    pub fn supports_native_dlss_fg(&self) -> bool {
        self.is_nvidia() && crate::options::dlss_framegen_capable(&self.gpu)
    }

    /// 是否支持 NVIDIA 原生 4x 多帧生成（RTX 50 系）。
    pub fn supports_native_mfg(&self) -> bool {
        self.is_nvidia() && crate::options::native_multi_frame(&self.gpu)
    }
}

/// 一行建议：配置项 / 建议值 / 为什么、出问题怎么调。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub item: &'static str,
    pub value: String,
    pub why: &'static str,
}

/// 一键应用（及首次启动自动落地）的那一组设置。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picks {
    pub preset: Preset,
    pub resolution: Resolution,
    pub console: Console,
    pub framegen: FrameGen,
    /// 帧生成算法覆写（`""` = 自动按插帧选择；`"mvfg"` = 全卡通用运动矢量插帧）。
    pub frame_generator_override: String,
    /// 超分引擎（N 卡走 DLSS，Intel 卡走 XeSS 2.0，AMD 卡走 FSR）。
    pub upscaler: crate::options::UpscalerKind,
    /// 超分档位（DLSS / XeSS / FSR 共用）：
    /// 20 GB+ 旗舰 N 卡给 `Dlaa`（最清楚也最吃算力），16 GB 档给 `Quality`，8 GB 档给 `UltraPerformance`。
    pub dlss_mode: crate::options::DlssMode,
    pub fps_cap: FpsCap,
    pub dlss_preset: DlssPreset,
    /// 纹理预算档（`VICTORY_TEXTURE_ROOM_PERCENT`）。
    pub texture: TextureQuality,
    /// Darner 贴图分辨率挡位（`DARNER_TEXTURE_QUALITY`，零重译）。
    pub texture_detail: TextureDetail,
    /// Darner NIS 画面锐化（低内渲染分辨率补清晰度，实时生效）。
    pub sharpen: Sharpen,
    /// 新底座的采样优先驻留（Darner 实测 3090 也慢 10.7 ms/帧，全系默认关）。
    pub engine_features: EngineFeatures,
    /// 阴影质量（标题设置对象的 +0x188）。给「自动」：按显存取档。
    pub shadow_quality: ShadowQuality,
    /// 不开光追时跳过每帧 320+ 次无用 `XboxBvhBuilder` 构建（默认开启，零重译）。
    pub bvh_stub: bool,
    /// 低提交内存自动触发 F8/F7 防崩安全阀（默认开启，零重译）。
    pub auto_flush: bool,
    /// 瞬态渲染目标显存复用（`DARNER_ALIAS_TARGETS=2`）：实验性，默认关闭。
    pub alias_targets: bool,
    /// 启动游戏自动切换英文输入法（默认开启，防按 WASD 弹中文候选框）。
    pub ime_english: bool,
    /// NVIDIA Reflex 低延迟（`DARNER_REFLEX`）。**默认关**：只对 N 卡有意义，
    /// 且它是「延迟换一点点开销」的买卖，该由玩家自己决定，不该替他默认打开。
    pub reflex: crate::options::ReflexMode,
    /// 贴图锐利度（`DARNER_MIP_BIAS` 20 档）。**默认关**：交给引擎和 DLSS 自己选 mip，
    /// 手调的负偏移在低分辨率下会闪烁，正偏移会糊化远景，没有普适的好值。
    pub mip_bias: crate::options::MipBias,
    /// 锐化算法（`DARNER_SHARPENER`）。全档统一 **NIS**：边缘锐化，不吃细节噪点；
    /// CAS 在低内渲染分辨率下会把颗粒一起放大。推荐配置不该在这种「二选一且一档明显更好」的
    /// 地方留玩家上次的旧值。
    pub sharpener: crate::options::Sharpener,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Advice {
    /// 0–100，**最弱一环**的百分比，不是平均分：一台显卡很强、内存只有 8 GB 的机器
    /// 平均分很漂亮，实际会一直卡在换页上。
    pub score: u32,
    /// 三项各自的分与满分，界面上直接摊开，让玩家看到是哪一项拖后腿。
    pub parts: Vec<Part>,
    /// 小显存机器的一条额外提醒（8 GB 及以下）。
    pub caution: Option<&'static str>,
    /// 按显存分的档，界面上一眼能对上自己的卡。
    pub tier: &'static str,
    pub rows: Vec<Row>,
    pub picks: Picks,
    /// 一句话总结，压在分数下面（带瓶颈名，所以是 `String`）。
    pub verdict: String,
    /// 同档显存的社区实测（PortWatch Lab），没有这一档就是 `None`。
    pub community: Option<Community>,
}

/// 评分的一项：显卡 / CPU / 内存。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub name: &'static str,
    pub points: u32,
    pub max: u32,
}

impl Part {
    /// 这一项拿到满分的百分之多少（四舍五入）。
    pub fn percent(&self) -> u32 {
        if self.max == 0 {
            return 0;
        }
        (self.points * 100 + self.max / 2) / self.max
    }
}

/// PortWatch Lab 的公开统计（`portwatch-vi.xyz/api/lab/stats/victory-nvidia`）。
/// 测试条件是 **1440p 渲染 → 4K 输出、不开任何插帧**，所以数字比本启动器默认的
/// 720p/1080p + 插帧低，属于正常。
#[derive(Debug, Clone, PartialEq)]
pub struct Community {
    pub vram_gb: u32,
    pub reports: u32,
    pub median_fps: f32,
    /// 报告「显存不足」的份数（PortWatch 的 out 字段）。
    pub out_of_vram: u32,
    /// 本机这张卡自己的数字（名字能对上才有）。
    pub card: Option<CardRow>,
    /// 统计时间（Unix 秒）。
    pub at: u64,
    /// 这一份是本次联网拉的（否则是缓存或随包快照）。
    pub live: bool,
    /// 退回随包快照（没网 / 接口变了）。
    pub bundled: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CardRow {
    pub name: String,
    pub reports: u32,
    pub median_fps: f32,
}

/// 随包的那一份（2026-11-30 抓取：30 天、248 名测试者、254 份报告）。
/// 建议页拿不到实时数据时用它，保证永远有数可看。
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

/// 从一次实时/缓存的快照里取本机这一档，并带上同一张卡的数字。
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

/// 显卡这一档值多少分（满分 55）：先看显存，再加一点代际。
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

/// CPU 这一档值多少分（满分 30）：线程数打底，型号里的大缓存/新架构再加一点。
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
    // 笔记本的 H/HX 在轻薄机身里持续只能跑到标称的八成，扣一点，别让人误判。
    let mobile: u32 = if upper.contains('H') && !upper.contains("HEDT") {
        2
    } else {
        0
    };
    (base + bonus).saturating_sub(mobile).min(30)
}

/// 内存（满分 15）：16 GB 是这游戏的底线，32 GB 才有富余。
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
        0..=6 => "6 GB 档",
        7..=9 => "8 GB 档",
        10..=13 => "12 GB 档",
        _ => "16 GB 档",
    }
}

/// 按显存、显卡品牌/代数（RTX 50 / RTX 40 / RTX 20·30 / Intel Arc / AMD）、内存与 CPU 落地的一套默认/推荐参数。
/// 首次启动启动器（尚无 `settings.toml`）与点击「应用推荐配置」共用这一张表。
pub fn picks_for(machine: &Machine) -> Picks {
    let vram_gb = machine.vram_gb;
    let nvidia = machine.is_nvidia();
    let intel = machine.is_intel();
    let native_dlss_fg = machine.supports_native_dlss_fg();
    let native_mfg = machine.supports_native_mfg();
    // 超分引擎按品牌精准分流：N 卡 DLSS、Intel 卡独家 XeSS 2.0、AMD 卡 FSR。
    let upscaler = if nvidia {
        crate::options::UpscalerKind::Dlss
    } else if intel {
        crate::options::UpscalerKind::Xess
    } else {
        crate::options::UpscalerKind::Fsr
    };
    // RTX 40 / 50 系走直连 NGX DLSS 2x；RTX 20 / 30 走 Streamline + sm86 DLSS 2x；
    // AMD / Intel 卡走 FSR 3 2x（vodka-077 与 vodka-rdna 底座均不含旧版 mvfg）。
    let amd = !nvidia && !intel;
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
            // 这两项在三档里都不设：交给引擎默认（都关）。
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
            // 8 GB 实测：推荐均衡纹理（Medium，降 1 级），大幅减少显存高频紧缩与 0x887A0005 掉卡风险。
            texture_detail: TextureDetail::Medium,
            sharpen: Sharpen::Soft,
            engine_features: EngineFeatures::Auto,
            shadow_quality: ShadowQuality::Auto,
            bvh_stub: true,
            auto_flush: true,
            alias_targets: false,
            ime_english: true,
            // 这两项在三档里都不设：交给引擎默认（都关）。
            reflex: crate::options::ReflexMode::Off,
            mip_bias: crate::options::MipBias::Off,
            sharpener: crate::options::Sharpener::Nis,
        },
        10..=13 => Picks {
            preset: Preset::Auto,
            // 12 GB A/I 卡用 1080p 更稳；N 卡走 1440p + Performance（对齐 VODKA 0.8.1 Series X 50% 默认）。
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
            // 这两项在三档里都不设：交给引擎默认（都关）。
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
            // 20 GB+ 旗舰 N 卡给质量档；16 GB 全系走平衡档，避免相对原版 Series X 50% 默认负优化。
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
            // Darner 上游实测连 RTX 3090 24 GB 开采样优先驻留都慢 10.7 ms/帧且画质无差异，Auto 默认关。
            engine_features: EngineFeatures::Auto,
            shadow_quality: ShadowQuality::Auto,
            bvh_stub: true,
            auto_flush: true,
            alias_targets: false,
            ime_english: true,
            // 这两项在三档里都不设：交给引擎默认（都关）。
            reflex: crate::options::ReflexMode::Off,
            mip_bias: crate::options::MipBias::Off,
            sharpener: crate::options::Sharpener::Nis,
        },
    };
    // 内存不到 16 GB：纹理预算与贴图分辨率各收一档，防止提交内存顶爆。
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
    // 线程不到 8：主机档退回 S、输出最多 1080p——提交线程先顶不住，抬分辨率只会更抖。
    if machine.specs.threads > 0 && machine.specs.threads < 8 {
        picks.console = Console::SeriesS;
        picks.resolution = Resolution::P1080;
    }
    picks
}

/// 将推荐/默认配置应用到启动选项（首次启动自动建档与「画质建议 → 应用推荐配置」共用）。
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
    // 下面四项是后来补进启动器的，`apply_to` 当初没跟上：点「应用推荐配置」时它们
    // 会留着玩家上一次的值，看起来像推荐没生效。推荐就是要一个确定的起点，所以一起覆盖。
    options.reflex = picks.reflex;
    options.mip_bias = picks.mip_bias;
    options.sharpener = picks.sharpener;
    // 图形堆双胞胎：硬件能力不满足时（非 24H2 / 没开 ReBAR）一律关，
    // 否则引擎建不出副本却已经付了写缺页的开销，反而更卡。够格也不默认开——上游默认就是关。
    options.heap_twin = false;
    // 界面语言跟系统走：这是引擎的默认，也是玩家最不需要动的一项。
    options.ui_language = crate::options::UiLanguage::Auto;
    // 显存流式预算在「应用推荐配置」时归零回引擎默认自动（尤其避免 6 GB 卡误设过低触发 +0x2279daa 崩溃）。
    options.vram_budget_mb = 0;
    // 光线追踪属实验特性，推荐配置默认保持关闭（同步清理 rt_mode 与旧布尔字段）。
    options.raytracing = false;
    options.rt_mode = crate::options::RtMode::Off;
}

fn rows_for(machine: &Machine, picks: &Picks) -> Vec<Row> {
    let vram_gb = machine.vram_gb;
    let nvidia = machine.is_nvidia();
    let eight = vram_gb <= 9;
    vec![
        Row {
            item: "主机档位",
            value: picks.console.label().to_string(),
            why: if eight {
                "S 档内部只渲染 1280×720，8 GB 显存的瓶颈是显存带宽和提交量，不是分辨率。\
                 贴图糊、远景糊 → 换 X；帧数不够、CPU 满 → 留 S。"
            } else {
                "显存够就用 X 档：配合 larp 真 1080p / 1440p 渲染路径，细节更实且不再硬扛 4K。"
            },
        },
        Row {
            item: "输出分辨率",
            value: picks.resolution.label().to_string(),
            why: if eight {
                "1080p 输出。再往上抬只会让显存更紧、帧数更低；宁可 1080p 稳，也别 1440p 抖。"
            } else if !nvidia && vram_gb <= 13 {
                "A 卡 12 GB 档用 1080p（原生 1080p 输出），帧率更稳。"
            } else {
                "1440p 输出（原生 2K 输出，不再被主机默认 4K 拖垮）。显存吃紧可回退 1080p。"
            },
        },
        Row {
            item: "超分辨率引擎与档位",
            value: {
                let engine = match picks.upscaler {
                    crate::options::UpscalerKind::Dlss => "DLSS",
                    crate::options::UpscalerKind::Xess => "Intel XeSS 2.0",
                    crate::options::UpscalerKind::Fsr => "AMD FSR",
                    _ => "自动超分",
                };
                match picks.dlss_mode {
                    crate::options::DlssMode::Dlaa => format!("{engine} 原生抗锯齿（1.0）"),
                    crate::options::DlssMode::Quality => format!("{engine} 质量（内部 0.67）"),
                    crate::options::DlssMode::Balanced => format!("{engine} 平衡（内部 0.58）"),
                    crate::options::DlssMode::Performance => format!("{engine} 性能（内部 0.5）"),
                    crate::options::DlssMode::UltraPerformance => format!("{engine} 超级性能（内部 0.33）"),
                    crate::options::DlssMode::Off => "关闭（原生渲染）".to_string(),
                }
            },
            why: if machine.is_intel() {
                "Intel Arc 显卡自动启用江彻独家 Intel XeSS 2.0 硬件超分，开箱即可大幅提帧并保持清晰边缘。"
            } else if !nvidia {
                "AMD 显卡自动匹配 AMD FSR 超分链路，不再裸奔硬扛原生分辨率，帧率更顺滑。"
            } else if picks.dlss_mode == crate::options::DlssMode::Dlaa {
                "20 GB+ 旗舰显存给原生 DLAA：只做抗锯齿、边缘最干净；觉得帧数不够随时切回「质量」档。"
            } else if picks.dlss_mode == crate::options::DlssMode::UltraPerformance {
                "8 GB 显存默认推荐超级性能（0.33）：大幅降低每帧像素与显存提交压力，配合锐化兼顾清晰度与高帧率；觉得画质偏软可手动切回「性能」档。"
            } else {
                "拖影、边缘抖 → 质量档 + 模型 M/K；帧数不够 → 性能 / 超级性能档。"
            },
        },
        Row {
            item: "帧生成（插帧）",
            value: if picks.frame_generator_override == "mvfg" {
                "MVFG 通用插帧 (2x)".to_string()
            } else {
                match picks.framegen {
                    FrameGen::Dlss => "DLSS 2x".to_string(),
                    FrameGen::Dlss3x => "DLSS 3x".to_string(),
                    FrameGen::Dlss4x => "DLSS 4x".to_string(),
                    FrameGen::Fsr3 => "FSR 3 (2x)".to_string(),
                    _ => "关闭".to_string(),
                }
            },
            why: if picks.frame_generator_override == "mvfg" {
                "本机无 RTX 40/50 硬件光流（RTX 20/30 系、AMD 或 Intel 显卡），自动启用全卡通用 MVFG 2x 运动矢量插帧，开箱直接翻倍帧率；也可在设置页随时切回关闭或 FSR 3。"
            } else if eight {
                "8 GB 卡只推荐 2x：3x/4x 要额外的光流缓冲，会和纹理预算抢同一块显存，实测进关卡后画面易大面积空白。"
            } else if vram_gb <= 13 {
                "12 GB 卡先给 2x 最稳妥（社区报告 12 GB 有 38% 显存告警）；显存余量足再手动升 4x。"
            } else {
                "RTX 50 系 16 GB+ 原生支持 4x 多帧生成；对操作延迟敏感可随时降回 2x。"
            },
        },
        Row {
            item: "贴图分辨率（零重译）",
            value: picks.texture_detail.label().to_string(),
            why: "larp 原生贴图分级，切换不重译着色器：≤6 GB 用「低」，8 GB 用「高/中」防爆显存，12 GB+ 用「原尺寸」。",
        },
        Row {
            item: "画面锐化（NIS）",
            value: picks.sharpen.label().to_string(),
            why: "低内部分辨率（720p / Series S）开轻/清晰档可把边缘拉实，几乎零开销；1440p 原生/高质量保持关闭即可。游戏内 F1 可实时调。",
        },
        Row {
            item: "帧率上限",
            value: picks.fps_cap.label().to_string(),
            why: if picks.fps_cap == FpsCap::Unlimited {
                "不限。无论是否开插帧都会生效（v2.0.0 起 run 与 play 路径均已接通）。"
            } else {
                "锁 60：帧时波动大时锁 60 更跟手；延迟敏感可改回不限。"
            },
        },
        Row {
            item: "DLSS 模型",
            value: if nvidia { picks.dlss_preset.label().to_string() } else { "不适用（非 N 卡）".to_string() },
            why: "默认模型 M（Transformer 4.5）画质最新最稳，模型 K 为旧版 Transformer；换模型只影响画质、不影响帧数，也可在 F1 面板切换。",
        },
        Row {
            item: "帧生成后端",
            value: if nvidia { "自动 (NVIDIA Streamline)".to_string() } else { "FSR 帧生成".to_string() },
            why: if nvidia {
                "开启 DLSS 帧生成时自动选用 NVIDIA 官方 Streamline（sl.dlss_g + sl.reflex），也可在游戏内 F1 → 帧生成页随时切回 NGX 原生后端。"
            } else {
                "非 N 卡自动走 AMD FSR 帧生成，不接管 Streamline SwapChain。"
            },
        },
        Row {
            item: "显存流式预算（stream_budget）",
            value: if vram_gb <= 6 {
                "默认（切勿手动压低）".to_string()
            } else if eight {
                "3600 MB（8 GB 卡甜点）".to_string()
            } else {
                "默认（或 4500–5000 MB）".to_string()
            },
            why: if vram_gb <= 6 {
                "6 GB 显存卡必须保持「默认/自动」交由引擎动态分配：把 stream_budget 手动压得过低会在剧情预流式阶段触发 +0x2279daa 崩溃；显存紧请优先降贴图档位并开 Series S。"
            } else if eight {
                "8 GB 显存卡实测 3600 MB 最稳（防换页爆显存掉帧）；可在启动设置进阶页或 F1 → 内存页自由调整，未锁死。"
            } else {
                "12 GB+ 显存卡可保持「默认」或调至 4500–5000 MB，让更多贴图常驻显存。"
            },
        },
        Row {
            item: "NVIDIA 着色器堆（0x001ABC0F）",
            value: if !nvidia {
                "不适用（非 N 卡）".to_string()
            } else if vram_gb >= 22 {
                "4096 MiB（24 GB+ 自动）".to_string()
            } else if vram_gb >= 11 {
                "2048 MiB（12–16 GB 自动）".to_string()
            } else {
                "1024 MiB（8–10 GB 自动）".to_string()
            },
            why: "N 卡驱动默认着色器堆仅 512 MiB，游玩几分钟易触发 0x887A0005 设备丢失；启动器已按显存自动设置对应档位，亦可在工具箱或 F1 → 内存页手动调整。",
        },
        Row {
            item: "跳过人脸与热浪异常后处理",
            value: "开启（LARP_LEAVE_OUT）".to_string(),
            why: "跳过已知会导致人脸拖影和热浪花屏的两个主机后处理 pass，零副作用并略微提帧。",
        },
        Row {
            item: "NVIDIA Reflex 低延迟",
            value: if nvidia { "关闭（想降输入延迟可开）" } else { "不适用（仅 N 卡）" }.to_string(),
            why: if nvidia {
                "降低鼠标/手柄到画面的延迟，不影响帧数；「Boost」会额外占点 GPU 提频、帧数可能略升但也有轻微波动。\
                 默认关：这不是画质项，也不是提帧项，该由你按手感决定。"
            } else {
                "Reflex 是 NVIDIA 的技术，A 卡 / Intel 卡上没有它，开了也不生效。"
            },
        },
        Row {
            item: "贴图锐利度（LOD Bias）",
            value: "关闭（由引擎与 DLSS 自动选）".to_string(),
            why: "20 档手动偏移：负值更锐但低分辨率下会闪烁，正值更柔但远景会糊。没有普适的好值，\
                  默认交给引擎按内渲染比例自己挑。",
        },
        Row {
            item: "图形堆双胞胎（实验性）",
            value: if !nvidia { "不适用" } else { "关闭（硬件够格再考虑）" }.to_string(),
            why: "需要 Windows 11 24H2（build 26100 以上）+ BIOS 里 Resizable BAR 开启 + 驱动 621.14 以上，\
                  三者齐全时每帧能省十几毫秒。缺一条就是「副本建不出来、开销全留下」，反而更卡——\
                  所以启动器会真的去问显卡，够格才让你打开。",
        },        Row {
            item: "阴影质量",
            value: match picks.shadow_quality { ShadowQuality::Auto => if machine.vram_gb >= 12 { ShadowQuality::High } else { ShadowQuality::Low }, quality => quality }.label().to_string(),
            why: "按显存自动选择阴影档位，8 GB 使用低档，12 GB 及以上使用高档。",
        },
        Row {
            item: "光线追踪",
            value: "关闭".to_string(),
            why: "推荐配置默认关闭，避免实验性光追路径影响稳定性。",
        },
        Row {
            item: "采样优先驻留",
            value: picks.engine_features.label().to_string(),
            why: picks.engine_features.description(),
        },
        Row {
            item: "跳过空光追构建",
            value: if picks.bvh_stub { "开启" } else { "关闭" }.to_string(),
            why: "关闭光追时跳过无效 BVH 构建，减少每帧无用工作。",
        },
        Row {
            item: "玩久防崩安全阀",
            value: if picks.auto_flush { "开启" } else { "关闭" }.to_string(),
            why: "低提交内存压力时自动刷新，降低长时间运行崩溃概率。",
        },
        Row {
            item: "瞬态目标复用",
            value: if picks.alias_targets { "开启" } else { "关闭" }.to_string(),
            why: "默认关闭，避免额外别名复用带来的同步风险。",
        },
    ]
}

/// 算分、定档、出表（用随包的社区快照）。
pub fn advise(machine: &Machine) -> Advice {
    advise_with(machine, None)
}

/// [`advise`]，社区数据优先用实时快照（`portwatch::load`），拿不到再退回随包的那份。
/// 8 GB 及以下的卡：显存和内存两头都紧，单独给一句，别让人以为是随机崩溃。
fn vram_caution(vram_gb: u32) -> Option<&'static str> {
    (vram_gb > 0 && vram_gb <= 8).then_some(
        "8 GB 显存是这条移植的临界线：3060 Ti / 5060 / 4060 的日志里，纹理都会涨到 7.0–7.2 GB、\
         溢出 3.9–6.6 GB 到共享内存，之后 0x887A0005（设备移除）或 0x8007000E（内存不足）。\
         纹理用「自动」，进世界后背景发白/环境不显示/闪退就降「省显存」（70%），并关掉浏览器、\
         壁纸引擎这类占共享显存的后台；8 GB 卡别开 3x/4x 插帧。",
    )
}

pub fn advise_with(machine: &Machine, snapshot: Option<&crate::portwatch::Snapshot>) -> Advice {
    let gpu = gpu_points(machine.vram_gb, &machine.gpu);
    let cpu = cpu_points(machine.specs.threads, &machine.specs.cpu);
    let ram = ram_points(machine.specs.ram_gb);
    let parts = vec![
        Part { name: "显卡", points: gpu, max: 55 },
        Part { name: "CPU", points: cpu, max: 30 },
        Part { name: "内存", points: ram, max: 15 },
    ];
    // 总分取**最弱一项**的百分比：这个移植会因为任意一项短板整体降档，
    // 平均分只会把短板藏起来（8 GB 显存 + 32 GB 内存也能算出「富余」）。
    let weakest = parts
        .iter()
        .min_by_key(|part| part.percent())
        .cloned()
        .unwrap_or(Part { name: "显卡", points: 0, max: 55 });
    let score = weakest.percent();
    let tier = tier_of(machine.vram_gb);
    let picks = picks_for(machine);
    let rows = rows_for(machine, &picks);
    let summary = match score {
        0..=24 => "只能 720p + 插帧先跑起来，别指望高帧。",
        25..=44 => "720p / 1080p 能玩；高分辨率会掉到个位数。",
        45..=64 => "1080p 这一档稳得住，往上要靠 DLSS/FSR。",
        65..=84 => "可以抬到 1440p；4K 仍要上采样。",
        _ => "4K 也撑得住，瓶颈多半变成 CPU 单核。",
    };
    let verdict = format!(
        "最弱一环是{}（{}/{}，{}%）：{summary}",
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

    /// 「应用推荐配置」必须把**后来新增**的那几项也一起落回去，否则玩家点完还留着旧值，
    /// 看起来像推荐没生效。`apply_to` 当初就漏过 Reflex / LOD / 图形堆双胞胎 / 界面语言。
    #[test]
    fn applying_the_advice_resets_the_newer_settings_too() {
        for vram in [6u32, 8, 12, 24] {
            let advice = advise(&machine(vram, "i7-13700K", 24, 32));
            // 先弄脏：全是「非默认」的值。
            let mut options = crate::options::LaunchOptions::default();
            options.reflex = crate::options::ReflexMode::Boost;
            options.mip_bias = crate::options::MipBias::from_value("-3.00");
            options.heap_twin = true;
            options.ui_language = crate::options::UiLanguage::En;

            apply_to(&advice.picks, &mut options);

            assert_eq!(
                options.reflex,
                crate::options::ReflexMode::Off,
                "{vram} GB：Reflex 应回默认关"
            );
            assert_eq!(
                options.mip_bias,
                crate::options::MipBias::Off,
                "{vram} GB：贴图锐利度应回默认关"
            );
            assert!(!options.heap_twin, "{vram} GB：图形堆双胞胎应回默认关");
            assert_eq!(
                options.ui_language,
                crate::options::UiLanguage::Auto,
                "{vram} GB：界面语言应回跟随系统"
            );
        }
    }

    /// 新增的三项都要出现在建议表里，且 N 卡 / A 卡给的说明不同。
    #[test]
    fn the_advice_page_explains_the_newer_switches() {
        let nv = advise(&machine(12, "i7-13700K", 24, 32));
        for needle in ["NVIDIA Reflex", "贴图锐利度", "图形堆双胞胎"] {
            assert!(
                nv.rows.iter().any(|r| r.item.contains(needle)),
                "建议表缺「{needle}」这一行"
            );
        }
        assert!(
            nv.rows.iter().any(|r| r.item.contains("Reflex") && r.value.contains("可开")),
            "N 卡应说明 Reflex 能开"
        );
    }

    #[test]
    fn eight_gigabytes_gets_series_s_and_two_times() {        let advice = advise(&machine(8, "i5-12490F", 12, 32));
        assert_eq!(advice.tier, "8 GB 档");
        assert_eq!(advice.picks.console, Console::SeriesS);
        assert_eq!(advice.picks.framegen, FrameGen::Dlss);
        assert_eq!(advice.picks.fps_cap, FpsCap::Unlimited);
        assert_eq!(
            advice.picks.dlss_mode,
            crate::options::DlssMode::UltraPerformance,
            "8 GB 卡默认推荐超级性能档"
        );
        assert!(advice.rows.iter().any(|r| r.item.contains("帧生成")));
        assert_eq!(advice.picks.texture_detail, TextureDetail::Medium);
        assert_eq!(advice.picks.sharpen, Sharpen::Soft);
        assert!(advice.picks.bvh_stub);
        assert!(advice.picks.auto_flush);
        assert!(!advice.picks.alias_targets);
    }

    /// 建议表要覆盖新加的各项：阴影质量、光线追踪、贴图分辨率、防崩安全阀与实验项说明。
    #[test]
    fn advice_covers_shadow_quality_and_ray_tracing() {
        for (vram, want) in [(8u32, "低"), (12, "高"), (24, "高")] {
            let advice = advise(&machine(vram, "i7-13700KF", 16, 32));
            assert_eq!(advice.picks.shadow_quality, ShadowQuality::Auto);
            let row = advice
                .rows
                .iter()
                .find(|r| r.item == "阴影质量")
                .unwrap_or_else(|| panic!("{vram} GB 没有阴影质量那一行"));
            assert!(row.value.contains(want), "{vram} GB 应为{want}：{}", row.value);
        }
        let advice = advise(&machine(24, "i9-14900K", 32, 64));
        let rt = advice
            .rows
            .iter()
            .find(|r| r.item.contains("光线追踪"))
            .expect("没有光线追踪那一行");
        assert!(rt.value.starts_with("关闭"), "{}", rt.value);
        assert!(advice.rows.iter().any(|r| r.item.contains("贴图分辨率")));
        assert!(advice.rows.iter().any(|r| r.item.contains("跳过空光追构建")));
        assert!(advice.rows.iter().any(|r| r.item.contains("玩久防崩安全阀")));
        assert!(advice.rows.iter().any(|r| r.item.contains("瞬态目标复用")));
    }

    /// A 卡（例如 RX 9070 XT 16 GB）自动匹配 AMD FSR 超分 + MVFG 通用 2x 插帧，不再开箱裸奔。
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
        assert!(advice.score >= 80, "7800X3D + RX 9070 XT 16GB 不应低分: {}", advice.score);
    }

    /// RTX 3070 8 GB 自动走 MVFG 2x + DLSS 超级性能；Intel Arc 自动走 XeSS 2.0 + MVFG 2x。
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
        assert_eq!(advice.tier, "12 GB 档");
        assert_eq!(advice.picks.console, Console::SeriesX);
        // 社区数据里 12 GB 有 38% 显存不足，4x 的光流缓冲再吃一块，这一档给 2x。
        assert_eq!(advice.picks.framegen, FrameGen::Dlss);
        assert_eq!(advice.picks.resolution, Resolution::P1440);
        assert_eq!(advice.picks.engine_features, EngineFeatures::Auto);
    }

    /// 总分就是最弱一项，不是三项平均：平均分会让「8 GB 显存 + 32 GB 内存」看着很富余。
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
        assert!(advice.verdict.contains("最弱一环"));
    }

    /// 这台开发机（8 GB / 16 GB / 12 线程）不该拿到「中等偏上」：实测 720p + 2x 只有 12 帧上下。
    #[test]
    fn eight_gigabytes_does_not_score_high() {
        let advice = advise(&machine(8, "i5-12490F", 12, 16));
        assert!(advice.score < 50, "score={}", advice.score);
        assert!(advice.verdict.contains("720p"), "{}", advice.verdict);
    }

    fn a_better_machine_scores_higher() {
        let weak = advise(&machine(8, "i5-12490F", 12, 16)).score;
        let strong = advise(&machine(16, "AMD Ryzen 7 9800X3D", 16, 32)).score;
        assert!(strong > weak, "{strong} 应当高于 {weak}");
        assert!(strong <= 100);
    }

    #[test]
    fn a_mobile_chip_is_not_overrated() {
        let desktop = cpu_points(28, "i7-14700K");
        let laptop = cpu_points(28, "i7-14700HX");
        assert!(laptop < desktop, "笔记本 HX 要扣分");
    }

    /// 8 GB 卡与 16 GB 卡在 Darner 底座下 `Auto` 全部关闭采样优先驻留（上游 3090 实测每帧仍慢 10.7 ms）。
    #[test]
    fn eight_gigabytes_leave_the_new_engine_features_off() {
        let advice = advise(&machine(8, "i5-12490F", 12, 32));
        assert_eq!(advice.picks.engine_features, EngineFeatures::Auto);
        assert!(!advice.picks.engine_features.for_vram(8 << 30));
        assert!(
            advice
                .rows
                .iter()
                .any(|r| r.item.contains("采样优先驻留")),
            "建议表里要有这一行"
        );
        assert_eq!(advice.picks.texture, TextureQuality::Auto);
    }

    /// Darner 底座下连 16 GB / 24 GB 卡也关闭采样优先驻留（实测负优化且触发着色器重译）。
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
            "24 GB 旗舰 N 卡才默认推质量档"
        );
        assert!(
            advise(&machine(16, "i7-13700KF", 24, 32)).picks.dlss_mode == crate::options::DlssMode::Balanced,
            "16 GB N 卡默认走平衡档更顺滑"
        );
    }

    /// 社区数据按显存档取：8 GB 43 份、中位 7 fps、34 份显存不足。
    #[test]
    fn the_community_row_matches_the_vram_class() {
        let eight = community_for(8).expect("8 GB");
        assert_eq!((eight.reports, eight.out_of_vram), (43, 34));
        assert!(eight.median_fps < 8.0);
        let sixteen = community_for(16).expect("16 GB");
        assert_eq!(sixteen.reports, 55);
    }

    /// 内存不到 16 GB：纹理降一档，别让远景先被拒。
    #[test]
    fn little_memory_drops_the_texture_budget() {
        let low = advise(&machine(12, "i7-13700KF", 24, 8));
        let high = advise(&machine(12, "i7-13700KF", 24, 32));
        assert_ne!(low.picks.texture, high.picks.texture);
    }
}
