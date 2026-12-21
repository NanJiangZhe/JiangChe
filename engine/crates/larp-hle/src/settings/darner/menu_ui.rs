//! Full-screen frosted-glass 8-tab F1 Settings & Controls Menu renderer
//! (JiangChe × Liquid-Glass aesthetic, synced to Light/Dark theme).

use std::sync::Arc;

use larp_gpu::overlay::Painter;

use super::font::{Canvas, Face, Rgb, shadow, ui_scale};

#[derive(Clone)]
pub(crate) struct MenuRow {
    pub section: Option<String>,
    pub label: String,
    pub value: String,
    /// `Some(true)` = ON pill toggle, `Some(false)` = OFF pill toggle, `None` = multi-choice `< >`.
    pub toggle: Option<bool>,
    /// `Some((current_1based, total))` for multi-choice rows (e.g. `4 / 7`).
    pub counter: Option<(usize, usize)>,
    pub selected: bool,
    pub editing: bool,
    pub fixed: bool,
    pub changed: bool,
}

#[derive(Clone)]
pub(crate) struct MenuView {
    pub tab_index: usize,
    pub tabs: Vec<String>,
    pub rows: Vec<MenuRow>,
    pub detail_title: String,
    pub detail_desc: String,
    pub detail_choices: Vec<(String, bool)>,
    pub detail_timing: String,
    pub detail_status: String,
    pub detail_footer: String,
    pub status_is_now: bool,
    pub counter_text: String,
    pub rebind_mode: bool,
}

/// Projection of the stock settings view for the optional Darner renderer.
pub(crate) fn from_settings(view: &larp_overlay::SettingsView) -> MenuView {
    use larp_overlay::settings::{Control, Row};
    let mut rebind_mode = false;
    let rows = view
        .rows
        .iter()
        .enumerate()
        .map(|(i, row)| match row {
            Row::Heading { title, .. } => MenuRow {
                section: Some(title.clone()),
                label: String::new(),
                value: String::new(),
                toggle: None,
                counter: None,
                selected: false,
                editing: false,
                fixed: true,
                changed: false,
            },
            Row::Setting(setting) => {
                if matches!(&setting.control, Control::Key { listening: true, .. }) {
                    rebind_mode = true;
                }
                let (value, toggle, counter, editing, fixed) = match &setting.control {
                    Control::Stepper {
                        value,
                        index,
                        count,
                    } => (
                        value.clone(),
                        None,
                        Some((index.saturating_add(1), *count)),
                        false,
                        false,
                    ),
                    Control::Switch(v) => (
                        if *v { "On" } else { "Off" }.into(),
                        Some(*v),
                        None,
                        false,
                        false,
                    ),
                    Control::Slider { value, .. } => (value.clone(), None, None, false, false),
                    Control::Key { text, listening } => {
                        (text.clone(), None, None, *listening, false)
                    }
                    Control::Button(value) => (value.clone(), None, None, false, false),
                    Control::Fixed(value) => (value.clone(), None, None, false, true),
                };
                MenuRow {
                    section: None,
                    label: setting.label.clone(),
                    value,
                    toggle,
                    counter,
                    selected: i == view.selected,
                    editing,
                    fixed,
                    changed: setting.changed,
                }
            }
        })
        .collect();
    MenuView {
        tab_index: view.tab,
        tabs: view.tabs.clone(),
        rows,
        detail_title: view.info.title.clone(),
        detail_desc: view.info.about.clone(),
        detail_choices: view.info.facts.iter().enumerate().map(|(i, (label, value))| {
            (format!("{label}: {value}"), i == 0)
        }).collect(),
        detail_timing: String::new(),
        detail_status: view
            .status
            .as_ref()
            .map_or_else(String::new, |s| s.text.clone()),
        detail_footer: view.version.clone(),
        status_is_now: view.status.as_ref().is_some_and(|s| !s.problem),
        counter_text: format!(
            "{}/{}",
            view.selected.saturating_add(1),
            view.rows.len().max(1)
        ),
        rebind_mode,
    }
}

/// Chinese display label & concise description for VODKA v0.8.1 `settings.ini` keys.
pub(crate) fn zh_setting(key: &str, fallback_label: &str) -> (String, &'static str) {
    let (zh, desc) = match key {
        "resolution" => (
            "输出分辨率",
            "游戏窗口与画面输出分辨率，修改后下次启动生效。",
        ),
        "display_mode" => (
            "显示模式",
            "切换真无边框全屏或窗口模式（也可按 Alt+Enter 切换）。",
        ),
        "hdr" => (
            "HDR 高动态范围",
            "开启 HDR10 宽色域输出（需 Windows 显示设置已开启 HDR）。",
        ),
        "hdr_peak_brightness" => (
            "HDR 峰值亮度",
            "校准 HDR 显示器的最高亮度上限（400–4000 尼特）。",
        ),
        "hdr_black_level" => (
            "HDR 黑位校准",
            "调节 HDR 暗部黑位深度，改善暗景发灰或死黑。",
        ),
        "hdr_brightness" => ("HDR 画面亮度", "调节 HDR 整体中间调画面亮度。"),
        "hdr_paper_white" => (
            "HDR 界面亮度 (HUD)",
            "调节 HDR 模式下字幕与 UI 界面的纸白亮度（80–500 尼特）。",
        ),
        "frame_rate" => ("帧率上限", "设为 1000 或不限可解除 Xbox 原版 30 帧锁帧。"),
        "desired_fps" => ("目标帧率参考", "引擎内部参考的目标帧率档位。"),
        "upscaler" => (
            "超分辨率引擎",
            "选择 NVIDIA DLSS、AMD FSR、Intel XeSS 或游戏原生 TAAU。",
        ),
        "upscaler_mode" => (
            "超分画质档位",
            "在画质与帧率间平衡（原生 / 质量 / 均衡 / 性能 / 超级性能）。",
        ),
        "upscaler_sharpening" => (
            "超分锐化强度",
            "调节超分辨率输出后的画面锐化力度（0 为关闭）。",
        ),
        "upscaler_sharpener" => ("锐化算法", "选择超分后使用的锐化器（RCAS 或 CAS）。"),
        "ray_reconstruction" => (
            "DLSS 光线重建 (RR)",
            "使用 AI 降噪替代传统光追降噪，提升反射与阴影清晰度。",
        ),
        "neural_rendering" => (
            "DLSS 5 神经渲染",
            "VODKA v0.8.1 引擎原生神经渲染（仅 RTX，需先在启动器系统页安装运行库）。",
        ),
        "neural_rendering_scale" => (
            "神经渲染比例",
            "100% 原生画质 / 75% 均衡 / 50% 省显存提帧。",
        ),
        "frame_generation" => (
            "帧生成倍率 (插帧)",
            "在游戏帧之间生成 1 到 3 帧（2x 到 4x，FSR 固定 2x）。需开启超分。",
        ),
        "frame_generator" => (
            "帧生成后端",
            "自动选择或手动指定 DLSS / FSR / XeSS 帧生成实现。",
        ),
        "reflex" => (
            "NVIDIA Reflex 低延迟",
            "降低渲染队列延迟，开启帧生成时建议设为 On 或 Boost。",
        ),
        "frame_warp" => (
            "Reflex 2 帧扭曲",
            "实验性低延迟视角重投影，减少快速转身输入延迟。",
        ),
        "frame_warp_reach" => (
            "帧扭曲最大幅度",
            "限制 Reflex 2 视角重投影的最大旋转角度（1.0°–4.0°）。",
        ),
        "texture_detail" => (
            "贴图分辨率档位",
            "6–8 GB 显存建议降 1–2 档，显著消除飙车爆显存与贴图延迟。",
        ),
        "texture_quality" => ("贴图基础质量", "控制引擎基础贴图池的质量等级。"),
        "manual_mip_bias" => (
            "贴图清晰度偏移 (Mip Bias)",
            "负值更锐利，正值更柔和并减少远景闪烁。",
        ),
        "ped_max_texture_quality" => ("行人贴图上限", "限制 NPC 角色贴图最高等级以节省显存。"),
        "vehicle_max_texture_quality" => ("载具贴图上限", "限制车辆外观与内饰贴图最高等级。"),
        "weapon_max_texture_quality" => ("武器贴图上限", "限制武器模型贴图最高等级。"),
        "decoration_resolution_shift" => (
            "装饰贴图降级",
            "按 2 的幂次降低小型装饰贴图分辨率以省显存。",
        ),
        "hair_gpu_memory_budget" => ("毛发显存预算", "限制角色毛发渲染在显存中的预算占用。"),
        "max_tex_upgrades_per_frame" => (
            "每帧贴图升级上限",
            "限制单帧流式加载高清贴图的数量，降低飙车掉帧毛刺。",
        ),
        "async_compute_enabled" => (
            "异步计算队列",
            "允许引擎并行调度异步计算任务以提升显卡利用率。",
        ),
        "transfer_queues_enabled" => ("传输队列", "启用独立 DMA 传输队列搬运贴图与几何数据。"),
        "depth_of_field" => ("景深效果", "控制过场与瞄准时的背景虚化效果。"),
        "first_person" => ("第一人称视角 (F7)", "开启或关闭第一人称视角模式。"),
        "first_person_fov" => ("第一人称视野 (FOV)", "调节第一人称下的水平可视角度。"),
        "vignette" => ("画面暗角", "控制屏幕边缘压暗的电影感暗角。"),
        "aim_vignette" => ("瞄准暗角", "控制举枪瞄准时的边缘暗角效果。"),
        "dark_edges" => ("边缘压暗", "控制场景四周的额外暗边后处理。"),
        "heat_haze" => ("热浪扭曲", "控制炎热路面与尾气的空气热浪折射。"),
        "draw_scale" => ("内部渲染比例", "直接缩放 3D 场景内部渲染分辨率。"),
        "crowd_density" => (
            "行人密度",
            "降低行人密度可明显减轻 CPU 压力并提升市区帧率。",
        ),
        "traffic_density" => ("车流密度", "降低车流密度可减少市区绘制调用与卡顿。"),
        "scaling_mode" => ("原生缩放模式", "未开启外部超分时控制游戏内置动态分辨率。"),
        "taa" => ("内置 TAA 抗锯齿", "开启外部超分时通常由超分接管抗锯齿。"),
        "sharpen_intensity" => ("进阶锐化强度", "引擎内置高级锐化滤波强度。"),
        "motion_blur" => ("动态模糊", "开关高速移动与转身时的动态模糊。"),
        "motion_blur_limit" => ("动态模糊上限", "限制单帧最大模糊半径。"),
        "motion_blur_scale" => ("动态模糊强度", "调节动态模糊的强弱比例。"),
        "gamma" => ("伽马亮度", "调节画面整体明暗与暗部细节。"),
        "sync_interval" => (
            "垂直同步间隔",
            "0 = 关闭垂直同步（最低延迟），1 = 锁显示器刷新率。",
        ),
        "panel_scale" => (
            "性能面板缩放",
            "调节 F9 性能面板的显示比例（尺寸过大时会自动缩放到适配屏幕）。",
        ),
        "panel_position" => (
            "性能面板位置",
            "选择 F9 性能监控面板显示在屏幕哪个角落。",
        ),
        "menu_scale" => (
            "设置菜单缩放",
            "调整 F1 设置菜单与文字整体大小（菜单始终居中）。",
        ),
        "overlay_opacity" => (
            "叠加层透明度",
            "调低可透出更多 F9 / F1 / 提示背后的游戏画面，文字保持清晰不透明。",
        ),
        "perf_alerts" => (
            "性能瓶颈提醒 (F11)",
            "自动检测显存/帧率瓶颈并在顶部提示（默认关闭，免打扰）。",
        ),
        "rain_fix" => (
            "雨滴粒子修复",
            "在非剧情雨天增强空中雨丝可见度（默认按原版，可按需开启）。",
        ),
        "left_stick_sensitivity" => (
            "左摇杆灵敏度",
            "调节手柄左摇杆（移动/转向）的整体灵敏度倍率。",
        ),
        "left_stick_curve" => (
            "左摇杆响应曲线",
            "调节手柄左摇杆从中心到边缘的非线性响应曲线。",
        ),
        "right_stick_sensitivity" => (
            "右摇杆灵敏度",
            "调节手柄右摇杆（视角/瞄准）的整体灵敏度倍率。",
        ),
        "right_stick_curve" => (
            "右摇杆响应曲线",
            "调节手柄右摇杆从中心到边缘的非线性响应曲线。",
        ),
        "map_msaa" => ("地图抗锯齿", "开启暂停地图的边缘多重采样抗锯齿。"),
        "timecycle_quality" => ("天时与大气氛围", "控制昼夜循环、天空色温与雾效氛围精度。"),
        "graphics_quality_preset" => ("综合画质预设", "引擎内部画质预设编号。"),
        "directional_shadow_quality" => ("太阳光阴影质量", "降低可显著减轻 GPU 阴影渲染负担。"),
        "local_shadow_quality" => ("局部光源阴影", "降低路灯与室内灯阴影渲染开销。"),
        "directional_screen_space_shadow_quality" => {
            ("太阳屏幕空间阴影", "调节远处细小接触阴影的屏幕空间精度。")
        }
        "global_illumination_quality" => ("全局光照 (GI) 质量", "控制光线反弹与环境照明精度。"),
        "lighting_quality" => ("光照综合质量", "控制场景主光源与混合照明质量。"),
        "reflection_quality" => ("反射质量", "控制水面与车身反射分辨率（需重启生效）。"),
        "mirror_quality" => ("镜面反射质量", "控制车镜与室内镜面反射精度。"),
        "volumetrics_quality" => ("体积云与体积雾", "降低体积光与云雾采样可显著提升帧率。"),
        "volumetrics_lighting_quality" => ("体积光照质量", "控制穿过云雾的体积光束采样精度。"),
        "volumetrics_raymarch_resolution_unclamped" => {
            ("体积云全分辨率步进", "关闭可大幅减少体积云 GPU 耗时。")
        }
        "water_quality" => ("水面综合质量", "控制海面与水体折射及波浪细节。"),
        "water_lighting_quality" => ("水面光照质量", "控制水体折射与高光照明精度。"),
        "water_reflection_res_x" => ("水面反射宽度", "水面平面反射纹理的水平分辨率。"),
        "water_reflection_res_y" => ("水面反射高度", "水面平面反射纹理的垂直分辨率。"),
        "water_reflection_ssr" => ("水面屏幕空间反射", "开关水面的屏幕空间实时倒影。"),
        "water_simulation_quality" => ("水体物理模拟", "控制水波交互与流体模拟精度。"),
        "water_surface_wave_sim_quality" => ("海浪模拟质量", "控制大面积水面波浪起伏细节。"),
        "water_tessellation_quality" => ("水面曲面细分", "控制水体网格细分密度。"),
        "particle_quality" => ("粒子特效质量", "控制烟雾、爆炸与火花粒子密度。"),
        "subsurface_scatter_quality" => {
            ("次表面散射 (皮肤)", "控制人物皮肤与半透明材质的透光质感。")
        }
        "tessellation" => ("曲面细分", "降低地形与建筑几何曲面细分开销。"),
        "lod_scale" => (
            "物体细节距离 (LOD)",
            "数值越低，远处模型简化越早，越省 CPU 与 GPU。",
        ),
        "grass_lod" => ("草地细节距离", "控制草地与植被的渲染距离与密度。"),
        "tree_quality" => ("树木质量", "控制棕榈树与植被枝叶精细度。"),
        "tree_tessellation_enabled" => ("树木曲面细分", "开关树干与枝叶的几何细分。"),
        "imposter_quality" => ("远景替身质量", "控制极远处建筑与树木的平面替身清晰度。"),
        "decal_quality" => ("贴花质量", "控制弹孔、胎痕与路面涂鸦的清晰度与数量。"),
        "deepsurface_quality" => ("深层地形形变", "控制沙滩、泥地与积雪的车辙压痕精度。"),
        "damage_models_enabled" => ("载具与物体损伤", "开关车辆碰撞凹陷与物体破坏形变。"),
        "alpha_transmission" => ("薄材质透光质量", "控制树叶与布料的背光透射精度。"),
        "fur_display_quality" => ("毛皮渲染质量", "控制动物与服装毛皮渲染精细度。"),
        "hair_simulation_quality" => ("头发物理模拟", "控制角色发丝动态摆动模拟精度。"),
        "ssro_sample_count" => (
            "屏幕空间反射/遮蔽采样",
            "降低采样次数可明显减少像素着色器开销。",
        ),
        "vehicle_lod_bias" => ("载具细节偏移", "控制远处车辆模型切换到简模的距离偏移。"),
        "vehicle_hd_count" => ("高清载具同屏上限", "限制同时以最高精度渲染的车辆数量。"),
        "ped_lod_bias" => ("行人细节偏移", "控制远处行人模型切换到简模的距离偏移。"),
        "vrs_enabled" => (
            "可变速率着色 (VRS)",
            "开启硬件 VRS 可在几乎无损画质下提升 GPU 帧率。",
        ),
        "rt_directional_shadows" => ("光追太阳阴影", "控制硬件光追太阳阴影开关与精度。"),
        "rt_local_shadows" => ("光追局部阴影", "控制硬件光追局部光源阴影。"),
        "rt_lod_light_shadows" => ("光追远景光源阴影", "对远处光源启用光线追踪阴影。"),
        "rt_distant_shadows" => ("光追远景阴影", "开关远处光源的光线追踪阴影。"),
        "rt_dynamic_shadows" => ("光追动态物体阴影", "开关移动车辆与人物的光线追踪阴影。"),
        "bvh_quality" => (
            "光追 BVH 结构精度",
            "降低 BVH 构建开销以减轻 CPU 与显卡负担。",
        ),
        "shadow_soft_shadows" => ("柔和阴影质量", "控制阴影边缘柔化与半影采样精度。"),
        "shadow_alpha_shadow_quality" => {
            ("半透明物体阴影", "控制树叶、栅栏等镂空物体的投射阴影精度。")
        }
        "shadow_alpha_tinted_shadows" => ("彩色透光阴影", "开关彩色玻璃等半透明材质的染色投影。"),
        "shadow_grass_shadows" => ("草地阴影质量", "控制草丛与灌木的局部阴影。"),
        "shadow_long_shadows" => ("长距离阴影", "开关日出日落时的超长拉影效果。"),
        "shadow_particle_shadows" => ("粒子投射阴影", "开关烟雾与尘土粒子的投射阴影。"),
        "world_height_shadow_quality" => ("地形高度图阴影", "控制大范围山体与建筑的宏观测绘阴影。"),
        "lens_flares_screen_res_div_exponent" => (
            "镜头光晕分辨率",
            "镜头光晕按屏幕分辨率的缩小档位（全分辨率到 1/16）。",
        ),
        "tex_lod_scale_global" => ("全局贴图距离", "整体控制场景贴图保持高清细节的距离。"),
        "tex_lod_scale_mat_high" => ("高精细材质距离", "高精细材质保持高清贴图的距离。"),
        "tex_lod_scale_mat_med" => ("中精细材质距离", "中等精细材质保持高清贴图的距离。"),
        "tex_lod_scale_mat_low" => ("低精细材质距离", "基础材质保持高清贴图的距离。"),
        "tex_lod_scale_buildings" => ("建筑贴图距离", "建筑物表面贴图保持高清的距离。"),
        "tex_lod_scale_objects" => ("物件贴图距离", "街道物件与道具贴图保持高清的距离。"),
        "tex_lod_scale_hd" => ("高清模型贴图距离", "高精度模型保持高清贴图的距离。"),
        "tex_lod_scale_orphan_hd" => ("独立高清模型贴图距离", "无父级模型的高精度模型保持高清贴图的距离。"),
        "tex_lod_scale_lod" => ("远景模型贴图距离", "远景 LOD 模型贴图保持清晰的距离。"),
        "tex_lod_scale_slod1" => ("超远景贴图距离 1 级", "第一级超远景模型保持贴图细节的距离。"),
        "tex_lod_scale_slod2" => ("超远景贴图距离 2 级", "第二级超远景模型保持贴图细节的距离。"),
        "tex_lod_scale_slod3" => ("超远景贴图距离 3 级", "第三级超远景模型保持贴图细节的距离。"),
        "tex_lod_scale_slod4" => ("超远景贴图距离 4 级", "第四级超远景模型保持贴图细节的距离。"),
        "texture_streaming_quality" => (
            "贴图流式加载质量",
            "控制移动与驾驶过程中场景贴图流式载入的质量等级。",
        ),
        "small_cull_threshold" => (
            "小物件剔除阈值",
            "屏幕占比低于该阈值的小物件将被隐藏，数值越低保留越多细节。",
        ),
        "ped_prop_max_texture_quality" => (
            "人物配饰贴图上限",
            "限制 NPC 帽子、眼镜等配饰的最高贴图等级。",
        ),
        "pom_quality" => (
            "视差遮蔽贴图 (POM)",
            "控制砖墙、地面等材质凹凸立体深度的精细程度。",
        ),
        _ => {
            return (
                fallback_label.to_string(),
                "VODKA v0.8.1 引擎底层参数（与启动器 settings.ini 双向同步）。",
            );
        }
    };
    (zh.to_string(), desc)
}

/// Localizes common option choice values for crisp Chinese display.
pub(crate) fn zh_value(raw: &str) -> String {
    let t = raw.trim();
    match t.to_ascii_lowercase().as_str() {
        "off" | "false" => "关".into(),
        "on" | "true" => "开".into(),
        "default" => "默认".into(),
        "game" => "游戏默认".into(),
        "original" => "原版".into(),
        "borderless" => "无边框全屏".into(),
        "windowed" => "窗口模式".into(),
        "native" => "原生 (Native)".into(),
        "ultra quality" | "ultra_quality" => "超高质量".into(),
        "quality" => "质量".into(),
        "balanced" => "均衡".into(),
        "performance" => "性能".into(),
        "ultra_performance" | "ultra performance" => "超级性能".into(),
        "low" => "低".into(),
        "medium" => "中".into(),
        "high" => "高".into(),
        "ultra" => "超高".into(),
        "full" => "全分辨率".into(),
        "half" => "半分辨率".into(),
        "quarter" => "四分之一".into(),
        "top left" | "top-left" => "左上".into(),
        "top right" | "top-right" => "右上".into(),
        "bottom left" | "bottom-left" => "左下".into(),
        "bottom right" | "bottom-right" => "右下".into(),
        "linear" => "线性".into(),
        "quadratic" => "二次曲线".into(),
        "game default" => "游戏默认".into(),
        "game default (taau)" => "游戏默认 (TAAU)".into(),
        "auto" => "自动".into(),
        "always" => "始终显示".into(),
        "auto (1.5s)" => "自动 (1.5秒)".into(),
        "boost" => "开启 + 增强 (Boost)".into(),
        "keys" => "键鼠图标".into(),
        "tap" => "连按".into(),
        "hold a" => "按住 A".into(),
        "click" => "按下摇杆".into(),
        "hold" => "按住".into(),
        "press a key" | "press a key..." => "请按下新按键...".into(),
        "(unbound)" | "unbound" | "none" => "未绑定".into(),
        "reset" => "重置".into(),
        "press enter" => "按 Enter 重置".into(),
        _ if t.starts_with("default (") && t.ends_with(')') => {
            let inner = &t["default (".len()..t.len() - 1];
            format!("默认 ({})", zh_value(inner))
        }
        _ if t.starts_with("title (") && t.ends_with(')') => {
            let inner = &t["title (".len()..t.len() - 1];
            format!("游戏默认 ({})", zh_value(inner))
        }
        _ if t == "title" => "游戏默认".into(),
        _ => t.to_owned(),
    }
}

/// Paints a small rounded outlined keycap (`[Q]`, `[ENTER]`, `[SPACE]`, `[ESC]`) and returns its width.
fn draw_keycap(
    c: &mut Canvas,
    x: i32,
    mid_y: i32,
    label: &str,
    face: Face,
    filled: bool,
    k: f32,
    light: bool,
) -> i32 {
    let tw = c.text_width(label, face);
    let pad_x = (8.0 * k).round().max(4.0) as i32;
    let kw = (tw + pad_x * 2).max((24.0 * k).round() as i32);
    let kh = (22.0 * k).round().max(16.0) as i32;
    let y0 = mid_y - kh / 2;
    let (bg, fg, border_w) = if filled {
        if light {
            ((30, 41, 59), (248, 250, 252), None)
        } else {
            ((236, 228, 238), (34, 24, 42), None)
        }
    } else if light {
        ((232, 238, 248), (30, 41, 59), Some(1.1))
    } else {
        ((62, 42, 72), (235, 224, 238), Some(1.1))
    };
    c.round_rect(
        (x as f32, y0 as f32, (x + kw) as f32, (y0 + kh) as f32),
        4.0 * k,
        bg,
        bg,
        if filled { 0.94 } else { 0.72 },
        border_w,
    );
    let tx = x + (kw - tw) / 2;
    c.text_mid(tx, mid_y, label, face, fg, false);
    kw
}

/// Draws a sleek pill toggle switch (`○` left = off, `●` right = on) matching Screenshot 2.
fn draw_toggle_pill(
    c: &mut Canvas,
    x_right: i32,
    mid_y: i32,
    on: bool,
    selected: bool,
    k: f32,
    light: bool,
) -> i32 {
    let pw = (38.0 * k).round().max(26.0) as i32;
    let ph = (20.0 * k).round().max(14.0) as i32;
    let x0 = x_right - pw;
    let y0 = mid_y - ph / 2;
    let track: Rgb = if on {
        if light {
            (37, 99, 235)
        } else {
            (110, 210, 175)
        }
    } else if selected {
        if light {
            (148, 163, 184)
        } else {
            (118, 108, 128)
        }
    } else if light {
        (203, 213, 225)
    } else {
        (96, 80, 108)
    };
    let thumb: Rgb = if on { (255, 255, 255) } else { (238, 234, 242) };
    c.round_rect(
        (x0 as f32, y0 as f32, (x0 + pw) as f32, (y0 + ph) as f32),
        (ph as f32) * 0.5,
        track,
        track,
        0.95,
        None,
    );
    let inset = (3.0 * k).round().max(2.0) as i32;
    let d = (ph - inset * 2).max(8);
    let kx = if on { x0 + pw - inset - d } else { x0 + inset };
    let ky = y0 + inset;
    c.round_rect(
        (kx as f32, ky as f32, (kx + d) as f32, (ky + d) as f32),
        (d as f32) * 0.5,
        thumb,
        thumb,
        1.0,
        None,
    );
    pw
}

/// Paints the full-screen frosted-glass 8-tab F1 Settings & Controls menu.
pub(crate) fn painter(view: MenuView) -> Painter {
    Arc::new(move |out_w, out_h| {
        let w = out_w.max(640);
        let h = out_h.max(400);
        let mut c = Canvas::new(w, h)?;
        let light = larp_gpu::overlay::is_light_ui();
        let pct = ui_scale(h);
        let k = (h as f32 / 1080.0).clamp(0.55, 2.0);
        let sh = shadow(pct);

        // Palette harmonized with Screenshot 2 (deep plum frosted glass in dark mode, clean frost in light mode)
        let bg_top: Rgb = if light { (242, 246, 252) } else { (48, 26, 58) };
        let bg_bot: Rgb = if light { (228, 235, 246) } else { (34, 18, 46) };
        let text_main: Rgb = if light { (20, 28, 42) } else { (244, 238, 248) };
        let text_muted: Rgb = if light {
            (84, 96, 118)
        } else {
            (194, 178, 204)
        };
        let text_inv: Rgb = if light { (248, 250, 252) } else { (32, 22, 40) };
        let row_hi: Rgb = if light { (30, 41, 59) } else { (224, 210, 226) };
        let tab_hi: Rgb = if light { (30, 41, 59) } else { (216, 204, 220) };
        let divider: Rgb = if light {
            (196, 206, 222)
        } else {
            (114, 86, 128)
        };
        let accent_now: Rgb = if light {
            (219, 39, 119)
        } else {
            (236, 98, 146)
        };
        let accent_later: Rgb = if light { (217, 119, 6) } else { (248, 196, 92) };
        let accent_edit: Rgb = if light { (37, 99, 235) } else { (92, 216, 242) };

        // 1. Full-screen frosted translucent backdrop
        c.clear(bg_top);
        c.shade(
            (0.0, (h as f32) * 0.45, w as f32, h as f32),
            bg_top,
            bg_bot,
            0.0,
            0.72,
        );

        let margin_x = (32.0 * k).round() as i32;
        let title_y = (28.0 * k).round() as i32;

        // 2. Top-left title ("JiangChe Settings")
        let title_face = Face::ui(((30.0 * k).round() as u32).clamp(16, 56), true);
        c.text(
            margin_x,
            title_y,
            "JiangChe Settings",
            title_face,
            text_main,
            sh,
        );

        // 3. Top 8-tab bar: [Q] 显示 | 控制 | HUD 与统计 | 内存 | 超分辨率 | 帧 | 质量 | 阴影 [E]
        let tab_mid_y = (86.0 * k).round() as i32;
        let tab_face = Face::ui(((20.0 * k).round() as u32).clamp(12, 36), false);
        let tab_bold = Face::ui(((20.0 * k).round() as u32).clamp(12, 36), true);
        let cap_face = Face::mono(((14.0 * k).round() as u32).clamp(10, 24), true);

        let mut tx = margin_x;
        let q_w = draw_keycap(&mut c, tx, tab_mid_y, "Q", cap_face, true, k, light);
        tx += q_w + (16.0 * k).round() as i32;

        let tab_pad_x = (14.0 * k).round() as i32;
        let tab_h = (32.0 * k).round().max(22.0) as i32;
        for (i, tab) in view.tabs.iter().enumerate() {
            let active = i == view.tab_index;
            let face = if active { tab_bold } else { tab_face };
            let tw = c.text_width(tab, face);
            let pill_w = tw + tab_pad_x * 2;
            if active {
                c.round_rect(
                    (
                        tx as f32,
                        (tab_mid_y - tab_h / 2) as f32,
                        (tx + pill_w) as f32,
                        (tab_mid_y + tab_h / 2) as f32,
                    ),
                    4.0 * k,
                    tab_hi,
                    tab_hi,
                    0.92,
                    None,
                );
            }
            c.text_mid(
                tx + tab_pad_x,
                tab_mid_y,
                tab,
                face,
                if active { text_inv } else { text_muted },
                false,
            );
            tx += pill_w + (8.0 * k).round() as i32;
        }
        tx += (6.0 * k).round() as i32;
        let _ = draw_keycap(&mut c, tx, tab_mid_y, "E", cap_face, true, k, light);

        // 4. Split columns geometry
        let content_top = (148.0 * k).round() as i32;
        let footer_y = h as i32 - (56.0 * k).round() as i32;
        let split_x = ((w as f32) * 0.505).round() as i32;
        let left_x0 = margin_x;
        let left_x1 = split_x - (16.0 * k).round() as i32;
        let right_x0 = split_x + (86.0 * k).round() as i32;
        let right_x1 = w as i32 - margin_x;

        // Vertical center divider line
        let div_x = split_x as u32;
        let div_y0 = (content_top as u32).saturating_sub((6.0 * k).round() as u32);
        let div_y1 = ((content_top + (560.0 * k).round() as i32) as u32)
            .min(footer_y.saturating_sub(32) as u32);
        c.fill_rect(
            div_x,
            div_y0,
            div_x + ((2.0 * k).round() as u32).max(1),
            div_y1,
            divider,
        );

        // 5. Left column: section headers + setting rows
        let sec_face = Face::ui(((22.0 * k).round() as u32).clamp(13, 40), false);
        let row_face = Face::ui(((19.0 * k).round() as u32).clamp(12, 34), false);
        let row_bold = Face::ui(((19.0 * k).round() as u32).clamp(12, 34), true);
        let val_face = Face::ui(((18.0 * k).round() as u32).clamp(11, 32), false);
        let row_h = (52.0 * k).round().max(32.0) as i32;
        let sec_h = (44.0 * k).round().max(26.0) as i32;
        let sec_gap = (18.0 * k).round() as i32;
        let list_bottom = footer_y - (74.0 * k).round() as i32;
        let avail_h = (list_bottom - content_top).max(row_h);

        let span_height = |from: usize, to: usize| -> i32 {
            let mut h_acc = 0;
            for (offset, r) in view.rows[from..=to].iter().enumerate() {
                if r.section.is_some() {
                    if offset > 0 {
                        h_acc += sec_gap;
                    }
                    h_acc += sec_h;
                }
                if !(r.section.is_some() && r.label.is_empty()) {
                    h_acc += row_h;
                }
            }
            h_acc
        };

        let sel_idx = view.rows.iter().position(|r| r.selected).unwrap_or(0);
        let mut start_idx = 0;
        if !view.rows.is_empty() {
            while start_idx < sel_idx && span_height(start_idx, sel_idx) > avail_h {
                start_idx += 1;
            }
            if start_idx > 0
                && view.rows[start_idx].section.is_none()
                && view.rows[start_idx - 1].section.is_some()
                && view.rows[start_idx - 1].label.is_empty()
                && span_height(start_idx - 1, sel_idx) <= avail_h
            {
                start_idx -= 1;
            }
        }

        let mut cy = content_top;
        for row in view.rows.iter().skip(start_idx) {
            let heading_only = row.section.is_some() && row.label.is_empty();
            if let Some(sec) = &row.section {
                if cy > content_top {
                    cy += sec_gap;
                }
                if cy + sec_h + row_h > list_bottom {
                    break;
                }
                c.text(left_x0, cy, sec, sec_face, text_main, sh);
                let line_y = (cy + (34.0 * k).round() as i32) as u32;
                c.fill_rect(left_x0 as u32, line_y, left_x1 as u32, line_y + 1, divider);
                cy += sec_h;
                if heading_only {
                    continue;
                }
            }
            if cy + row_h > list_bottom {
                break;
            }
            let mid_y = cy + row_h / 2;
            if row.selected {
                c.round_rect(
                    (
                        left_x0 as f32,
                        cy as f32,
                        left_x1 as f32,
                        (cy + row_h - (4.0 * k).round() as i32) as f32,
                    ),
                    3.0 * k,
                    row_hi,
                    row_hi,
                    0.92,
                    None,
                );
            } else {
                let sep_y = (cy + row_h - 1) as u32;
                c.fill_rect(left_x0 as u32, sep_y, left_x1 as u32, sep_y + 1, divider);
            }

            let fg_label = if row.selected { text_inv } else { text_main };
            let fg_val = if row.editing {
                accent_edit
            } else if row.fixed {
                accent_later
            } else if row.changed {
                accent_later
            } else if row.selected {
                text_inv
            } else {
                text_main
            };

            // Right side of row: either pill toggle (`关 [○ ]`) or multi-choice (`3x  4 / 7  < >`)
            let right_pad = (16.0 * k).round() as i32;
            let mut right_edge = left_x1 - right_pad;
            if let Some(on) = row.toggle {
                let pw = draw_toggle_pill(&mut c, right_edge, mid_y, on, row.selected, k, light);
                right_edge -= pw + (12.0 * k).round() as i32;
                let state_txt = if on { "ON" } else { "OFF" };
                let sw = c.text_width(state_txt, val_face);
                c.text_mid(right_edge - sw, mid_y, state_txt, val_face, fg_val, false);
                right_edge -= sw + (16.0 * k).round() as i32;
            } else {
                let val_display = if let Some((cur, total)) = row.counter {
                    if row.editing {
                        format!("{}   {} / {}   ◀ ▶", row.value, cur, total)
                    } else {
                        format!("{}   {} / {}   < >", row.value, cur, total)
                    }
                } else {
                    row.value.clone()
                };
                let vw = c.text_width(&val_display, val_face);
                c.text_mid(
                    right_edge - vw,
                    mid_y,
                    &val_display,
                    val_face,
                    fg_val,
                    false,
                );
                right_edge -= vw + (16.0 * k).round() as i32;
            }

            let label_x = left_x0 + (12.0 * k).round() as i32;
            let max_lw = (right_edge - label_x).max((120.0 * k).round() as i32);
            let lface = if row.selected { row_bold } else { row_face };
            let fitted_label = c.fitted(&row.label, lface, max_lw);
            c.text_mid(label_x, mid_y, fitted_label, lface, fg_label, false);

            cy += row_h;
        }

        // Bottom-left row counter ("1 / 10")
        let cnt_face = Face::mono(((17.0 * k).round() as u32).clamp(11, 30), false);
        c.text(
            left_x0,
            footer_y - (52.0 * k).round() as i32,
            &view.counter_text,
            cnt_face,
            text_muted,
            sh,
        );

        // 6. Right column: title + description + vertical "选项" list + timing + engine status + footer
        let r_inner_w = (right_x1 - right_x0).max((220.0 * k).round() as i32);
        let dt_face = Face::ui(((25.0 * k).round() as u32).clamp(14, 44), false);
        let dd_face = Face::ui(((19.0 * k).round() as u32).clamp(12, 32), false);
        let ch_face = Face::ui(((18.0 * k).round() as u32).clamp(11, 30), false);
        let ch_bold = Face::ui(((18.0 * k).round() as u32).clamp(11, 30), true);

        let mut ry = content_top;
        let t_fit = c.fitted(&view.detail_title, dt_face, r_inner_w);
        c.text(right_x0, ry, t_fit, dt_face, text_main, sh);
        let r_line_y = (ry + (36.0 * k).round() as i32) as u32;
        c.fill_rect(
            right_x0 as u32,
            r_line_y,
            right_x1 as u32,
            r_line_y + 1,
            divider,
        );
        ry += (52.0 * k).round() as i32;

        // Multi-line wrapped Chinese description
        let line_step = (28.0 * k).round().max(18.0) as i32;
        for para in view.detail_desc.lines() {
            let mut rest = para.trim();
            for _ in 0..5 {
                if rest.is_empty() {
                    break;
                }
                let chunk = c.fitted(rest, dd_face, r_inner_w);
                if chunk.is_empty() {
                    break;
                }
                c.text(right_x0, ry, chunk, dd_face, text_main, sh);
                ry += line_step;
                rest = rest[chunk.len()..].trim_start();
            }
        }

        // Vertical "选项" choice list (just like Screenshot 2)
        if !view.detail_choices.is_empty() {
            ry += (14.0 * k).round() as i32;
            c.text(right_x0, ry, "Options", dd_face, text_main, sh);
            ry += line_step;
            let choice_x = right_x0 + (18.0 * k).round() as i32;
            let choice_step = (26.0 * k).round().max(17.0) as i32;
            for (choice_txt, is_cur) in view.detail_choices.iter().take(9) {
                if ry + choice_step > footer_y - (130.0 * k).round() as i32 {
                    break;
                }
                let face = if *is_cur { ch_bold } else { ch_face };
                let col = if *is_cur { text_main } else { text_muted };
                let fit = c.fitted(choice_txt, face, r_inner_w - (24.0 * k).round() as i32);
                c.text(choice_x, ry, fit, face, col, sh);
                ry += choice_step;
            }
        }

        // Timing badge ("立即生效。" in rose / "下次启动生效。" in amber)
        ry += (18.0 * k).round() as i32;
        if !view.detail_timing.is_empty() && ry < footer_y - (70.0 * k).round() as i32 {
            let t_col = if view.status_is_now {
                accent_now
            } else {
                accent_later
            };
            c.text(right_x0, ry, &view.detail_timing, ch_face, t_col, sh);
            ry += line_step;
        }
        if !view.detail_status.is_empty() && ry < footer_y - (44.0 * k).round() as i32 {
            let st_fit = c.fitted(&view.detail_status, ch_face, r_inner_w);
            c.text(right_x0, ry, st_fit, ch_face, text_main, sh);
            ry += line_step;
        }
        if !view.detail_footer.is_empty() && ry < footer_y - (20.0 * k).round() as i32 {
            let ft_fit = c.fitted(&view.detail_footer, ch_face, r_inner_w);
            c.text(right_x0, ry, ft_fit, ch_face, text_muted, sh);
        }

        // 7. Bottom-right keycap bar matching Screenshot 2
        let foot_mid = h as i32 - (32.0 * k).round() as i32;
        let hint_face = Face::ui(((18.0 * k).round() as u32).clamp(11, 30), false);
        let hints: &[(&str, &str)] = if view.rebind_mode {
            &[("Cancel", "ESC"), ("Clear", "DEL"), ("Bind", "ANY KEY")]
        } else {
            &[
                ("Reset All", "F"),
                ("Default", "SPACE"),
                ("Tabs", "Q / E"),
                ("Select", "ENTER"),
                ("Back", "ESC"),
            ]
        };
        let gap_item = (24.0 * k).round() as i32;
        let gap_cap = (8.0 * k).round() as i32;
        // Measure right-aligned total width
        let mut total_w = 0i32;
        for (idx, (lbl, key)) in hints.iter().enumerate() {
            let lw = c.text_width(lbl, hint_face);
            let kw = (c.text_width(key, cap_face) + (16.0 * k).round() as i32)
                .max((24.0 * k).round() as i32);
            total_w += lw + gap_cap + kw;
            if idx + 1 < hints.len() {
                total_w += gap_item;
            }
        }
        let mut hx = (w as i32 - margin_x - total_w).max(margin_x);
        for (lbl, key) in hints {
            c.text_mid(hx, foot_mid, lbl, hint_face, text_main, false);
            hx += c.text_width(lbl, hint_face) + gap_cap;
            let kw = draw_keycap(&mut c, hx, foot_mid, key, cap_face, false, k, light);
            hx += kw + gap_item;
        }

        // Apply frosted translucent alpha across the full screen
        let cw = c.width;
        let ch = c.height;
        let mut rgba = c.finish();
        let alpha = if light { 226u8 } else { 206u8 };
        for px in &mut rgba {
            if px[3] == 255 {
                px[3] = alpha;
            }
        }
        Some((cw, ch, rgba))
    })
}
