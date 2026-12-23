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
                    Control::Pad { buttons, listening, .. } => {
                        let text = if *listening {
                            "Press button...".to_owned()
                        } else if buttons.is_empty() {
                            "None".to_owned()
                        } else {
                            buttons
                                .iter()
                                .map(|&b| crate::modules::gameinput::remap::name(b as usize))
                                .collect::<Vec<_>>()
                                .join(" + ")
                        };
                        (text, None, None, *listening, false)
                    }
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

/// English display label & concise description for VODKA v0.9.0 `settings.ini` keys.
pub(crate) fn zh_setting(key: &str, fallback_label: &str) -> (String, &'static str) {
    let (zh, desc) = match key {
        "resolution" => (
            "Output Resolution",
            "Game window and display output resolution. Takes effect on next launch.",
        ),
        "display_mode" => (
            "Display Mode",
            "Switch between borderless fullscreen and windowed mode (or press Alt+Enter).",
        ),
        "hdr" => (
            "HDR High Dynamic Range",
            "Enable HDR10 wide-gamut output (requires HDR enabled in Windows display settings).",
        ),
        "hdr_peak_brightness" => (
            "HDR Peak Brightness",
            "Calibrate maximum luminance of your HDR display (400-4000 nits).",
        ),
        "hdr_black_level" => (
            "HDR Black Level",
            "Adjust HDR shadow floor to fix washed-out or crushed dark scenes.",
        ),
                "frame_pacing" => ("Smooth Frame Pacing", "Evenly paces frames below the FPS cap to reduce micro-stutter (live)."),
        "texture_sharpness" => ("Texture Sharpness", "Balances texture mip filtering sharpness."),
        "anisotropic_filtering" => ("Anisotropic Filtering", "Improves oblique ground and road texture sharpness."),
        "full_reflections" => ("Full Reflections", "Enables higher-fidelity reflections."),
        "rain_fix" => ("Rain Fix", "Fixes missing overhead rain streaks."),
        "hdr_brightness" => ("HDR Brightness", "Adjust overall HDR mid-tone picture brightness."),
        "hdr_paper_white" => (
            "HDR UI Brightness (HUD)",
            "Adjust paper-white brightness of subtitles and UI in HDR mode (80-500 nits).",
        ),
        "frame_rate" => ("Frame Rate Cap", "Set to 1000 or Unlimited to remove the original Xbox 30 FPS cap."),
        "desired_fps" => ("Target Frame Rate", "Internal target frame rate reference used by the engine."),
        "upscaler" => (
            "Upscaler",
            "Choose NVIDIA DLSS, AMD FSR, Intel XeSS, or the game's native TAAU.",
        ),
        "upscaler_mode" => (
            "Upscaler Quality",
            "Balance image quality and frame rate (Native / Quality / Balanced / Performance / Ultra Performance).",
        ),
        "upscaler_sharpening" => (
            "Upscaler Sharpening",
            "Adjust post-upscale sharpening strength (0 disables it).",
        ),
        "upscaler_sharpener" => ("Sharpening Algorithm", "Choose the post-upscale sharpener (RCAS or CAS)."),
        "ray_reconstruction" => (
            "DLSS Ray Reconstruction (RR)",
            "Replace traditional ray-tracing denoisers with AI denoising for sharper reflections and shadows.",
        ),
        "neural_rendering" => (
            "DLSS 5 Neural Rendering",
            "VODKA v0.9.0 native neural rendering (RTX only; install runtime in the launcher's System page first).",
        ),
        "neural_rendering_scale" => (
            "Neural Rendering Scale",
            "100% Native / 75% Balanced / 50% Lower VRAM & higher FPS.",
        ),
        "frame_generation" => (
            "Frame Generation Multiplier",
            "Generate 1 to 3 intermediate frames (2x to 4x; FSR is fixed at 2x). Requires upscaling.",
        ),
        "frame_generator" => (
            "Frame Generation Backend",
            "Automatically pick or manually specify DLSS / FSR / XeSS frame generation.",
        ),
        "reflex" => (
            "NVIDIA Reflex Low Latency",
            "Reduce render queue latency. On or Boost is recommended with frame generation.",
        ),
        "frame_warp" => (
            "Reflex 2 Frame Warp",
            "Experimental low-latency camera reprojection to reduce input delay on fast turns.",
        ),
        "frame_warp_reach" => (
            "Frame Warp Max Reach",
            "Limit maximum rotation angle for Reflex 2 reprojection (1.0-4.0 deg).",
        ),
        "texture_detail" => (
            "Texture Resolution",
            "On 6-8 GB VRAM GPUs, drop 1-2 levels to prevent VRAM spillover and texture pop-in.",
        ),
        "texture_quality" => ("Base Texture Quality", "Control the quality tier of the engine's base texture pool."),
        "manual_mip_bias" => (
            "Texture Mip Bias",
            "Negative values are sharper; positive values are softer and reduce distant shimmering.",
        ),
        "ped_max_texture_quality" => ("Ped Max Texture Quality", "Cap NPC character texture quality to save VRAM."),
        "vehicle_max_texture_quality" => ("Vehicle Max Texture Quality", "Cap vehicle exterior and interior texture quality."),
        "weapon_max_texture_quality" => ("Weapon Max Texture Quality", "Cap weapon model texture quality."),
        "decoration_resolution_shift" => (
            "Decoration Texture Shift",
            "Downscale small decoration textures by powers of two to save VRAM.",
        ),
        "hair_gpu_memory_budget" => ("Hair GPU Memory Budget", "Cap VRAM budget allocated for character hair rendering."),
        "max_tex_upgrades_per_frame" => (
            "Max Texture Upgrades / Frame",
            "Limit high-res texture streaming upgrades per frame to reduce driving stutter.",
        ),
        "async_compute_enabled" => (
            "Async Compute Queues",
            "Allow parallel scheduling of async compute workloads to improve GPU utilization.",
        ),
        "transfer_queues_enabled" => ("Transfer Queues", "Enable dedicated DMA transfer queues for textures and geometry."),
        "depth_of_field" => ("Depth of Field", "Control background blur during cutscenes and aiming."),
        "first_person" => ("First-Person View (F7)", "Enable or disable first-person camera mode."),
        "first_person_fov" => ("First-Person FOV", "Adjust horizontal field of view in first-person mode."),
        "vignette" => ("Vignette", "Control cinematic darkening around screen edges."),
        "aim_vignette" => ("Aim Vignette", "Control edge darkening when aiming down sights."),
        "dark_edges" => ("Dark Edges", "Control extra edge-darkening post-processing around the scene."),
        "heat_haze" => ("Heat Haze", "Control air-refraction distortion over hot roads and exhaust."),
        "draw_scale" => ("Internal Render Scale", "Directly scale the 3D scene's internal rendering resolution."),
        "crowd_density" => (
            "Pedestrian Density",
            "Lowering pedestrian density reduces CPU load and improves city frame rates.",
        ),
        "traffic_density" => ("Traffic Density", "Lowering traffic density reduces city draw calls and stutter."),
        "scaling_mode" => ("Native Scaling Mode", "Control built-in dynamic resolution when external upscaling is off."),
        "taa" => ("Built-in TAA", "Usually handled by the upscaler when an external upscaler is active."),
        "sharpen_intensity" => ("Advanced Sharpen Intensity", "Strength of the engine's built-in advanced sharpening filter."),
        "motion_blur" => ("Motion Blur", "Toggle motion blur during fast movement and camera turns."),
        "motion_blur_limit" => ("Motion Blur Limit", "Cap maximum blur radius per frame."),
        "motion_blur_scale" => ("Motion Blur Scale", "Adjust overall motion blur intensity."),
        "gamma" => ("Gamma", "Adjust overall picture brightness and shadow detail."),
        "sync_interval" => (
            "VSync Interval",
            "0 = VSync off (lowest latency), 1 = lock to display refresh rate.",
        ),
        "panel_scale" => (
            "Performance Panel Scale",
            "Adjust F9 performance panel size (automatically clamped to fit the screen).",
        ),
        "panel_position" => (
            "Performance Panel Position",
            "Choose which screen corner hosts the F9 performance panel.",
        ),
        "menu_scale" => (
            "Settings Menu Scale",
            "Adjust overall size of the F1 settings menu and text (always centered).",
        ),
        "overlay_opacity" => (
            "Overlay Opacity",
            "Lower values reveal more of the game behind F9 / F1 / notices while keeping text crisp.",
        ),
        "perf_alerts" => (
            "Performance Alerts (F11)",
            "Detect VRAM/frame-rate bottlenecks and show a top notice (off by default).",
        ),
        "rain_fix" => (
            "Raindrop Particle Fix",
            "Boost rain streak visibility in non-scripted rain (matches original by default).",
        ),
        "left_stick_sensitivity" => (
            "Left Stick Sensitivity",
            "Adjust overall sensitivity multiplier for the left stick (movement/steering).",
        ),
        "left_stick_curve" => (
            "Left Stick Response Curve",
            "Adjust the non-linear response curve of the left stick from center to edge.",
        ),
        "right_stick_sensitivity" => (
            "Right Stick Sensitivity",
            "Adjust overall sensitivity multiplier for the right stick (camera/aim).",
        ),
        "right_stick_curve" => (
            "Right Stick Response Curve",
            "Adjust the non-linear response curve of the right stick from center to edge.",
        ),
        "map_msaa" => ("Map MSAA", "Enable multisample anti-aliasing on pause-map edges."),
        "timecycle_quality" => ("Timecycle & Atmosphere", "Control day/night cycle, sky color temperature, and fog quality."),
        "graphics_quality_preset" => ("Graphics Quality Preset", "Engine internal graphics preset index."),
        "directional_shadow_quality" => ("Sun Shadow Quality", "Lowering significantly reduces GPU shadow rendering cost."),
        "local_shadow_quality" => ("Local Light Shadows", "Reduce shadow rendering cost for streetlamps and indoor lights."),
        "directional_screen_space_shadow_quality" => {
            ("Sun Screen-Space Shadows", "Adjust screen-space precision for fine distant contact shadows.")
        }
        "global_illumination_quality" => ("Global Illumination (GI)", "Control bounced light and ambient lighting precision."),
        "lighting_quality" => ("Lighting Quality", "Control primary light and mixed scene lighting quality."),
        "reflection_quality" => ("Reflection Quality", "Control water and vehicle reflection resolution (restart required)."),
        "mirror_quality" => ("Mirror Quality", "Control vehicle and interior mirror reflection precision."),
        "volumetrics_quality" => ("Volumetric Clouds & Fog", "Lowering volumetric sampling significantly boosts frame rate."),
        "volumetrics_lighting_quality" => ("Volumetric Lighting", "Control sampling quality of light shafts through clouds and fog."),
        "volumetrics_raymarch_resolution_unclamped" => {
            ("Full-Res Cloud Raymarch", "Turning off substantially cuts volumetric cloud GPU time.")
        }
        "water_quality" => ("Water Quality", "Control ocean and water refraction and wave detail."),
        "water_lighting_quality" => ("Water Lighting Quality", "Control water refraction and specular lighting precision."),
        "water_reflection_res_x" => ("Water Reflection Width", "Horizontal resolution of planar water reflection textures."),
        "water_reflection_res_y" => ("Water Reflection Height", "Vertical resolution of planar water reflection textures."),
        "water_reflection_ssr" => ("Water SSR", "Toggle real-time screen-space reflections on water."),
        "water_simulation_quality" => ("Water Simulation", "Control wave interaction and fluid simulation precision."),
        "water_surface_wave_sim_quality" => ("Ocean Wave Simulation", "Control large-scale ocean wave surface detail."),
        "water_tessellation_quality" => ("Water Tessellation", "Control water mesh tessellation density."),
        "particle_quality" => ("Particle Quality", "Control density of smoke, explosions, and spark particles."),
        "subsurface_scatter_quality" => {
            ("Subsurface Scattering (Skin)", "Control light transmission through skin and translucent materials.")
        }
        "tessellation" => ("Tessellation", "Reduce terrain and building geometry tessellation overhead."),
        "lod_scale" => (
            "Object LOD Scale",
            "Lower values simplify distant models sooner to save CPU and GPU time.",
        ),
        "grass_lod" => ("Grass LOD Distance", "Control rendering distance and density of grass and foliage."),
        "tree_quality" => ("Tree Quality", "Control palm tree and vegetation foliage detail."),
        "tree_tessellation_enabled" => ("Tree Tessellation", "Toggle geometric tessellation on trunks and branches."),
        "imposter_quality" => ("Imposter Quality", "Control clarity of distant billboarded buildings and trees."),
        "decal_quality" => ("Decal Quality", "Control clarity and count of bullet holes, tire marks, and graffiti."),
        "deepsurface_quality" => ("Deep Surface Deformation", "Control track deformation detail in sand, mud, and snow."),
        "damage_models_enabled" => ("Damage Models", "Toggle vehicle crash dents and object destruction deformation."),
        "alpha_transmission" => ("Alpha Transmission", "Control backlight transmission precision on leaves and fabric."),
        "fur_display_quality" => ("Fur Quality", "Control rendering detail of animal and clothing fur."),
        "hair_simulation_quality" => ("Hair Simulation", "Control dynamic strand simulation precision on characters."),
        "ssro_sample_count" => (
            "SSR/SSAO Sample Count",
            "Lowering sample count noticeably reduces pixel shader cost.",
        ),
        "vehicle_lod_bias" => ("Vehicle LOD Bias", "Adjust distance bias for switching distant vehicles to simpler models."),
        "vehicle_hd_count" => ("HD Vehicle Limit", "Cap how many vehicles render at highest detail simultaneously."),
        "ped_lod_bias" => ("Pedestrian LOD Bias", "Adjust distance bias for switching distant pedestrians to simpler models."),
        "vrs_enabled" => (
            "Variable Rate Shading (VRS)",
            "Enable hardware VRS to boost GPU frame rates with minimal visual impact.",
        ),
        "rt_directional_shadows" => ("RT Sun Shadows", "Control hardware ray-traced sun shadow toggle and precision."),
        "rt_local_shadows" => ("RT Local Shadows", "Control hardware ray-traced local light shadows."),
        "rt_lod_light_shadows" => ("RT LOD Light Shadows", "Enable ray-traced shadows for distant LOD lights."),
        "rt_distant_shadows" => ("RT Distant Shadows", "Toggle ray-traced shadows for distant light sources."),
        "rt_dynamic_shadows" => ("RT Dynamic Shadows", "Toggle ray-traced shadows for moving vehicles and characters."),
        "bvh_quality" => (
            "RT BVH Quality",
            "Lower BVH build cost to ease CPU and GPU workload.",
        ),
        "shadow_soft_shadows" => ("Soft Shadow Quality", "Control shadow edge softening and penumbra sampling precision."),
        "shadow_alpha_shadow_quality" => {
            ("Alpha Shadow Quality", "Control cast-shadow precision for foliage, fences, and cutouts.")
        }
        "shadow_alpha_tinted_shadows" => ("Tinted Alpha Shadows", "Toggle colored shadows through stained glass and translucent surfaces."),
        "shadow_grass_shadows" => ("Grass Shadows", "Control local shadows cast by grass and bushes."),
        "shadow_long_shadows" => ("Long Shadows", "Toggle elongated sunrise and sunset shadows."),
        "shadow_particle_shadows" => ("Particle Shadows", "Toggle cast shadows from smoke and dust particles."),
        "world_height_shadow_quality" => ("World Height Shadows", "Control large-scale terrain and building heightmap shadows."),
        "lens_flares_screen_res_div_exponent" => (
            "Lens Flare Resolution",
            "Resolution divisor for lens flares relative to screen size (full to 1/16).",
        ),
        "tex_lod_scale_global" => ("Global Texture LOD", "Overall distance at which scene textures remain sharp."),
        "tex_lod_scale_mat_high" => ("High Material Texture LOD", "Distance at which high-detail materials stay sharp."),
        "tex_lod_scale_mat_med" => ("Medium Material Texture LOD", "Distance at which medium-detail materials stay sharp."),
        "tex_lod_scale_mat_low" => ("Low Material Texture LOD", "Distance at which base materials stay sharp."),
        "tex_lod_scale_buildings" => ("Building Texture LOD", "Distance at which building surface textures stay sharp."),
        "tex_lod_scale_objects" => ("Object Texture LOD", "Distance at which street objects and props stay sharp."),
        "tex_lod_scale_hd" => ("HD Model Texture LOD", "Distance at which high-detail models stay sharp."),
        "tex_lod_scale_orphan_hd" => ("Orphan HD Texture LOD", "Distance at which unparented high-detail models stay sharp."),
        "tex_lod_scale_lod" => ("LOD Model Texture LOD", "Distance at which distant LOD model textures stay sharp."),
        "tex_lod_scale_slod1" => ("SLOD1 Texture LOD", "Distance at which tier-1 super-LOD models keep texture detail."),
        "tex_lod_scale_slod2" => ("SLOD2 Texture LOD", "Distance at which tier-2 super-LOD models keep texture detail."),
        "tex_lod_scale_slod3" => ("SLOD3 Texture LOD", "Distance at which tier-3 super-LOD models keep texture detail."),
        "tex_lod_scale_slod4" => ("SLOD4 Texture LOD", "Distance at which tier-4 super-LOD models keep texture detail."),
        "texture_streaming_quality" => (
            "Texture Streaming Quality",
            "Control scene texture streaming quality while moving and driving.",
        ),
        "small_cull_threshold" => (
            "Small Object Cull Threshold",
            "Hide objects smaller than this screen share; lower values keep more detail.",
        ),
        "ped_prop_max_texture_quality" => (
            "Ped Prop Max Texture Quality",
            "Cap maximum texture tier for NPC hats, glasses, and other props.",
        ),
        "pom_quality" => (
            "Parallax Occlusion Mapping",
            "Control depth relief detail on brick walls, ground, and similar materials.",
        ),
        _ => {
            return (
                fallback_label.to_string(),
                "VODKA v0.9.0 low-level engine parameter (synced with launcher settings.ini).",
            );
        }
    };
    (zh.to_string(), desc)
}

/// Normalizes common option choice values for crisp display.
pub(crate) fn zh_value(raw: &str) -> String {
    let t = raw.trim();
    match t.to_ascii_lowercase().as_str() {
        "off" | "false" => "Off".into(),
        "on" | "true" => "On".into(),
        "default" => "Default".into(),
        "game" => "Game default".into(),
        "original" => "Original".into(),
        "borderless" => "Borderless".into(),
        "windowed" => "Windowed".into(),
        "native" => "Native".into(),
        "ultra quality" | "ultra_quality" => "Ultra Quality".into(),
        "quality" => "Quality".into(),
        "balanced" => "Balanced".into(),
        "performance" => "Performance".into(),
        "ultra_performance" | "ultra performance" => "Ultra Performance".into(),
        "low" => "Low".into(),
        "medium" => "Medium".into(),
        "high" => "High".into(),
        "ultra" => "Ultra".into(),
        "full" => "Full".into(),
        "half" => "Half".into(),
        "quarter" => "Quarter".into(),
        "top left" | "top-left" => "Top left".into(),
        "top right" | "top-right" => "Top right".into(),
        "bottom left" | "bottom-left" => "Bottom left".into(),
        "bottom right" | "bottom-right" => "Bottom right".into(),
        "linear" => "Linear".into(),
        "quadratic" => "Quadratic".into(),
        "game default" => "Game default".into(),
        "game default (taau)" => "Game default (TAAU)".into(),
        "auto" => "Auto".into(),
        "always" => "Always".into(),
        "auto (1.5s)" => "Auto (1.5s)".into(),
        "boost" => "On + Boost".into(),
        "keys" => "Keyboard/Mouse".into(),
        "tap" => "Tap".into(),
        "hold a" => "Hold A".into(),
        "click" => "Click".into(),
        "hold" => "Hold".into(),
        "press a key" | "press a key..." => "Press a key...".into(),
        "(unbound)" | "unbound" | "none" => "Unbound".into(),
        "reset" => "Reset".into(),
        "press enter" => "Press Enter to reset".into(),
        _ if t.starts_with("default (") && t.ends_with(')') => {
            let inner = &t["default (".len()..t.len() - 1];
            format!("Default ({})", zh_value(inner))
        }
        _ if t.starts_with("title (") && t.ends_with(')') => {
            let inner = &t["title (".len()..t.len() - 1];
            format!("Game default ({})", zh_value(inner))
        }
        _ if t == "title" => "Game default".into(),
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

        // 3. Top 8-tab bar: [Q] Display | Controls | HUD & Stats | Memory | Upscaler | Frames | Quality | Shadows [E]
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

            // Right side of row: either pill toggle (`OFF [o ]`) or multi-choice (`3x  4 / 7  < >`)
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

        // 6. Right column: title + description + vertical "Options" list + timing + engine status + footer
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

        // Vertical "Options" choice list (just like Screenshot 2)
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

        // Timing badge ("Applies now." in rose / "Next start." in amber)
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
