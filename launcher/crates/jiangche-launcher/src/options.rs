//! The launch options of the Play page and the environment each one sets. Every option that
//! reaches VIctory goes through the one table in `env_pairs`, and `ENV_NAMES` lists the variable
//! names it may use: a test checks each of them against VIctory's own sources in this tree, so an
//! option never names a variable nothing reads.
//!
//! Not offered, because the Neptune tree of VIctory has nothing behind them: the Series S console
//! profile. Discord presence stays off (VICTORY_DISCORD=0, set by `anyxboxx run`).

use serde::{Deserialize, Serialize};

use crate::env::Pair;

/// Three-state ReBAR Direct Heap policy (`LARP_HEAP_DIRECT`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HeapDirectMode {
    #[default]
    Auto,
    On,
    Off,
}

impl HeapDirectMode {
    pub const ALL: [Self; 3] = [Self::Auto, Self::On, Self::Off];

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto (NV/Intel On, AMD Off)",
            Self::On => "Force On",
            Self::Off => "Force Off",
        }
    }
}

pub const DISPLAY_MODE: &str = "VICTORY_DISPLAY_MODE";
/// Output size for upstream `play --res 1440`. If unset, derives from monitor aspect ratio (32:9 -> 5120x1440).
pub const NATIVE_SIZE: &str = "VICTORY_NATIVE_SIZE";
/// The sizes the title has a display mode for: `VICTORY_DISPLAY_MODE` takes only these.
pub const TITLE_MODES: [(u32, u32); 5] = [
    (1280, 720),
    (1664, 936),
    (1920, 1080),
    (2560, 1440),
    (3840, 2160),
];
/// Borderless window covering the primary monitor (`VICTORY_FULLSCREEN=1`, via `SetWindowLong(WS_POPUP)`
/// + `SetWindowPos` in `lifecycle.rs`). This is the only borderless toggle: older launchers also wrote
/// `VICTORY_WINDOW_MODE=borderless`, which the engine never read (absent from the binary), so it was removed.
pub const FULLSCREEN: &str = "VICTORY_FULLSCREEN";
pub const LOG: &str = "VICTORY_LOG";
/// Top-left FPS line (`VIctory-NVIDIA 17 fps (frame gen 34 fps) ...`): on by default, write `0` to disable.
/// The old `VICTORY_OVERLAY` (F10 stats overlay) was never read by this engine and was replaced with this real toggle.
pub const FPS_LINE: &str = "VICTORY_FPS_LINE";
/// (Ported from VIctory-NVIDIA) AMD FSR 3 frame generation. The engine handles the swap-chain present itself
/// (log: `FSR gate: ... framegen=Some("1") gate=true`), so `VICTORY_FSR_SWAPCHAIN` is no longer needed.
/// Requires Series S profile (when DLSS is unavailable).
pub const FSR_FRAMEGEN: &str = "VICTORY_FSR_FRAMEGEN";
/// Prerequisites for FSR frame gen: `VICTORY_ASYNC_SUBMIT` opens the submit queue and relay/late advances present.
pub const ASYNC_SUBMIT: &str = "VICTORY_ASYNC_SUBMIT";
pub const RELAY: &str = "VICTORY_RELAY";
/// NVIDIA DLSS frame generation (RTX 40/50, requires optical flow accelerator) + DLSS upscaling.
pub const DLSS: &str = "VICTORY_DLSS";
/// DLSS upscaling quality preset (dlaa / quality / balanced / performance / ultraperformance).
/// The console's built-in FSR4 upscaler is broken in this build; switching to DLSS is the biggest measured gain
/// (RTX 3070 locally: 4-6 fps -> 9.5-10.6 fps).
pub const DLSS_MODE: &str = "VICTORY_DLSS_MODE";
/// DLSS model preset (default/e/f/j/k/l/m).
pub const DLSS_PRESET: &str = "VICTORY_DLSS_PRESET";
pub const FRAMEGEN: &str = "VICTORY_FRAMEGEN";
/// Frame generation multiplier: 2 to 6 (RTX 40 native 2x, RTX 50 up to 6x).
pub const FRAMEGEN_X: &str = "VICTORY_FRAMEGEN_X";
/// MFG Unlocker (github.com/dashdogy/MFG-Unlocker): lets RTX 20/30 (no optical flow accelerator) use
/// DLSS frame generation and unlocks the multiplier cap to 5. Set `1` to load it at startup.
pub const MFG_UNLOCKER: &str = "VICTORY_MFG_UNLOCKER";

/// Engine cache directory (in `play`'s KEPT allowlist, configurable via env var).
pub const CACHE_DIR: &str = "VICTORY_CACHE_DIR";

/// Engine home directory: holds saves, keybinds, and MFG Unlocker. Setting it to the launcher folder keeps it portable.
pub const HOME: &str = "VICTORY_HOME";

/// Game window / taskbar icon path (`.png` or `.ico`, read by `victory-hle/src/modules/icon.rs`;
/// falls back to the game logo if unset). The launcher points this to `jiangche.png`.
pub const ICON: &str = "VICTORY_ICON";

/// Skip self-restart after first-launch warmup: that step hangs during non-interactive launch.
pub const WARMUP_RESTART: &str = "VICTORY_WARMUP_RESTART";

/// Path to the in-game XMenu VI trainer DLL. Loaded natively via `LoadLibraryW` after the main window
/// appears (no exe patching, no remote thread injection), and excluded from mouse/keyboard focus checks.
pub const XMENU_DLL: &str = "DARNER_XMENU_DLL";

/// Indirect lighting stand-in when ray tracing is off (`VICTORY_AMBIENT`, 0.8 = 80% estimate; constant:0.3 = constant; 0 = off).
pub const AMBIENT: &str = "VICTORY_AMBIENT";
/// Indoor light hold ratio after lights leave the frustum without RT (`DARNER_AMBIENT_HOLD`, 0.6 prevents sudden blackouts, #305).
pub const AMBIENT_HOLD: &str = "DARNER_AMBIENT_HOLD";
/// Bounce buffer for large disk reads (`DARNER_READ_BOUNCE=1`): mitigates Win10 / Tencent ACE / Vanguard
/// returning all-zero shader DB reads that crash with `0x80000003` seconds after launch.
pub const READ_BOUNCE: &str = "DARNER_READ_BOUNCE";
/// MB withheld from the VRAM texture budget while frame generation is active (`DARNER_TEX_PARK_LESS_MB`):
/// 2300 MB default on 12 GB+; previously lowered to 900 MB on 8 GB to keep textures off system RAM.
pub const TEX_PARK_LESS_MB: &str = "DARNER_TEX_PARK_LESS_MB";
/// Once non-texture allocations (render targets, buffer copies, FG) fill the withheld room, return unused
/// room back to textures (`DARNER_TEX_PARK_LESS_SETTLE=1`). Upstream `play` sets this automatically;
/// `run` must pass it explicitly or the reservation is never reclaimed.
pub const TEX_PARK_LESS_SETTLE: &str = "DARNER_TEX_PARK_LESS_SETTLE";
/// Skip intro videos (`DARNER_SKIP_BINK=1`): mirrors F1's SKIP INTRO VIDEOS, pass-through only.
pub const SKIP_BINK: &str = "DARNER_SKIP_BINK";

/// VRAM ceiling for 8 GB-and-under cards when checking FG headroom (9 GiB avoids misclassifying 10/12 GB cards).
pub const EIGHT_GB_VRAM_CEIL: u64 = 9 * 1024 * 1024 * 1024;

/// Whether this card's VRAM safely accommodates the given frame-generation multiplier.
///
/// 4x/6x needs extra optical-flow buffers and generated frames per real frame, competing with the
/// texture budget on 8 GB cards. One field log (RTX 4060 8 GB, Series S + 1440p + high textures + 6x)
/// stalled for 18.7 s on load (46 ms CPU total across 158 threads, pure GPU hang), then crashed with
/// `0x887A0007` (DXGI_ERROR_DEVICE_HUNG).
///
/// Because other 8 GB users report smooth 6x, **this only warns and never overrides the user's pick**:
/// the UI displays a notice and startup logs a line.
pub fn multiplier_fits_card(vram_bytes: u64, framegen: FrameGen) -> bool {
    // Allow everything when VRAM is unknown (detection failed) rather than hiding options.
    if vram_bytes == 0 || vram_bytes > EIGHT_GB_VRAM_CEIL {
        return true;
    }
    !matches!(framegen, FrameGen::Dlss3x | FrameGen::Dlss4x)
}

/// Compute `DARNER_TEX_PARK_LESS_MB` for the given VRAM and frame-generation mode:
/// - FG off: `None` (no reservation);
/// - Any FG on: always `Some("2300")`, matching upstream `play`.
///
/// Earlier builds (v2.0.4) set `900` on <= 8 GB cards to curb shared memory, but that evicted textures
/// to system RAM too aggressively, causing constant PCIe fetches and sustained frame drops.
/// Without proof that 900 beats upstream's 2300, stay aligned with upstream.
pub fn tex_park_less_mb_for(_vram_bytes: u64, framegen: FrameGen) -> Option<&'static str> {
    match framegen {
        FrameGen::Off => None,
        FrameGen::Auto | FrameGen::Fsr3 | FrameGen::Dlss | FrameGen::Dlss3x | FrameGen::Dlss4x => {
            Some("2300")
        }
    }
}
/// Write shader-modified textures that the title's CPU code reads back (ocean height/displacement maps, etc.)
/// into title memory (`VICTORY_TEXTURE_BACK`).
///
/// **Must stay on**: ocean buoyancy samples 256x256 height/displacement maps written by compute passes on PC
/// and read on CPU. Disabling this causes sinking boats, collapsed water, and broken swimming (upstream rw1).
/// Defaults to on in the engine; we pass `1` explicitly to guard against accidental regressions.
pub const TEXTURE_BACK: &str = "VICTORY_TEXTURE_BACK";
/// System RAM threshold (GB) before enabling `VICTORY_CARD_ALL`.
///
/// Adds a system-RAM side for rejected copies alongside on-card copies. Upstream tested on 64 GB RAM;
/// many users have 16 GB and hit `0xc000012d` / `0x8007000E`, so gate by RAM.
pub const CARD_ALL_RAM_GB: u32 = 24;
/// Adds a system-RAM backing copy for rejected GPU copies (`VICTORY_CARD_ALL`).
pub const CARD_ALL: &str = "VICTORY_CARD_ALL";

/// Upstream v2026.11.30.02 benchmark group set only in `play`'s SETTINGS table.
///
/// Both launch paths share HLE/GPU layers but not defaults: `play` uses SETTINGS, `run` uses env vars.
/// Since our launcher uses `run` when FG is off, we inject these explicitly (upstream measured
/// 15.7 fps -> 17.4-18.4, 1% lows 8.8-10 -> 12.7-15.7 on route2, DLAA).
///
/// `play` clears `VICTORY_*` before applying its table so duplicates are harmless; `run` applies them directly.
/// Excludes `VICTORY_CARD_ALL` (see [`CARD_ALL_RAM_GB`]) and `VICTORY_UNIFIED_BACK`
/// (reverted upstream in .30.02 due to stretched face/hair vertices).
pub const BENCH_GROUP: &[(&str, &str)] = &[
    ("VICTORY_LAZY_COMPARE_MB", "64"),
    ("VICTORY_LAZY_NARROW", "1"),
    // Leave UAV_FOLD off: Darner upstream measured command-list close failures (0x80070057, #4081) after minutes of play.
    ("VICTORY_WAIT_SHARE", "1"),
    ("VICTORY_QUIET_WAITS", "1"),
    ("VICTORY_TABLE_SAME", "1"),
    ("VICTORY_TEXTURE_SOFT_MB", "3000"),
    ("VICTORY_CARD_CPU_FILE", "1"),
];

/// Remaining entries from Darner's `play` `SETTINGS` table outside [`BENCH_GROUP`] (kept in sync for `run`).
pub const PLAY_REST: &[(&str, &str)] = &[
    // Core Darner parallel submission & relay pipeline (play.rs SETTINGS; synced to `run`).
    ("VICTORY_THIN", "1"),
    ("VICTORY_JOIN_PARTS", "8"),
    ("VICTORY_RELAY", "2"),
    ("VICTORY_RELAY_COPY", "1"),
    ("VICTORY_WIDE_BACK", "1"),
    ("VICTORY_CARD_REHASH_RUNS", "1"),
    ("VICTORY_JOIN_COPIES", "1"),
    ("VICTORY_CARD_STEPS", "2"),
    ("VICTORY_CARD_BUFFERS_MIN_KB", "64"),
    ("VICTORY_INDIRECT_WINDOW", "1"),
    ("VICTORY_INDIRECT_BATCH", "2"),
    ("VICTORY_UPLOAD_AHEAD", "1"),
    ("VICTORY_SHOW_AFTER", "1"),
    ("VICTORY_MAP_THREADS", "1"),
    ("VICTORY_TEXTURE_NO_WAIT", "1"),
    // Park textures in system RAM (prevents 8 GB whiteout) + keep old texture until new slot is ready (kills flicker).
    ("VICTORY_TEX_PARK", "1"),
    ("VICTORY_KEEP_SHOWN", "2"),
    // Submission-aware textures: batch texture passes within 8 ms and wake helpers at submit start.
    ("VICTORY_TEXSPK_PASS_MS", "8"),
    ("VICTORY_PASSES_HOT", "1"),
    ("VICTORY_HELPER_PRIORITY", "1"),
    // Keep shader-written large write-combined copies on card (no face/hair stretching in this group).
    ("VICTORY_WC_NO_BACK", "1"),
    ("VICTORY_WC_NO_BACK_MIN_KB", "1024"),
    ("VICTORY_SOFT_VIEWS", "copies"),
    // Texture pool: skip 4 KiB pool for small textures (stops tree pop-in) and disable on-demand mip flicker.
    ("VICTORY_TEXTURE_POOL", "1"),
    ("VICTORY_RIPE_BLOCKS", "0"),
    ("VICTORY_TEXTURE_CATCHUP", "1"),
    ("VICTORY_TEXTURE_STAGE_MS", "24"),
    ("VICTORY_LEVELS_ON_DEMAND", "0"),
    // Upload textures before present and flip new slots after prior submissions finish (fixes frame-order flicker).
    ("VICTORY_PRELUDE_UPLOADS", "1"),
    ("VICTORY_SHOW_NEW_LATER", "1"),
    ("VICTORY_POOL_SMALL", "0"),
    // Descriptor heap synchronization: reread, in-place, fine-grained, and submit-time guards.
    ("VICTORY_TABLED_REREAD", "1"),
    ("VICTORY_QUEUE_HOST_TEXTURES", "0"),
    ("VICTORY_HEAP_SYNC_FIRST", "1"),
    ("VICTORY_SYNC_IN_PLACE", "1"),
    ("VICTORY_SPANS_QUICK", "1"),
    ("VICTORY_SYNC_FINE", "1"),
    ("VICTORY_HEAP_SYNC_AT_SUBMIT", "1"),
    // Scrub NaN / Inf in output color to 0 so black spots do not spread through blur/temporal upscalers.
    ("VICTORY_NAN_SCRUB", "1"),
    // Preserve console early depth testing in pixel shaders.
    ("VICTORY_EARLY_DEPTH", "1"),
    // Skip face-relocation and heat-haze passes by default (upstream values).
    ("VICTORY_LEAVE_OUT", "02384a60fda6f2d0,731a39171b568298"),
    // Memory stack: slot eviction, budget packing, and allocator trimming (post-2026-11-28 upstream defaults).
    ("VICTORY_SLOT_EVICT", "1"),
    ("VICTORY_SAMPLED_EVICT", "0"),
    ("VICTORY_ALLOCATOR_TRIM", "1"),
    ("VICTORY_BUDGET_PACK", "1"),
    // Upstream Darner v2026.12.02.01 zero-recompile perf set (saves ~2.3 GB shared VRAM, +15% native FPS).
    // Note: keep `VICTORY_ALIAS_SHARE=1` off by default -- triggers 0x887A0001 DXGI_ERROR_INVALID_CALL
    // on Win11 23H2 (D3D12 1.602).
    ("VICTORY_PAGE_BUFFERS", "3"),
    ("VICTORY_ASK_JOIN_COST", "1"),
    // `VICTORY_HEAP_TWIN` is omitted here: see `HEAP_TWIN`. Only helps when GPU upload heaps exist.
    ("VICTORY_CBV_ALIGN", "1"),
    ("VICTORY_WRITE_SITES", "auto"),
    ("VICTORY_TITLE_AFFINITY", "free"),
    // Align with upstream v2026.12.02.02 `play::SETTINGS` so `run` and precompile share identical shader keys.
    ("VICTORY_NONCOHERENT_NO_BACK", "1"),
    ("VICTORY_EXACT64", "71883e40620a567a+7168dd781ca7efb9"),
    ("VICTORY_DLSS_WINDOW_HOLD", "1"),
];

/// Whether this PC should enable `VICTORY_CARD_ALL` (see [`CARD_ALL_RAM_GB`]).
pub fn card_all_for(ram_gb: u32) -> bool {
    ram_gb >= CARD_ALL_RAM_GB
}

/// Indoor air-scatter ceiling (`VICTORY_AMBIENT_AIR`).
pub const AMBIENT_AIR: &str = "VICTORY_AMBIENT_AIR";
/// Use the title's own camera (`title`): near plane, FOV, and rotation from resolve constant buffers.
pub const AMBIENT_CAMERA: &str = "VICTORY_AMBIENT_CAMERA";
/// Use the title's own normals (`title`): smooth normals instead of depth cross products.
pub const AMBIENT_NORMALS: &str = "VICTORY_AMBIENT_NORMALS";

/// Warmup time budget (seconds). Engine saves progress and exits at the deadline; without it,
/// `victory warm` runs all 60,671 pipelines (~26 hours at 12.5 s each across 8 workers).
pub const WARM_SECONDS: &str = "VICTORY_WARM_SECONDS";

/// Default per-run warmup budget (seconds): 5 minutes. `victory warm --used` resumes from checkpoint.
pub const WARM_SECONDS_DEFAULT: &str = "300";

/// Budget (seconds) when clicking "Warm Now": 1 hour so a user-requested warmup finishes in one go.
pub const WARM_SECONDS_LONG: &str = "3600";

/// Records which pipelines were actually used during a session into the cache pipeline ledger
/// so `warm --used` does not have to compile all 60,671 pipelines.
pub const PIPELINE_BOOK: &str = "VICTORY_PIPELINE_BOOK";

/// Max wait for missing pipelines on fullscreen passes (engine default 10 s freezes settings menus).
pub const SCREEN_WAIT_MS: &str = "VICTORY_SCREEN_WAIT_MS";

/// Per-frame max wait for missing pipelines (engine default 500 ms drops FPS to 2-3).
pub const PIPELINE_WAIT_MS: &str = "VICTORY_PIPELINE_WAIT_MS";

/// Whether pipeline compiler threads run at lowest priority (`0` restores normal priority).
pub const PIPELINE_LOWEST: &str = "VICTORY_PIPELINE_LOWEST";
/// Mouse & keyboard support (engine v2026.11.28.03+): set `1` to load `VICTORY_MNK_BINDINGS`.
pub const MNK: &str = "VICTORY_MNK";
/// Path to the mouse/keyboard bindings file (`bindings.ini`).
pub const MNK_BINDINGS: &str = "VICTORY_MNK_BINDINGS";
// `VICTORY_MOUSE_CAPTURE` / `VICTORY_MOUSE_WARP` are intentionally omitted: the engine's `mnk`
// module already locks and warps the cursor itself, so enabling both causes the camera to snap back.
/// Directory containing Streamline's `sl.interposer.dll` (`VICTORY_STREAMLINE_DIR`).
pub const STREAMLINE_DIR: &str = "VICTORY_STREAMLINE_DIR";
/// Directory containing AMD FidelityFX FSR 3 frame-gen DLLs (`VICTORY_FIDELITYFX_DIR`).
pub const FIDELITYFX_DIR: &str = "VICTORY_FIDELITYFX_DIR";
/// Serial translation. Engine defaults to `VICTORY_THIN=1` (records calls for parallel worker threads).
/// Setting `0` translates sequentially on the title thread to fix hair/bone glitches at the cost of FPS.
pub const THIN: &str = "VICTORY_THIN";
/// Eager texture copy. Engine defaults to `1` (copy on first use). Setting `0` copies at creation
/// to fix rainbow noise on character faces, at the cost of FPS and VRAM.
pub const LAZY_TEXTURES: &str = "VICTORY_LAZY_TEXTURES";
/// Percentage of VRAM assigned to the texture budget (`victory-gpu` texture queue).
pub const TEXTURE_ROOM: &str = "VICTORY_TEXTURE_ROOM_PERCENT";
/// Priority residency for sampled textures (marks sampled textures in VRAM and reads back periodically). See [`EngineFeatures`].
pub const SAMPLED_MARKS: &str = "VICTORY_SAMPLED_MARKS";
/// Graphics heap twin (`VICTORY_HEAP_TWIN=1`, upstream experimental, off by default).
///
/// Mirrors the title's graphics heap in VRAM via kernel write-watch so the GPU reads the VRAM copy
/// and the CPU only uploads modified 4 KiB pages before submit. Author measured 71 ms -> 59 ms/frame
/// on RTX 5080 / i9-13900K (vs ~87,000 write faults per 10 s without it).
///
/// **Pitfall**: requires a GPU upload heap (**Windows 11 24H2 build 26100+ AND Resizable BAR enabled**).
/// If either is missing, the twin buffer is skipped but the private write-watch heap (~185 MB) is
/// already active -- zero benefit and full fault overhead.
///
/// Defaults to off; [`heap_twin_ok`] checks capability, and users can still toggle it under Advanced.
pub const HEAP_TWIN: &str = "VICTORY_HEAP_TWIN";

/// Whether this PC qualifies for [`HEAP_TWIN`]: Windows build >= 26100 (24H2) **and** a real GPU upload heap.
///
/// `heap` comes from [`crate::host::gpu_upload_heap_supported`]: only `Ok(true)` counts.
/// Checking Windows build alone misses 24H2 systems with ReBAR disabled in BIOS or unsupported GPUs.
pub fn heap_twin_ok(windows_build: Option<u32>, heap: Result<bool, String>) -> bool {
    windows_build.is_some_and(|b| b >= WIN_11_24H2_BUILD) && heap.as_ref().is_ok_and(|&ok| ok)
}

/// Windows 11 24H2: minimum build for GPU upload heaps (matches engine `resource::SHARE_FROM_BUILD`).
pub const WIN_11_24H2_BUILD: u32 = 26_100;

/// Per-frame texture upload time budget (ms). New base defaults to 24; old base 16 (faster on 8 GB).
pub const TEXTURE_STAGE_MS: &str = "VICTORY_TEXTURE_STAGE_MS";
/// Texture catch-up copy: on in new base, off in old base (faster on 8 GB).
pub const TEXTURE_CATCHUP: &str = "VICTORY_TEXTURE_CATCHUP";
/// Composite sharpening (Darner native NIS, 0.0-1.0). 0 = off.
pub const SHARPEN: &str = "VICTORY_SHARPEN";
/// Darner texture detail tier (`DARNER_TEXTURE_QUALITY`, mapped from `VICTORY_`). No shader recompile.
pub const TEXTURE_DETAIL: &str = "VICTORY_TEXTURE_QUALITY";
/// Darner transient render-target aliasing (`DARNER_ALIAS_TARGETS=2` strict mode). No recompile; off by default.
pub const ALIAS_TARGETS: &str = "VICTORY_ALIAS_TARGETS";
/// Skip unused `XboxBvhBuilder` builds/copies/checks when RT is off (`DARNER_BVH_STUB=1`, Foxhound PR #418).
/// No shader recompile; auto-disabled when RT is on; on by default.
pub const BVH_STUB: &str = "VICTORY_BVH_STUB";
/// Force ray traversal to miss when RT is off (`DARNER_BVH_MISS=1`, aligned with Darner `play::SETTINGS`).
/// Required alongside `BVH_STUB=1` so RT shaders on AMD / `run` do not spin on an empty BVH.
pub const BVH_MISS: &str = "DARNER_BVH_MISS";
/// Mirror `warm --used` into `host-pipelines.bin` (avoids repeated AMD driver cache eviction recompiles).
pub const WARM_SHARED: &str = "DARNER_WARM_SHARED";
/// Darner Series X native 1440p render path (otherwise Series X defaults to 4K internal).
pub const NATIVE_1440P: &str = "VICTORY_NATIVE_1440P";
/// Darner Series X 1080p internal render path (reduces GPU load when DLSS is off).
pub const RENDER_1080P: &str = "VICTORY_RENDER_1080P";
/// Frame-interval cap (microseconds) so both `run` and `play` honor 30/60 FPS caps.
pub const FRAME_INTERVAL_US: &str = "VICTORY_FRAME_INTERVAL_US";
/// Darner input device hint (`DARNER_CONTROLS`: auto / keyboard / gamepad / dualsense).
pub const CONTROLS: &str = "VICTORY_CONTROLS";
/// Darner vehicle camera auto-center (`DARNER_VEHICLE_AUTO_CENTER=1`).
pub const VEHICLE_AUTO_CENTER: &str = "VICTORY_VEHICLE_AUTO_CENTER";
/// Darner keyboard cursor speed in menus/map (`DARNER_KEY_STICK_MENU`: 0.25 / 0.5 / 0.75 / 1).
pub const KEY_STICK_MENU: &str = "VICTORY_KEY_STICK_MENU";
/// Switch to English IME on game launch (`DARNER_IME_ENGLISH=1`, prevents Chinese candidate popups).
pub const IME_ENGLISH: &str = "VICTORY_IME_ENGLISH";
/// Low commit-memory auto-flush safety valve (`DARNER_AUTO_FLUSH`, on by default, write `0` to disable).
pub const AUTO_FLUSH: &str = "VICTORY_AUTO_FLUSH";
/// Every variable an option may set (the preset's own are in `Preset::overrides`); the tests
/// check them against VIctory's sources.
#[cfg(test)]
pub const ENV_NAMES: [&str; 31] = [
    DISPLAY_MODE,
    FULLSCREEN,
    LOG,
    FPS_LINE,
    FSR_FRAMEGEN,
    ASYNC_SUBMIT,
    RELAY,
    DLSS,
    DLSS_MODE,
    FRAMEGEN,
    FRAMEGEN_X,
    STREAMLINE_DIR,
    THIN,
    LAZY_TEXTURES,
    SAMPLED_MARKS,
    TEXTURE_STAGE_MS,
    TEXTURE_CATCHUP,
    ICON,
    SHARPEN,
    TEXTURE_DETAIL,
    ALIAS_TARGETS,
    BVH_STUB,
    BVH_MISS,
    NATIVE_1440P,
    RENDER_1080P,
    FRAME_INTERVAL_US,
    CONTROLS,
    VEHICLE_AUTO_CENTER,
    KEY_STICK_MENU,
    IME_ENGLISH,
    AUTO_FLUSH,
];

/// VIctory accepts a display size inside these bounds and falls back to 4K outside them.
const WIDTH_RANGE: (u32, u32) = (640, 7680);
const HEIGHT_RANGE: (u32, u32) = (360, 4320);

/// The "8 GB card" preset: VIctory's own reserves on the card cut down so that the card stays
/// under the budget Windows gives the game. With the Windows + NVIDIA profile (1536 MB of draw-data
/// windows, 1536 MB of buffer copies, sized for 12 to 16 GB cards) an RTX 5060 8 GB stood at
/// 8,010 MB in use against a 6,823 MB budget: Windows moved the rest into the PC's memory (6,096 MB
/// of shared memory in use, 1,970 MB of RAM left free) and the texture queue was refused for good.
/// The windows and buffer values are the ones measured on that card at a 5.8 fps median in the
/// world (2026-11-26, Series X, 1080p display mode, Neptune base; Vice-Tay reads no list pool variable).
/// `VICTORY_TEXTURE_MAX_SIZE=1024` keeps the levels of the title's textures over 1024 texels off the
/// card (`victory-gpu` `tiles::max_size`; three quarters of a texture for each level cut), so the
/// texture queue has room for every texture instead of being refused. It works through the
/// `VICTORY_LEVELS_ON_DEMAND=1` of the Neptune profile (Vice-Tay's tuned set does not set it, and
/// it no longer reads `VICTORY_TEXTURE_MAX_SIZE`: see `UNREAD_BY_VICE_TAY` in the tests).
pub const LOW_VRAM: &[(&str, &str)] = &[
    ("VICTORY_CARD_WINDOWS_MB", "512"),
    ("VICTORY_CARD_BUFFERS_MB", "512"),
    ("VICTORY_TEXTURE_ROOM_PERCENT", "85"),
];

/// The "12 GB card" preset: Fast's speed with headroom. The profile's reserves (1536 MB of windows
/// and of buffer copies) were sized on 12 to 16 GB cards and measured on a 16 GB one; here they
/// are 1024 MB each, so the texture queue keeps room on a 12 GB card. Not measured on a 12 GB
/// card yet. (`VICTORY_TEXTURE_MAX_SIZE` is no longer written because this engine never reads it.)
pub const MID_VRAM: &[(&str, &str)] = &[
    ("VICTORY_CARD_WINDOWS_MB", "1024"),
    ("VICTORY_CARD_BUFFERS_MB", "1024"),
    ("VICTORY_TEXTURE_ROOM_PERCENT", "80"),
];

/// Four tiers used by "Auto (by GPU)".
///
/// Only sets **texture budget**: on-card buffers and direct-mapped windows are left to the engine
/// (`shadow.rs`: <=12 GiB 16/512 MiB, 16 GB 4/2048, >=20 GiB 1/8192; window default 0 = unmapped).
/// Forcing a 512 MB window wasted VRAM on 8 GB cards with 4x frame gen (7217 MB used, 551 MB free).
pub const SAFE_6GB: &[(&str, &str)] = &[("VICTORY_TEXTURE_ROOM_PERCENT", "50")];

/// 8 GB tier: with Darner `TEX_PARK=1`, keep the engine's 80% budget (overflow textures park in system RAM).
pub const SAFE_8GB: &[(&str, &str)] = &[("VICTORY_TEXTURE_ROOM_PERCENT", "80")];

/// 10-12 GB tier: 80% texture budget.
///
/// 90% crept up to 12 GB on a 4070 Ti 12 GB and triggered device removal after ~3 minutes;
/// 80% leaves 2.4 GB for render targets, card buffers, and texture copies.
pub const SAFE_12GB: &[(&str, &str)] = &[("VICTORY_TEXTURE_ROOM_PERCENT", "80")];

/// 16 GB+: open up to 92%.
pub const SAFE_16GB: &[(&str, &str)] = &[("VICTORY_TEXTURE_ROOM_PERCENT", "92")];

/// (From Neptune base tuning) 8 GB tier that keeps **full texture sharpness** unlike `LOW_VRAM`.
///
/// Measured on i5-12490F + RTX 3070 8 GB / 16 GB (2026-11-27/28):
/// - The issue on 8 GB was oversized reserves (1536 + 1536), not texture resolution.
/// - 640 buffers + 512 window + 512 targets + 92% texture budget fit without eviction.
/// - `PIPELINE_WAIT_MS` 2500 -> 100 stabilized frames (9 -> 10 fps).
/// - `BAKE_TEXTURES_MS` 2000 was too short and caused black heads / noisy hands.
pub const TUNED_8GB: &[(&str, &str)] = &[
    ("VICTORY_CARD_WINDOWS_MB", "512"),
    ("VICTORY_CARD_BUFFERS_MB", "640"),
    ("VICTORY_CARD_ROOM_FOR_TARGETS_MB", "512"),
    ("VICTORY_TEXTURE_ROOM_PERCENT", "92"),
    ("VICTORY_CARD_BUFFERS_MIN_KB", "64"),
    // F16_NEAREST and NAN_GUARD removed: caused a solid black screen on RTX 3070 (3495 draws).
    ("VICTORY_D3D12_BACKGROUND", "1"),
    ("VICTORY_PIPELINE_WAIT_MS", "100"),
    ("VICTORY_BAKE_TEXTURES_MS", "10000"),
    ("VICTORY_EARLY_TEXTURES_MS", "40"),
];

/// Upscaler engine selection (two-way synced with `upscaler` in larp `settings.ini`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpscalerKind {
    /// Auto: DLSS on NVIDIA, AMD FSR 3.1/4 on AMD / Intel.
    #[default]
    Auto,
    /// NVIDIA DLSS upscaling (NVIDIA GPUs only).
    Dlss,
    /// AMD FSR upscaling (FSR 3.1 / RX 9000 FSR 4, works on all GPUs).
    Fsr,
    /// Intel XeSS 2.0 upscaling (XMX / DP4a, works on Intel Arc / AMD / NVIDIA).
    Xess,
    /// Disable external upscaling (native game render).
    Off,
}

impl UpscalerKind {
    pub const ALL: [UpscalerKind; 5] = [
        UpscalerKind::Auto,
        UpscalerKind::Dlss,
        UpscalerKind::Fsr,
        UpscalerKind::Xess,
        UpscalerKind::Off,
    ];

    pub fn label(self) -> &'static str {
        match self {
            UpscalerKind::Auto => "Auto (by GPU)",
            UpscalerKind::Dlss => "NVIDIA DLSS",
            UpscalerKind::Fsr => "AMD FSR (3.1/4)",
            UpscalerKind::Xess => "Intel XeSS 2.0",
            UpscalerKind::Off => "Off (native)",
        }
    }

    pub fn value(self) -> &'static str {
        match self {
            UpscalerKind::Auto => "auto",
            UpscalerKind::Dlss => "dlss",
            UpscalerKind::Fsr => "fsr",
            UpscalerKind::Xess => "xess",
            UpscalerKind::Off => "off",
        }
    }
}

/// DLSS / FSR quality presets, matching F1's `DARNER_MENU_DLSS` (6 choices).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DlssMode {
    /// No upscaling; internal render = output (`DARNER_MENU_DLSS=off`).
    Off,
    /// DLAA: native resolution + anti-aliasing (`dlaa`).
    Dlaa,
    /// Quality: 67% internal scale (`quality`). Sharpest upscaled tier; default.
    #[default]
    Quality,
    /// Balanced: 58% internal scale (`balanced`).
    Balanced,
    /// Performance: 50% internal scale (`performance`).
    Performance,
    /// Ultra Performance: 33% internal scale (`ultraperformance`).
    UltraPerformance,
}

impl DlssMode {
    pub const ALL: [DlssMode; 6] = [
        DlssMode::Off,
        DlssMode::Dlaa,
        DlssMode::Quality,
        DlssMode::Balanced,
        DlssMode::Performance,
        DlssMode::UltraPerformance,
    ];

    /// Engine value for `DARNER_MENU_DLSS` / `VICTORY_DLSS_MODE`.
    pub fn value(self) -> &'static str {
        match self {
            DlssMode::Off => "off",
            DlssMode::Dlaa => "dlaa",
            DlssMode::Quality => "quality",
            DlssMode::Balanced => "balanced",
            DlssMode::Performance => "performance",
            DlssMode::UltraPerformance => "ultraperformance",
        }
    }

    /// UI label with internal render scale.
    pub fn label(self) -> &'static str {
        match self {
            DlssMode::Off => "Off (native render)",
            DlssMode::Dlaa => "DLAA - Native 100% (exp.)",
            DlssMode::Quality => "Quality - 67% internal",
            DlssMode::Balanced => "Balanced - 58% internal",
            DlssMode::Performance => "Performance - 50% internal",
            DlssMode::UltraPerformance => "Ultra Perf - 33% internal",
        }
    }

    /// Whether upscaling/DLSS AA is enabled (only `Off` returns false).
    pub fn is_on(self) -> bool {
        self != DlssMode::Off
    }

    /// Migrate legacy boolean settings (`dlss_super`, `quality`, `dlaa`) to `DlssMode`.
    pub fn from_legacy(super_on: bool, quality: bool, dlaa: bool) -> Self {
        if dlaa {
            DlssMode::Dlaa
        } else if !super_on {
            DlssMode::Off
        } else if quality {
            DlssMode::Quality
        } else {
            DlssMode::Performance
        }
    }
}

/// Default missing legacy `dlss_mode_quality` to `true` (Quality looks noticeably cleaner).
fn default_true() -> bool {
    true
}

/// NVIDIA Reflex Low Latency (`DARNER_REFLEX`).
///
/// `apps/darner/src/play.rs` reads three values: `""`/`off`, `on`, and `boost`.
/// Works even when frame generation is turned off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReflexMode {
    /// Off (`""`).
    #[default]
    Off,
    /// On (`on`): lowers latency without affecting frame rate.
    On,
    /// Boost (`boost`): keeps GPU clocks higher with slight extra GPU usage.
    Boost,
}

impl ReflexMode {
    pub const ALL: [ReflexMode; 3] = [ReflexMode::Off, ReflexMode::On, ReflexMode::Boost];

    /// Engine value for `DARNER_REFLEX`.
    pub fn value(self) -> &'static str {
        match self {
            ReflexMode::Off => "",
            ReflexMode::On => "on",
            ReflexMode::Boost => "boost",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ReflexMode::Off => "Off",
            ReflexMode::On => "On (lower latency)",
            ReflexMode::Boost => "Boost (higher clocks)",
        }
    }

    /// Parse from F1 ini value; unrecognized values fall back to `Off`.
    pub fn from_value(v: &str) -> Self {
        match v.trim() {
            "on" => ReflexMode::On,
            "boost" => ReflexMode::Boost,
            _ => ReflexMode::Off,
        }
    }
}

/// Texture LOD Bias (`DARNER_MIP_BIAS`): extra LOD offset applied to game-created samplers.
///
/// Engine clamps arbitrary floats in `-16.0..=+16.0`; the F1 menu exposes 20 steps:
/// 3 special modes plus 17 fixed steps from -3.00 to +1.00 in 0.25 increments.
/// Negative = sharper (may shimmer); positive = softer (may blur).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MipBias {
    /// Off: keep the game's own bias (`""`).
    #[default]
    Off,
    /// Auto (`auto`): log2(render/display) - 1 with DLSS on, else 0 (NVIDIA recommendation).
    Auto,
    /// Auto-Soft (`auto-soft`): log2(render/display) with DLSS on (one step softer).
    AutoSoft,
    /// Fixed offset in 0.25 steps from `-3.00` to `+1.00`.
    Offset(MipBiasStep),
}

/// The 17 fixed steps for [`MipBias::Offset`] (-3.00 to +1.00, step 0.25).
/// Kept as a closed enum so serde/Eq work cleanly and UI cannot emit unsupported values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MipBiasStep {
    #[default]
    #[serde(rename = "m3_00")]
    M3_00,
    #[serde(rename = "m2_75")]
    M2_75,
    #[serde(rename = "m2_50")]
    M2_50,
    #[serde(rename = "m2_25")]
    M2_25,
    #[serde(rename = "m2_00")]
    M2_00,
    #[serde(rename = "m1_75")]
    M1_75,
    #[serde(rename = "m1_50")]
    M1_50,
    #[serde(rename = "m1_25")]
    M1_25,
    #[serde(rename = "m1_00")]
    M1_00,
    #[serde(rename = "m0_75")]
    M0_75,
    #[serde(rename = "m0_50")]
    M0_50,
    #[serde(rename = "m0_25")]
    M0_25,
    #[serde(rename = "0")]
    Zero,
    #[serde(rename = "p0_25")]
    P0_25,
    #[serde(rename = "p0_50")]
    P0_50,
    #[serde(rename = "p0_75")]
    P0_75,
    #[serde(rename = "p1_00")]
    P1_00,
}

impl MipBiasStep {
    pub const ALL: [MipBiasStep; 17] = [
        MipBiasStep::M3_00,
        MipBiasStep::M2_75,
        MipBiasStep::M2_50,
        MipBiasStep::M2_25,
        MipBiasStep::M2_00,
        MipBiasStep::M1_75,
        MipBiasStep::M1_50,
        MipBiasStep::M1_25,
        MipBiasStep::M1_00,
        MipBiasStep::M0_75,
        MipBiasStep::M0_50,
        MipBiasStep::M0_25,
        MipBiasStep::Zero,
        MipBiasStep::P0_25,
        MipBiasStep::P0_50,
        MipBiasStep::P0_75,
        MipBiasStep::P1_00,
    ];

    /// Engine value for `DARNER_MIP_BIAS` (`-3`, `-2.75` ... `1`, matching the F1 menu verbatim).
    pub fn value(self) -> &'static str {
        match self {
            MipBiasStep::M3_00 => "-3",
            MipBiasStep::M2_75 => "-2.75",
            MipBiasStep::M2_50 => "-2.5",
            MipBiasStep::M2_25 => "-2.25",
            MipBiasStep::M2_00 => "-2",
            MipBiasStep::M1_75 => "-1.75",
            MipBiasStep::M1_50 => "-1.5",
            MipBiasStep::M1_25 => "-1.25",
            MipBiasStep::M1_00 => "-1",
            MipBiasStep::M0_75 => "-0.75",
            MipBiasStep::M0_50 => "-0.5",
            MipBiasStep::M0_25 => "-0.25",
            MipBiasStep::Zero => "0",
            MipBiasStep::P0_25 => "0.25",
            MipBiasStep::P0_50 => "0.5",
            MipBiasStep::P0_75 => "0.75",
            MipBiasStep::P1_00 => "1",
        }
    }

    /// UI label formatted with sign and two decimal places.
    pub fn label(self) -> &'static str {
        match self {
            MipBiasStep::M3_00 => "-3.00",
            MipBiasStep::M2_75 => "-2.75",
            MipBiasStep::M2_50 => "-2.50",
            MipBiasStep::M2_25 => "-2.25",
            MipBiasStep::M2_00 => "-2.00",
            MipBiasStep::M1_75 => "-1.75",
            MipBiasStep::M1_50 => "-1.50",
            MipBiasStep::M1_25 => "-1.25",
            MipBiasStep::M1_00 => "-1.00",
            MipBiasStep::M0_75 => "-0.75",
            MipBiasStep::M0_50 => "-0.50",
            MipBiasStep::M0_25 => "-0.25",
            MipBiasStep::Zero => "0.00",
            MipBiasStep::P0_25 => "+0.25",
            MipBiasStep::P0_50 => "+0.50",
            MipBiasStep::P0_75 => "+0.75",
            MipBiasStep::P1_00 => "+1.00",
        }
    }

    /// Parse from engine string (returns `None` if unrecognized).
    pub fn from_value(v: &str) -> Option<Self> {
        let v = v.trim();
        if v.is_empty() {
            return None;
        }
        // Engine writes compact form (`-3`, `-2.75`, `0`, `1`); also accept leading `+` like `+1.00`.
        let parsed: f32 = v.strip_prefix('+').unwrap_or(v).parse().ok()?;
        if !parsed.is_finite() {
            return None;
        }
        MipBiasStep::ALL
            .into_iter()
            .find(|s| {
                let want: f32 = s.value().parse().unwrap_or(f32::NAN);
                (want - parsed).abs() < 0.001
            })
    }
}

impl MipBias {
    pub const ALL: [MipBias; 3] = [MipBias::Off, MipBias::Auto, MipBias::AutoSoft];

    /// Engine value for `DARNER_MIP_BIAS`.
    pub fn value(self) -> &'static str {
        match self {
            MipBias::Off => "",
            MipBias::Auto => "auto",
            MipBias::AutoSoft => "auto-soft",
            MipBias::Offset(step) => step.value(),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            MipBias::Off => "Off (game default bias)",
            MipBias::Auto => "Auto - DLSS recommended",
            MipBias::AutoSoft => "Auto-Soft - one step softer",
            MipBias::Offset(step) => step.label(),
        }
    }

    /// Whether this is one of the automatic modes.
    pub fn is_auto(self) -> bool {
        matches!(self, MipBias::Auto | MipBias::AutoSoft)
    }

    pub fn from_value(v: &str) -> Self {
        match v.trim() {
            "" => MipBias::Off,
            v if v.eq_ignore_ascii_case("auto") => MipBias::Auto,
            v if v.eq_ignore_ascii_case("auto-soft") => MipBias::AutoSoft,
            v => MipBiasStep::from_value(v).map_or(MipBias::Off, MipBias::Offset),
        }
    }
}

/// Overlay menu language (`DARNER_MENU_LANGUAGE`): `auto` follows OS, others are locale tags.
/// Only lists locales actually shipped by `darner_core::i18n` (`en` and `zh-CN`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiLanguage {
    /// Follow OS language (`auto`).
    #[default]
    Auto,
    /// Simplified Chinese (`zh-CN`).
    ZhCn,
    /// English (`en`).
    En,
}

impl UiLanguage {
    pub const ALL: [UiLanguage; 3] = [UiLanguage::Auto, UiLanguage::ZhCn, UiLanguage::En];

    /// Engine value for `DARNER_MENU_LANGUAGE`.
    pub fn value(self) -> &'static str {
        match self {
            UiLanguage::Auto => "auto",
            UiLanguage::ZhCn => "zh-CN",
            UiLanguage::En => "en",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            UiLanguage::Auto => "Follow System",
            UiLanguage::ZhCn => "Simplified Chinese (zh-CN)",
            UiLanguage::En => "English",
        }
    }

    pub fn from_value(v: &str) -> Self {
        let v = v.trim();
        if v.eq_ignore_ascii_case("zh-CN") || v.eq_ignore_ascii_case("zh_cn") || v == "zh" {
            UiLanguage::ZhCn
        } else if v.eq_ignore_ascii_case("en") {
            UiLanguage::En
        } else {
            UiLanguage::Auto
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Preset {
    /// Automatic VRAM-based tier (default): 6 / 8 / 12 / 16 GB+.
    #[default]
    Auto,
    Fast,
    Quality,
    /// For cards with 8 GB of video memory or less.
    LowVram,
    /// For cards with 12 GB of video memory.
    MidVram,
    /// (Neptune tuned) 8 GB VRAM + quality fixes without cutting texture sharpness.
    Tuned,
    /// Resolved tiers for `Auto`.
    Safe6,
    Safe8,
    Safe12,
    Safe16,
}

impl Preset {
    /// Presets shown in the UI: Auto / Fast / Quality / Tuned. Legacy `LowVram` / `MidVram`
    /// remain deserializable for older configs but are no longer shown by default.
    pub const CHOICES: [Preset; 4] = [Preset::Auto, Preset::Fast, Preset::Quality, Preset::Tuned];

    pub const ALL: [Preset; 6] = [
        Preset::Auto,
        Preset::Fast,
        Preset::Quality,
        Preset::Tuned,
        Preset::MidVram,
        Preset::LowVram,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Preset::Auto => "Auto (by GPU)",
            Preset::Fast => "Fast",
            Preset::Quality => "Quality",
            Preset::Tuned => "Tuned - 8 GB",
            Preset::LowVram => "8 GB VRAM",
            Preset::MidVram => "12 GB VRAM",
            Preset::Safe6 => "Auto - 6 GB",
            Preset::Safe8 => "Auto - 8 GB",
            Preset::Safe12 => "Auto - 12 GB",
            Preset::Safe16 => "Auto - 16 GB+",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Preset::Auto => {
                "Auto-selects texture budget by VRAM: <7 GB 50%, 8 GB 80%, 10-12 GB 80%, 16 GB+ 92%. \
                 On-card buffers and direct-mapped windows are left to the engine so upgrading GPUs \
                 requires no manual tuning."
            }
            Preset::Fast => "Highest measured frame rate preset.",
            Preset::Quality => {
                "Prioritizes image quality by re-reading windows and buffers every frame (~7-9 FPS vs ~14-17 FPS on Fast)."
            }
            Preset::Tuned => {
                "Tuned on i5-12490F + RTX 3070 8 GB (Neptune base): 640 MB buffers, 512 MB windows, \
                 92% texture budget without cutting sharpness, plus background shader threads and 100 ms wait."
            }
            Preset::LowVram => {
                "For 8 GB GPUs. Limits textures to 1024 px and trims reserved VRAM to avoid spilling to system RAM. Recommended at 1920x1080."
            }
            Preset::Safe6 => "Auto (<7 GB VRAM): 50% texture budget to prevent overflow.",
            Preset::Safe8 => {
                "Auto (8 GB VRAM): 80% texture budget (overflow textures park in system RAM via TEX_PARK)."
            }
            Preset::Safe12 => "Auto (10-12 GB VRAM): 80% texture budget leaving headroom for targets and frame gen.",
            Preset::Safe16 => "Auto (16 GB+ VRAM): 92% texture budget for full residency.",
            Preset::MidVram => {
                "For 12 GB GPUs. Based on Fast with 1024 MB card reserves and 80% texture budget."
            }
        }
    }

    /// Resolve `Auto` to a concrete tier from VRAM bytes.
    pub fn for_vram(vram_bytes: u64) -> Preset {
        let gb = vram_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
        if gb < 7.0 {
            Preset::Safe6
        } else if gb < 9.5 {
            Preset::Safe8
        } else if gb < 13.5 {
            Preset::Safe12
        } else {
            Preset::Safe16
        }
    }

    /// The variables this preset adds on top of the profile. Fast is the profile itself; Quality
    /// is main's `-Quality` set (`jiangche_core::run::QUALITY`).
    pub fn overrides(self) -> Vec<Pair> {
        match self {
            Preset::Auto => Vec::new(),
            Preset::Fast => Vec::new(),
            Preset::Quality => jiangche_core::run::QUALITY
                .iter()
                .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
                .collect(),
            Preset::Tuned => TUNED_8GB
                .iter()
                .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
                .collect(),
            Preset::LowVram => LOW_VRAM
                .iter()
                .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
                .collect(),
            Preset::Safe6 => SAFE_6GB
                .iter()
                .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
                .collect(),
            Preset::Safe8 => SAFE_8GB
                .iter()
                .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
                .collect(),
            Preset::Safe12 => SAFE_12GB
                .iter()
                .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
                .collect(),
            Preset::Safe16 => SAFE_16GB
                .iter()
                .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
                .collect(),
            Preset::MidVram => MID_VRAM
                .iter()
                .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
                .collect(),
        }
    }
}

/// Default missing legacy fields to `true` (DLSS upscaling gives the largest FPS gain).
fn on_by_default() -> bool {
    true
}

fn default_mouse_sens_pct() -> u16 {
    100
}

fn default_gamma_unset() -> i8 {
    -1
}

fn default_menu_see_pct() -> u8 {
    20
}

/// Frame generation backend (synced with F1 `fg_backend`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FgBackend {
    #[default]
    Auto,
    Streamline,
    Ngx,
}

impl FgBackend {
    pub const ALL: [FgBackend; 3] = [FgBackend::Auto, FgBackend::Streamline, FgBackend::Ngx];

    pub fn label(self) -> &'static str {
        match self {
            FgBackend::Auto => "Auto (Streamline default)",
            FgBackend::Streamline => "Streamline (Darner style)",
            FgBackend::Ngx => "NGX Native",
        }
    }

    pub fn value(self) -> &'static str {
        match self {
            FgBackend::Auto => "",
            FgBackend::Streamline => "streamline",
            FgBackend::Ngx => "ngx",
        }
    }
}

/// Motion blur (synced with F1 `motion_blur`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MotionBlur {
    #[default]
    Default,
    Off,
    On,
}

impl MotionBlur {
    pub const ALL: [MotionBlur; 3] = [MotionBlur::Default, MotionBlur::Off, MotionBlur::On];

    pub fn label(self) -> &'static str {
        match self {
            MotionBlur::Default => "Game Default",
            MotionBlur::Off => "Off",
            MotionBlur::On => "On",
        }
    }

    pub fn value(self) -> &'static str {
        match self {
            MotionBlur::Default => "default",
            MotionBlur::Off => "off",
            MotionBlur::On => "on",
        }
    }
}

/// Sharpening filter (`DARNER_SHARPENER`).
/// Only NIS is exposed: it sharpens edges without amplifying grain. `Cas` stays for deserialization
/// compatibility and normalizes to `Nis`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sharpener {
    #[default]
    Nis,
    /// Legacy deserialization compatibility; normalized to `Nis`.
    Cas,
}

impl Sharpener {
    pub const ALL: [Sharpener; 1] = [Sharpener::Nis];

    /// Normalize legacy `Cas` values to `Nis`.
    pub fn normalized(self) -> Self {
        Sharpener::Nis
    }

    pub fn label(self) -> &'static str {
        match self {
            Sharpener::Nis => "NIS (Edge sharpening)",
            Sharpener::Cas => "CAS (Detail sharpening)",
        }
    }

    pub fn env_value(self) -> &'static str {
        // Always NIS: never emit `cas`.
        ""
    }
}

/// Output size in Series S mode (`DARNER_MENU_S_OUT`): 1080p native / 2K / 4K.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeriesSOut {
    #[default]
    Native1080,
    Out1440,
    Out4k,
}

impl SeriesSOut {
    pub const ALL: [SeriesSOut; 3] = [SeriesSOut::Native1080, SeriesSOut::Out1440, SeriesSOut::Out4k];

    pub fn label(self) -> &'static str {
        match self {
            SeriesSOut::Native1080 => "1080p (native)",
            SeriesSOut::Out1440 => "2K (2560x1440)",
            SeriesSOut::Out4k => "4K (3840x2160)",
        }
    }

    pub fn menu_value(self) -> &'static str {
        match self {
            SeriesSOut::Native1080 => "",
            SeriesSOut::Out1440 => "1440",
            SeriesSOut::Out4k => "4k",
        }
    }
}

/// Composite sharpening to recover edges when internal render scale is below output (`VICTORY_SHARPEN`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sharpen {
    /// Engine default, no sharpening.
    #[default]
    Off,
    /// Subtle sharpening (0.3).
    Soft,
    /// Crisp sharpening (0.7), good for 720p / Performance upscaling.
    Crisp,
    /// Maximum sharpening (1.0), may amplify noise/grain.
    Max,
}

impl Sharpen {
    pub const ALL: [Sharpen; 4] = [Sharpen::Off, Sharpen::Soft, Sharpen::Crisp, Sharpen::Max];

    pub fn label(self) -> &'static str {
        match self {
            Sharpen::Off => "Off",
            Sharpen::Soft => "Soft (0.3)",
            Sharpen::Crisp => "Crisp (0.7)",
            Sharpen::Max => "Strong (1.0)",
        }
    }

    /// Engine value aligned to F1 `upscaler_sharpening` 0.1 steps.
    pub fn value(self) -> f32 {
        match self {
            Sharpen::Off => 0.0,
            Sharpen::Soft => 0.3,
            Sharpen::Crisp => 0.7,
            Sharpen::Max => 1.0,
        }
    }
}

/// Darner texture detail tier (`DARNER_TEXTURE_QUALITY`): does not trigger shader recompile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextureDetail {
    /// Auto (by VRAM): <10 GB uses reduced textures, >=10 GB uses full size.
    #[default]
    Auto,
    /// Full resolution (no downscaling).
    Full,
    /// High (2048+ halved; normalized to Medium for F1 alignment).
    High,
    /// Medium (1 level down).
    Medium,
    /// Half (256+ halved; normalized to Medium for F1 alignment).
    Half,
    /// Low (2 levels down, ideal for <=6 GB VRAM).
    Low,
}

impl TextureDetail {
    pub const ALL: [TextureDetail; 6] = [
        TextureDetail::Auto,
        TextureDetail::Full,
        TextureDetail::High,
        TextureDetail::Medium,
        TextureDetail::Half,
        TextureDetail::Low,
    ];

    /// 4 UI choices matching in-game F1 Texture Detail (Full / -1 / -2).
    pub const UI_CHOICES: [TextureDetail; 4] = [
        TextureDetail::Auto,
        TextureDetail::Full,
        TextureDetail::Medium,
        TextureDetail::Low,
    ];

    /// Normalize legacy `High` / `Half` values to `Medium` (-1 level).
    pub fn normalized(self) -> Self {
        match self {
            TextureDetail::High | TextureDetail::Half => TextureDetail::Medium,
            other => other,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            TextureDetail::Auto => "Auto (by VRAM)",
            TextureDetail::Full => "Full (native size)",
            TextureDetail::High | TextureDetail::Medium | TextureDetail::Half => "-1 Level (8 GB rec.)",
            TextureDetail::Low => "-2 Levels (max saving)",
        }
    }

    /// Resolved env value (`None` = full size, matching F1 `texture_detail`).
    pub fn env_value(self, vram_bytes: u64) -> Option<&'static str> {
        match self {
            TextureDetail::Auto => {
                if vram_bytes > 0 && vram_bytes < 10 * 1024 * 1024 * 1024 {
                    Some("medium")
                } else {
                    None
                }
            }
            TextureDetail::Full => None,
            TextureDetail::High | TextureDetail::Medium | TextureDetail::Half => Some("medium"),
            TextureDetail::Low => Some("low"),
        }
    }

    pub fn resolved_label(self, vram_bytes: u64) -> &'static str {
        match self.env_value(vram_bytes) {
            None => "Full (native - F1: Full)",
            Some("high" | "medium" | "half") => "-1 Level (8 GB rec. - F1: Medium)",
            Some("low") => "-2 Levels (max saving - F1: Low)",
            Some(_) => "Full (native - F1: Full)",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            TextureDetail::Auto => "<10 GB VRAM uses -1 Level to curb VRAM crashes; >=10 GB uses Full resolution.",
            TextureDetail::Full => "Full: keeps streaming textures at full resolution (best for 12 GB+ GPUs).",
            TextureDetail::High | TextureDetail::Medium | TextureDetail::Half => "-1 Level: drops streaming textures 1 mip level (~75% less nearby VRAM), recommended for 8 GB GPUs.",
            TextureDetail::Low => "-2 Levels: drops streaming textures 2 mip levels for <=6 GB GPUs.",
        }
    }
}

/// Texture budget preset (`VICTORY_TEXTURE_ROOM_PERCENT`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextureQuality {
    /// Follow preset (by VRAM).
    #[default]
    Auto,
    /// Save VRAM (70%): safest against OOM on 6 GB or high-FG setups.
    Save,
    /// Balanced (80%).
    Balanced,
    /// High (86%).
    High,
    /// Ultra (92%): best residency on 16 GB+ GPUs.
    Ultra,
}

impl TextureQuality {
    pub const ALL: [TextureQuality; 5] = [
        TextureQuality::Auto,
        TextureQuality::Save,
        TextureQuality::Balanced,
        TextureQuality::High,
        TextureQuality::Ultra,
    ];

    pub fn label(self) -> &'static str {
        match self {
            TextureQuality::Auto => "Auto (by VRAM)",
            TextureQuality::Save => "Save VRAM",
            TextureQuality::Balanced => "Balanced",
            TextureQuality::High => "High",
            TextureQuality::Ultra => "Ultra",
        }
    }

    /// `None` leaves the preset value intact.
    pub fn percent(self) -> Option<&'static str> {
        match self {
            TextureQuality::Auto => None,
            TextureQuality::Save => Some("70"),
            TextureQuality::Balanced => Some("80"),
            TextureQuality::High => Some("86"),
            TextureQuality::Ultra => Some("92"),
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            TextureQuality::Auto => "Follows preset: <7 GB 50%, 8 GB 72-80%, 10-12 GB 80%, 16 GB+ 92%.",
            TextureQuality::Save => "70% budget: safest against OOM, though distant textures may drop first.",
            TextureQuality::Balanced => "80% budget: steady default for 12 GB GPUs; 8 GB may still spill.",
            TextureQuality::High => "86% budget: sharper on 12 GB+; too tight on 8 GB GPUs.",
            TextureQuality::Ultra => "92% budget: fullest texture residency; can saturate 8 GB GPUs with FG.",
        }
    }
}

/// Sampled texture residency priority (marks sampled textures in VRAM and reads back periodically).
/// Measured 15-20 ms/frame overhead on RTX 3070 8 GB and 10.7 ms/frame slower even on RTX 3090 24 GB.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineFeatures {
    /// Auto: off on Darner across all VRAM tiers due to measured readback overhead.
    #[default]
    Auto,
    /// Always on: keeps sampled textures resident longer (higher latency / VRAM cost).
    On,
    /// Always off: skips sampling marks for lowest frame time.
    Off,
}

impl EngineFeatures {
    pub const ALL: [EngineFeatures; 3] = [
        EngineFeatures::Auto,
        EngineFeatures::On,
        EngineFeatures::Off,
    ];

    pub fn label(self) -> &'static str {
        match self {
            EngineFeatures::Auto => "Auto (by VRAM)",
            EngineFeatures::On => "On",
            EngineFeatures::Off => "Off",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            EngineFeatures::Auto => {
                "Disabled automatically on Darner across all tiers: upstream measured ~10.7 ms/frame readback cost even on RTX 3090."
            }
            EngineFeatures::On => {
                "Always on: keeps sampled textures resident longer in dense scenes; causes major FPS drops on 8 GB GPUs."
            }
            EngineFeatures::Off => {
                "Always off: skips sampling marks and uses lighter texture throttling (recommended)."
            }
        }
    }

    /// Whether to enable on this PC (`Auto` stays off across all tiers on Darner).
    pub fn for_vram(self, _vram_bytes: u64) -> bool {
        match self {
            EngineFeatures::On => true,
            EngineFeatures::Off | EngineFeatures::Auto => false,
        }
    }
}

/// Offset field in the title settings object for shadow quality (see `settings_dump`).
/// Series S sets 1, Series X sets 3; setting 3 removes 8-16 px blocky shadow acne on faces.
pub const SHADOW_QUALITY_FIELD: &str = "VICTORY_SETTINGS_SET";

/// Shadow quality controlled inside the title's own settings object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShadowQuality {
    /// Auto by VRAM: High on 12 GB+, Low otherwise.
    #[default]
    Auto,
    /// Low (Series S default): softer, saves VRAM.
    Low,
    /// Medium.
    Medium,
    /// High (Series X default): clean edges, uses more shadow-map VRAM.
    High,
}

impl ShadowQuality {
    pub const ALL: [ShadowQuality; 4] = [
        ShadowQuality::Auto,
        ShadowQuality::Low,
        ShadowQuality::Medium,
        ShadowQuality::High,
    ];

    /// Numeric tier written to the settings object (1=Low, 2=Medium, 3=High).
    pub fn level(self, vram_bytes: u64) -> u32 {
        match self {
            ShadowQuality::Low => 1,
            ShadowQuality::Medium => 2,
            ShadowQuality::High => 3,
            ShadowQuality::Auto => {
                if vram_bytes >= 12 * 1024 * 1024 * 1024 {
                    3
                } else {
                    1
                }
            }
        }
    }

    /// Env `(key, value)` pair writing offset +0x188.
    pub fn pair(self, vram_bytes: u64) -> (String, String) {
        (
            SHADOW_QUALITY_FIELD.to_string(),
            format!("0x188:0x{:x}", self.level(vram_bytes)),
        )
    }

    pub fn label(self) -> &'static str {
        match self {
            ShadowQuality::Auto => "Auto (by VRAM)",
            ShadowQuality::Low => "Low",
            ShadowQuality::Medium => "Medium",
            ShadowQuality::High => "High",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            ShadowQuality::Auto => {
                "High on 12 GB+ VRAM, Low otherwise. Low can show 8-16 px blocky shadow acne on faces."
            }
            ShadowQuality::Low => "Lowest shadow-map resolution; saves VRAM but shows blocky facial shadows.",
            ShadowQuality::Medium => "Middle tier: smaller shadow blocks.",
            ShadowQuality::High => "Highest shadow-map resolution; eliminates blocky facial shadows at higher VRAM cost.",
        }
    }
}

/// (Ported from VIctory-NVIDIA) Frame generation mode: AMD FSR 3, NVIDIA DLSS, or Off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FrameGen {
    #[default]
    Off,
    /// Auto by GPU: DLSS FG on RTX 40/50, FSR 3 FG otherwise.
    Auto,
    /// AMD FSR 3 FG (2x, bundled AMD DLLs).
    Fsr3,
    /// NVIDIA DLSS FG 2x (native on RTX 40/50; MFG Unlocker on RTX 20/30).
    Dlss,
    /// NVIDIA DLSS FG 3x (native on RTX 50; MFG Unlocker on RTX 20/30/40).
    Dlss3x,
    /// NVIDIA DLSS FG 4x (native on RTX 50; MFG Unlocker on RTX 20/30/40; aliases legacy `dlss6x`).
    #[serde(alias = "dlss6x")]
    Dlss4x,
}

impl FrameGen {
    pub const ALL: [FrameGen; 6] = [
        FrameGen::Off,
        FrameGen::Auto,
        FrameGen::Fsr3,
        FrameGen::Dlss,
        FrameGen::Dlss3x,
        FrameGen::Dlss4x,
    ];

    pub fn label(self) -> &'static str {
        match self {
            FrameGen::Off => "Off",
            FrameGen::Auto => "Auto (by GPU)",
            FrameGen::Fsr3 => "FSR 3 FG (2x)",
            FrameGen::Dlss => "DLSS FG (2x)",
            FrameGen::Dlss3x => "DLSS FG (3x)",
            FrameGen::Dlss4x => "DLSS FG (4x)",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            FrameGen::Off => "No frame generation; display native rendered frames.",
            FrameGen::Auto => {
                "DLSS FG on RTX 40/50, FSR 3 FG on other GPUs (falls back cleanly to FSR if DLSS FG is unavailable)."
            }
            FrameGen::Fsr3 => "AMD FSR 3 frame generation (2x). Requires Series S profile and uses the bundled FSR 3 DLLs.",
            FrameGen::Dlss => "NVIDIA DLSS 2x frame generation. Native on RTX 40/50; unlocked via bundled MFG Unlocker on RTX 20/30.",
            FrameGen::Dlss3x => "NVIDIA DLSS 3x frame generation (2 generated frames per rendered frame). Native on RTX 50; unlocked via MFG Unlocker on RTX 20/30/40.",
            FrameGen::Dlss4x => "NVIDIA DLSS 4x frame generation (3 generated frames per rendered frame). Native on RTX 50; unlocked via MFG Unlocker on RTX 20/30/40.",
        }
    }

    /// Multiplier for DLSS FG (2 / 3 / 4), or `None` for non-DLSS modes.
    pub fn multiplier(self) -> Option<u32> {
        match self {
            FrameGen::Dlss => Some(2),
            FrameGen::Dlss3x => Some(3),
            FrameGen::Dlss4x => Some(4),
            _ => None,
        }
    }

    /// Guidance string for 8 GB cards; second element is `true` for warning styling.
    pub fn eight_gb_hint(self) -> (&'static str, bool) {
        match self {
            FrameGen::Dlss3x | FrameGen::Dlss4x => (
                "8 GB tier: 3x/4x needs extra optical-flow buffers that compete with textures and can leave large blank areas. Stick to 2x first.",
                true,
            ),
            FrameGen::Off => (
                "8 GB tier: use 2x (DLSS or FSR 3) if you want frame gen; 3x/4x risks blank geometry.",
                false,
            ),
            _ => (
                "8 GB tier: 2x is the safest multiplier for this VRAM size; 3x/4x risks blank geometry.",
                false,
            ),
        }
    }

    /// Resolve `Auto` to the concrete generator for this GPU.
    pub fn resolved(self, dlss_framegen: bool) -> FrameGen {
        match self {
            FrameGen::Auto if dlss_framegen => FrameGen::Dlss,
            FrameGen::Auto => FrameGen::Fsr3,
            other => other,
        }
    }
}

/// MFG Unlocker (`MFGUnlocker.dll`) policy:
/// - `Auto` (default): enabled on RTX 20/30 for any DLSS FG, on RTX 40 for 3x/4x only, off on RTX 50 and non-NVIDIA.
/// - `On`: force on whenever NVIDIA DLSS FG is active.
/// - `Off`: always off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MfgMode {
    #[default]
    Auto,
    On,
    Off,
}

impl MfgMode {
    pub const ALL: [MfgMode; 3] = [MfgMode::Auto, MfgMode::On, MfgMode::Off];

    pub fn label(self) -> &'static str {
        match self {
            MfgMode::Auto => "Auto (recommended)",
            MfgMode::On => "Force On",
            MfgMode::Off => "Force Off",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            MfgMode::Auto => {
                "Auto-enables on RTX 20/30 for DLSS FG; disables on RTX 40 2x (native) and enables for 3x/4x; off on RTX 50 (native)."
            }
            MfgMode::On => "Always load MFG Unlocker whenever NVIDIA DLSS FG is active (including RTX 40 2x / RTX 50).",
            MfgMode::Off => "Never load MFG Unlocker (native GPU FG only; disables DLSS FG on RTX 20/30).",
        }
    }

    /// Whether to load `MFGUnlocker.dll` for this launch.
    pub fn resolve(
        self,
        framegen: FrameGen,
        dlss_upscaling: bool,
        dlss_framegen: bool,
        dlss_mfg: bool,
    ) -> bool {
        let Some(multiplier) = framegen.multiplier() else {
            return false;
        };
        if !dlss_upscaling {
            return false;
        }
        match self {
            MfgMode::Off => false,
            MfgMode::On => true,
            MfgMode::Auto => {
                // RTX 20/30 (!dlss_framegen): always use MFG.
                // RTX 40 (dlss_framegen && !dlss_mfg): native at 2x, MFG above 2x.
                // RTX 50 (dlss_mfg): native multi-frame, no MFG needed.
                !dlss_framegen || (multiplier > 2 && !dlss_mfg)
            }
        }
    }
}

/// Whether the current selection resolves to NVIDIA DLSS frame generation.
pub fn is_dlss_framegen(framegen: FrameGen, dlss_upscaling: bool, dlss_framegen: bool) -> bool {
    dlss_upscaling && framegen.resolved(dlss_framegen).multiplier().is_some()
}

/// Resolve the effective frame generator (shared by launch plan, F1 sync, and Smooth Motion mutex).
pub fn resolve_framegen(
    options: &LaunchOptions,
    dlss_upscaling: bool,
    dlss_framegen: bool,
    streamline_missing: bool,
) -> FrameGen {
    if !dlss_upscaling {
        return match options.framegen {
            FrameGen::Off => FrameGen::Off,
            FrameGen::Auto
            | FrameGen::Fsr3
            | FrameGen::Dlss
            | FrameGen::Dlss3x
            | FrameGen::Dlss4x => FrameGen::Fsr3,
        };
    }
    if streamline_missing {
        return FrameGen::Off;
    }
    let resolved = options.framegen.resolved(dlss_framegen);
    if options.smooth_motion && resolved.multiplier().is_some() {
        return FrameGen::Off;
    }
    if options.dlss_mode == DlssMode::Dlaa && resolved == FrameGen::Fsr3 {
        return FrameGen::Off;
    }
    resolved
}

/// Whether this GPU natively supports DLSS frame generation (RTX 40/50 optical flow accelerator).
pub fn dlss_framegen_capable(adapter: &str) -> bool {
    let name = adapter.to_ascii_uppercase();
    ["RTX 40", "RTX 50", "RTX PRO 40", "RTX PRO 50"]
        .iter()
        .any(|mark| name.contains(mark))
}

/// Whether this GPU natively supports multi-frame generation (4x/6x): RTX 50 (Blackwell) only.
pub fn native_multi_frame(adapter: &str) -> bool {
    let name = adapter.to_ascii_uppercase();
    ["RTX 50", "RTX PRO 50"]
        .iter()
        .any(|mark| name.contains(mark))
}

/// Console profile reported to the title (affects memory, resolution, and FidelityFX specs).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Console {
    #[default]
    SeriesX,
    SeriesS,
}

impl Console {
    pub const ALL: [Console; 2] = [Console::SeriesX, Console::SeriesS];

    pub fn label(self) -> &'static str {
        match self {
            Console::SeriesX => "Series X (2560x1440 internal)",
            Console::SeriesS => "Series S (1280x720 internal)",
        }
    }
}

/// FPS cap matching upstream `play --fps` (30 = console 30, 1000 = unlimited).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FpsCap {
    #[default]
    Unlimited,
    Sixty,
    Thirty,
}

impl FpsCap {
    pub const ALL: [FpsCap; 3] = [FpsCap::Unlimited, FpsCap::Sixty, FpsCap::Thirty];

    pub fn label(self) -> &'static str {
        match self {
            FpsCap::Unlimited => "Unlimited",
            FpsCap::Sixty => "60",
            FpsCap::Thirty => "30",
        }
    }

    /// Numeric value passed to `--fps`.
    pub const fn value(self) -> u32 {
        match self {
            FpsCap::Unlimited => 1000,
            FpsCap::Sixty => 60,
            FpsCap::Thirty => 30,
        }
    }
}

/// DLSS model preset (`VICTORY_DLSS_PRESET`): engine accepts default/e/f/j/k/l/m.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DlssPreset {
    #[default]
    Default,
    E,
    F,
    J,
    K,
    L,
    M,
}

impl DlssPreset {
    pub const ALL: [DlssPreset; 7] = [
        DlssPreset::Default,
        DlssPreset::K,
        DlssPreset::L,
        DlssPreset::M,
        DlssPreset::J,
        DlssPreset::E,
        DlssPreset::F,
    ];

    pub fn label(self) -> &'static str {
        match self {
            DlssPreset::Default => "Default",
            DlssPreset::E => "E",
            DlssPreset::F => "F",
            DlssPreset::J => "J",
            DlssPreset::K => "K",
            DlssPreset::L => "L",
            DlssPreset::M => "M",
        }
    }

    /// Engine name (`default` omits the variable).
    pub const fn value(self) -> &'static str {
        match self {
            DlssPreset::Default => "default",
            DlssPreset::E => "e",
            DlssPreset::F => "f",
            DlssPreset::J => "j",
            DlssPreset::K => "k",
            DlssPreset::L => "l",
            DlssPreset::M => "m",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Resolution {
    /// VIctory's own default (the 4K display the console reports).
    #[default]
    Default,
    P720,
    P900,
    P1080,
    P1440,
    P2160,
    /// 21:9 ultrawide 2560x1080
    W2560x1080,
    /// 21:9 ultrawide 3440x1440
    W3440x1440,
    /// 24:10 ultrawide 3840x1600
    W3840x1600,
    /// 32:9 super-ultrawide 5120x1440
    W5120x1440,
    Custom,
}

impl Resolution {
    pub const ALL: [Resolution; 11] = [
        Resolution::Default,
        Resolution::P720,
        Resolution::P900,
        Resolution::P1080,
        Resolution::P1440,
        Resolution::P2160,
        Resolution::W2560x1080,
        Resolution::W3440x1440,
        Resolution::W3840x1600,
        Resolution::W5120x1440,
        Resolution::Custom,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Resolution::Default => "Default",
            Resolution::P720 => "1280x720",
            Resolution::P900 => "1600x900",
            Resolution::P1080 => "1920x1080",
            Resolution::P1440 => "2560x1440",
            Resolution::P2160 => "3840x2160",
            Resolution::W2560x1080 => "2560x1080 (21:9)",
            Resolution::W3440x1440 => "3440x1440 (21:9)",
            Resolution::W3840x1600 => "3840x1600 (24:10)",
            Resolution::W5120x1440 => "5120x1440 (32:9)",
            Resolution::Custom => "Custom",
        }
    }

    fn fixed_size(self) -> Option<(u32, u32)> {
        match self {
            Resolution::P720 => Some((1280, 720)),
            Resolution::P900 => Some((1600, 900)),
            Resolution::P1080 => Some((1920, 1080)),
            Resolution::P1440 => Some((2560, 1440)),
            Resolution::P2160 => Some((3840, 2160)),
            Resolution::W2560x1080 => Some((2560, 1080)),
            Resolution::W3440x1440 => Some((3440, 1440)),
            Resolution::W3840x1600 => Some((3840, 1600)),
            Resolution::W5120x1440 => Some((5120, 1440)),
            Resolution::Default | Resolution::Custom => None,
        }
    }

    /// Higher than 1920x1080. On Series S + FG with a 1080p monitor, 1440p asserts (`0x80000003`) ~15 s in.
    pub fn above_full_hd(self) -> bool {
        matches!(
            self,
            Resolution::P1440
                | Resolution::P2160
                | Resolution::W2560x1080
                | Resolution::W3440x1440
                | Resolution::W3840x1600
                | Resolution::W5120x1440
        )
    }
}

/// Fullscreen fit mode for ultrawide monitors (21:9 / 32:9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UltrawideMode {
    /// Native fill (default): output at monitor aspect ratio with no bars or stretching.
    #[default]
    AutoNative,
    /// 16:9 letterbox: centered 2560x1440 with side bars for safe compatibility.
    Letterbox16x9,
    /// Stretch: stretch 16:9 horizontally to fill the monitor (`DARNER_FULLSCREEN=stretch`).
    Stretch,
}

impl UltrawideMode {
    pub const ALL: [UltrawideMode; 3] = [
        UltrawideMode::AutoNative,
        UltrawideMode::Letterbox16x9,
        UltrawideMode::Stretch,
    ];

    pub fn label(self) -> &'static str {
        match self {
            UltrawideMode::AutoNative => "Native Fill (no bars/stretch)",
            UltrawideMode::Letterbox16x9 => "16:9 Letterbox",
            UltrawideMode::Stretch => "Stretch to Fill",
        }
    }
}

/// Smart ray-tracing TLAS distance pruning (`LARP_RT_TLAS_PRUNE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RtTlasPrune {
    /// Off (default, full-distance ray tracing).
    #[default]
    Off,
    /// Balanced (prune instances past 180 m; near/mid RT stays intact).
    Balanced,
    /// Aggressive (prune past 110 m for higher FPS on mid/low GPUs).
    Aggressive,
}

impl RtTlasPrune {
    pub const ALL: [Self; 3] = [Self::Off, Self::Balanced, Self::Aggressive];

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off (full distance)",
            Self::Balanced => "Balanced (180m prune - rec.)",
            Self::Aggressive => "High FPS (110m prune)",
        }
    }

    pub fn env_value(self) -> Option<&'static str> {
        match self {
            Self::Off => None,
            Self::Balanced => Some("balanced"),
            Self::Aggressive => Some("aggressive"),
        }
    }
}

/// Ray tracing mode (aligned with F1 `DARNER_MENU_RT`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RtMode {
    #[default]
    Off,
    /// Software RT (`DARNER_BVH_BUILDER=1`).
    Software,
    /// Hardware RT DXR 1.1 (`DARNER_HW_RT=1`).
    Hardware,
}

impl RtMode {
    pub const ALL: [RtMode; 3] = [RtMode::Off, RtMode::Software, RtMode::Hardware];

    pub fn label(self) -> &'static str {
        match self {
            RtMode::Off => "Off",
            RtMode::Software => "Software RT",
            RtMode::Hardware => "Hardware RT (DXR)",
        }
    }

    pub fn menu_value(self) -> &'static str {
        match self {
            RtMode::Off => "off",
            RtMode::Software => "software",
            RtMode::Hardware => "hardware",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowMode {
    Windowed,
    #[default]
    Borderless,
}

impl WindowMode {
    pub const ALL: [WindowMode; 2] = [WindowMode::Windowed, WindowMode::Borderless];

    pub fn label(self) -> &'static str {
        match self {
            WindowMode::Windowed => "Windowed",
            WindowMode::Borderless => "Borderless Fullscreen",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Keyboard {
    /// By physical key position: ZQSD works on AZERTY with nothing to set.
    #[default]
    Auto,
    Qwerty,
    Azerty,
    Qwertz,
}

impl Keyboard {
    pub const ALL: [Keyboard; 4] = [
        Keyboard::Auto,
        Keyboard::Qwerty,
        Keyboard::Azerty,
        Keyboard::Qwertz,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Keyboard::Auto => "Auto (key position)",
            Keyboard::Qwerty => "QWERTY",
            Keyboard::Azerty => "AZERTY",
            Keyboard::Qwertz => "QWERTZ",
        }
    }

    /// The letters of the left stick, up/left/down/right, as printed on that keyboard.
    pub fn move_keys(self) -> &'static str {
        match self {
            Keyboard::Azerty => "Z Q S D",
            Keyboard::Auto => "W A S D positions (Z Q S D on AZERTY)",
            Keyboard::Qwerty | Keyboard::Qwertz => "W A S D",
        }
    }

    /// The letters of the bumper and trigger keys (left/right) as printed on that keyboard.
    pub fn shoulder_keys(self) -> &'static str {
        match self {
            Keyboard::Azerty => "Bumpers: A E. Triggers: W C",
            Keyboard::Qwertz => "Bumpers: Q E. Triggers: Y C",
            Keyboard::Auto | Keyboard::Qwerty => "Bumpers: Q E. Triggers: Z C",
        }
    }
}

/// Darner input device hint (`DARNER_CONTROLS`): auto / keyboard / gamepad / dualsense.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ControlsMode {
    #[default]
    Auto,
    Keyboard,
    Gamepad,
    DualSense,
}

impl ControlsMode {
    pub const ALL: [ControlsMode; 4] = [
        ControlsMode::Auto,
        ControlsMode::Keyboard,
        ControlsMode::Gamepad,
        ControlsMode::DualSense,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ControlsMode::Auto => "Auto (KBM + Controller)",
            ControlsMode::Keyboard => "Keyboard & Mouse",
            ControlsMode::Gamepad => "Controller Only",
            ControlsMode::DualSense => "PS5 DualSense Only",
        }
    }

    pub fn env_value(self) -> Option<&'static str> {
        match self {
            ControlsMode::Auto => None,
            ControlsMode::Keyboard => Some("keyboard"),
            ControlsMode::Gamepad => Some("gamepad"),
            ControlsMode::DualSense => Some("dualsense"),
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            ControlsMode::Auto => "Detects connected Xbox, Bluetooth DualSense, PS4 controllers, or keyboard/mouse seamlessly.",
            ControlsMode::Keyboard => "Prioritizes keyboard & mouse input.",
            ControlsMode::Gamepad => "Xbox / XInput controller-only mode: disables mouse capture and emulation conflicts (F1-F4 hotkeys still work).",
            ControlsMode::DualSense => "PS5 DualSense / PS4 controller-only mode with native adaptive triggers and touchpad map (close Steam Input / DS4Windows first).",
        }
    }
}

/// Keyboard cursor speed in map/menus (`DARNER_KEY_STICK_MENU`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MapKeySpeed {
    Slow,
    #[default]
    Medium,
    Fast,
    Full,
}

impl MapKeySpeed {
    pub const ALL: [MapKeySpeed; 4] = [
        MapKeySpeed::Slow,
        MapKeySpeed::Medium,
        MapKeySpeed::Fast,
        MapKeySpeed::Full,
    ];

    pub fn label(self) -> &'static str {
        match self {
            MapKeySpeed::Slow => "0.25 (Fine)",
            MapKeySpeed::Medium => "0.5 (Default)",
            MapKeySpeed::Fast => "0.75 (Fast)",
            MapKeySpeed::Full => "1.0 (Full)",
        }
    }

    pub fn env_value(self) -> Option<&'static str> {
        match self {
            MapKeySpeed::Slow => Some("0.25"),
            MapKeySpeed::Medium => None,
            MapKeySpeed::Fast => Some("0.75"),
            MapKeySpeed::Full => Some("1"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogLevel {
    #[default]
    Default,
    Warn,
    Info,
    Debug,
}

impl LogLevel {
    pub const ALL: [LogLevel; 4] = [
        LogLevel::Default,
        LogLevel::Warn,
        LogLevel::Info,
        LogLevel::Debug,
    ];

    pub fn label(self) -> &'static str {
        match self {
            LogLevel::Default => "Default",
            LogLevel::Warn => "Warn",
            LogLevel::Info => "Info",
            LogLevel::Debug => "Debug (slower)",
        }
    }
}

/// Indirect-light stand-in strategy when RT is off (mitigates #305 indoor dimming when lights leave view).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AmbientMode {
    /// Dynamic estimate (default: `DARNER_AMBIENT=0.8`).
    #[default]
    Estimate,
    /// Indoor hold (`DARNER_AMBIENT=0.8` + `DARNER_AMBIENT_HOLD=0.6`): decays slowly after lights leave view.
    Hold,
    /// Constant ambient (`DARNER_AMBIENT=constant:0.3`): steady floor so interiors never darken suddenly.
    Constant,
}

impl AmbientMode {
    pub const ALL: [AmbientMode; 3] = [
        AmbientMode::Estimate,
        AmbientMode::Hold,
        AmbientMode::Constant,
    ];

    pub fn label(self) -> &'static str {
        match self {
            AmbientMode::Estimate => "Dynamic (default 0.8)",
            AmbientMode::Hold => "Indoor Hold (HOLD 0.6)",
            AmbientMode::Constant => "Constant (constant:0.3)",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            AmbientMode::Estimate => {
                "Estimates indirect light from visible lights; looks natural outdoors, though rooms may dim when lights leave view (#305)."
            }
            AmbientMode::Hold => {
                "Sets DARNER_AMBIENT_HOLD=0.6: slows room brightness decay 4x so interiors do not suddenly go dark."
            }
            AmbientMode::Constant => {
                "Sets DARNER_AMBIENT=constant:0.3: provides a constant ambient floor so interiors never go dark (slightly flatter, very stable)."
            }
        }
    }

    pub fn ambient_value(self) -> &'static str {
        match self {
            AmbientMode::Estimate | AmbientMode::Hold => "0.8",
            AmbientMode::Constant => "constant:0.3",
        }
    }

    pub fn hold_value(self) -> Option<&'static str> {
        match self {
            AmbientMode::Hold => Some("0.6"),
            AmbientMode::Estimate | AmbientMode::Constant => None,
        }
    }
}

/// What the Play page's cards choose.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LaunchOptions {
    pub preset: Preset,
    /// Texture budget (`VICTORY_TEXTURE_ROOM_PERCENT`). Follows preset by default.
    #[serde(default)]
    pub texture: TextureQuality,
    /// Darner texture detail tier (`DARNER_TEXTURE_QUALITY`). Auto by VRAM by default.
    #[serde(default)]
    pub texture_detail: TextureDetail,
    /// Darner transient render-target aliasing (`DARNER_ALIAS_TARGETS=2`). Off by default.
    #[serde(default)]
    pub alias_targets: bool,
    /// Graphics heap twin (`VICTORY_HEAP_TWIN=1`). Off by default; see [`HEAP_TWIN`] and [`heap_twin_ok`].
    /// Only helps on Windows 11 24H2+ (build 26100+) with Resizable BAR enabled.
    #[serde(default)]
    pub heap_twin: bool,
    /// Composite sharpening (`VICTORY_SHARPEN`, Darner NIS/CAS 0.0-2.0). Off by default.
    #[serde(default)]
    pub sharpen: Sharpen,
    /// Sharpening filter (`DARNER_SHARPENER`: NIS or CAS). Defaults to NIS.
    #[serde(default)]
    pub sharpener: Sharpener,
    /// HDR output (`DARNER_HDR=1`; requires Windows HDR enabled first). Off by default.
    #[serde(default)]
    pub hdr: bool,
    /// Upscaler engine (`auto` / `dlss` / `fsr` / `off`), two-way synced with F1 `upscaler`.
    #[serde(default)]
    pub upscaler: UpscalerKind,
    /// Community wide global GPU copy barrier + 5 experimental GPU optimizations (`DARNER_COMMUNITY_PERF_OPTS` / `LARP_COMMUNITY_PERF_OPTS`).
    #[serde(default)]
    pub community_perf_opts: bool,
    /// JiangChe Turbo CPU recording speedup (`DARNER_TURBO_MODE` / `LARP_TURBO_MODE`):
    /// 1024-shard descriptor locks, per-thread `texture_at` cache, and command-list shadow copy memoization.
    #[serde(default)]
    pub turbo_mode: bool,
    /// Series S output size (`DARNER_MENU_S_OUT`: 1080p / 2K / 4K). Defaults to 1080p.
    #[serde(default)]
    pub series_s_out: SeriesSOut,
    /// DLSS / FSR quality preset (`VICTORY_DLSS=1` + `VICTORY_DLSS_MODE`). Independent of frame gen.
    /// Defaults to Quality.
    #[serde(default)]
    pub dlss_mode: DlssMode,
    /// NVIDIA Reflex Low Latency (`DARNER_REFLEX`: Off / On / Boost). Off by default.
    #[serde(default)]
    pub reflex: ReflexMode,
    /// Texture LOD Bias (`DARNER_MIP_BIAS`): Off / Auto / Auto-Soft / 17 fixed steps (20 total).
    #[serde(default)]
    pub mip_bias: MipBias,
    /// Overlay menu language (`DARNER_MENU_LANGUAGE`: auto / zh-CN / en). Defaults to Auto.
    #[serde(default)]
    pub ui_language: UiLanguage,
    pub resolution: Resolution,
    pub custom_width: u32,
    pub custom_height: u32,
    pub window: WindowMode,
    pub keyboard: Keyboard,
    /// Trim idle working sets and standby memory before launch. On by default.
    #[serde(default = "default_true")]
    pub clean_memory: bool,
    /// Mouse & keyboard mode (engine v2026.11.28.03+): mutually exclusive with XInput controllers.
    /// Off by default so controllers work out of the box.
    pub mouse_keyboard: bool,
    pub log: LogLevel,
    /// Translate the shaders into the cache before starting the game.
    pub warm_first: bool,
    /// Top-left FPS line (`VICTORY_FPS_LINE=0` disables it). Replaces legacy unread `VICTORY_OVERLAY`.
    pub overlay: bool,
    /// Taps A through the start screens for 150 seconds.
    pub auto_a: bool,
    /// Writes a frame-time CSV into the cache folder.
    pub frametime_dump: bool,
    /// NVIDIA Smooth Motion (driver frame generation) for victory.exe: written into the driver's
    /// profile before each launch (`smooth_motion`), not into VIctory's environment.
    pub smooth_motion: bool,
    /// (Ported from VIctory-NVIDIA) Frame generation: FSR 3 / DLSS / Off.
    pub framegen: FrameGen,
    /// MFG Unlocker policy: Auto / Force On / Force Off.
    #[serde(default)]
    pub mfg_mode: MfgMode,
    /// Console profile: Series X or Series S (FSR FG requires Series S).
    pub console: Console,
    /// FPS cap (applied via `--fps` on `play` and `FRAME_INTERVAL_US` on `run`).
    #[serde(default)]
    pub fps_cap: FpsCap,
    /// DLSS model preset (Default / K / L / M / J / E / F).
    #[serde(default)]
    pub dlss_preset: DlssPreset,
    /// Render repair: serial translation (`VICTORY_THIN=0`). Fixes hair/bone glitches at heavy FPS cost.
    pub serial_translate: bool,
    /// Render repair: eager texture copy (`VICTORY_LAZY_TEXTURES=0`). Fixes facial rainbow noise at FPS/VRAM cost.
    pub eager_textures: bool,
    /// Ray tracing (`VICTORY_BVH_BUILDER=1`). Slow and disables `VICTORY_BVH_MISS` when on.
    #[serde(default)]
    pub raytracing: bool,
    /// Skip unused `XboxBvhBuilder` builds when RT is off (`DARNER_BVH_STUB=1`). On by default.
    #[serde(default = "default_true")]
    pub bvh_stub: bool,
    /// Indirect lighting stand-in when RT is off (`VICTORY_AMBIENT=0.8`). On by default.
    #[serde(default = "default_true")]
    pub ambient: bool,
    /// Indoor anti-darkening strategy when RT is off (Estimate 0.8 / Hold 0.6 / Constant 0.3).
    #[serde(default)]
    pub ambient_mode: AmbientMode,
    /// Bounce buffer for large reads (`DARNER_READ_BOUNCE=1`). Mitigates ACE/Vanguard all-zero shader reads.
    #[serde(default)]
    pub read_bounce: bool,
    /// NVIDIA shader heap VA quota (`0x001ABC0F`), written to `larp.exe` driver profile.
    /// `0` leaves driver default (512 MB); `nvgpu::SHADER_HEAP_1GB` sets 1 GB.
    #[serde(default)]
    pub shader_heap: u32,
    /// Skip intro videos (`DARNER_SKIP_BINK=1`, mirrors F1 SKIP INTRO VIDEOS). Pass-through only.
    #[serde(default)]
    pub skip_bink: bool,
    /// Use title's own camera and normals for ambient estimate (`..._CAMERA/NORMALS=title`). Off by default.
    #[serde(default)]
    pub ambient_precise: bool,
    /// Sampled texture residency priority and throttling. Defaults to Auto (off on Darner).
    #[serde(default)]
    pub engine_features: EngineFeatures,
    /// Texture-first upload pacing: on = 24 ms + catch-up; off = 16 ms without catch-up.
    #[serde(default = "default_true")]
    pub texture_first: bool,
    /// Shadow quality written into title settings object (`SHADOW_QUALITY_FIELD`): Low/Medium/High.
    /// Auto picks High on 12 GB+ VRAM and Low otherwise.
    #[serde(default)]
    pub shadow_quality: ShadowQuality,
    /// Darner input device hint (`DARNER_CONTROLS`: auto / keyboard / gamepad / dualsense).
    #[serde(default)]
    pub controls_mode: ControlsMode,
    /// Enable TKC action-level mouse & keyboard (`mods\tkc-controls.dll`, F9/F10 in-game menu).
    /// Off by default (uses native VODKA KBM).
    #[serde(default)]
    pub tkc_controls: bool,
    /// Darner vehicle camera auto-center (`DARNER_VEHICLE_AUTO_CENTER=1`). Off by default.
    #[serde(default)]
    pub vehicle_auto_center: bool,
    /// Darner map/menu keyboard cursor speed (`DARNER_KEY_STICK_MENU`). Defaults to 0.5.
    #[serde(default)]
    pub map_key_speed: MapKeySpeed,
    /// Switch to English IME on game launch (`DARNER_IME_ENGLISH=1`). On by default.
    #[serde(default = "default_true")]
    pub ime_english: bool,
    /// Auto-flush under low commit memory pressure (`DARNER_AUTO_FLUSH`). On by default.
    #[serde(default = "default_true")]
    pub auto_flush: bool,
    /// Disable alias pool VRAM sharing (`DARNER_ALIAS_SHARE=0` -> `LARP_ALIAS_SHARE=0`).
    /// Eliminates rare blue/green/purple edge fringes at ~0.6-1.1 GB extra VRAM. Off by default.
    #[serde(default)]
    pub disable_alias_share: bool,
    /// Ultrawide fullscreen fit mode (Native Fill / 16:9 Letterbox / Stretch).
    #[serde(default)]
    pub ultrawide_mode: UltrawideMode,
    /// Ray tracing mode (Off / Software / Hardware DXR, synced with F1 `DARNER_MENU_RT`).
    #[serde(default)]
    pub rt_mode: RtMode,
    /// Smart RT TLAS distance pruning (`LARP_RT_TLAS_PRUNE`).
    #[serde(default)]
    pub rt_tlas_prune: RtTlasPrune,
    /// True async compute queue (`LARP_ASYNC_COMPUTE=1`, +5-12% FPS on supported drivers).
    #[serde(default)]
    pub async_compute: bool,
    /// Half-rate volumetric clouds/fluids (`LARP_VOLUMETRICS_HALF_RATE=1`).
    #[serde(default)]
    pub volumetrics_half_rate: bool,
    // ---- F2 / F3 Overlay & Monitoring ----
    /// F2 frame-rate bottleneck advisor (`DARNER_ADVISOR`).
    #[serde(default)]
    pub advisor: bool,
    /// Dock overlay panel on the right edge (`DARNER_HUD_SIDE=right`, default left).
    #[serde(default)]
    pub hud_right: bool,
    /// Show F3 performance panel on launch (`DARNER_PANEL=1`).
    #[serde(default)]
    pub panel: bool,
    /// F3 panel background transparency (`DARNER_PANEL_SEE`: 0 / 25 / 50 / 75).
    #[serde(default)]
    pub panel_opacity: u8,
    /// F3 item: FPS & frame time (`DARNER_PANEL_FPS`).
    #[serde(default = "default_true")]
    pub panel_fps: bool,
    /// F3 item: console mode & build (`DARNER_PANEL_GAME`).
    #[serde(default = "default_true")]
    pub panel_game: bool,
    /// F3 item: resolution / DLSS / RT (`DARNER_PANEL_PICTURE`).
    #[serde(default = "default_true")]
    pub panel_picture: bool,
    /// F3 item: GPU time & draw calls (`DARNER_PANEL_GPU`).
    #[serde(default = "default_true")]
    pub panel_gpu: bool,
    /// F3 item: game RAM & VRAM (`DARNER_PANEL_MEMORY`).
    #[serde(default = "default_true")]
    pub panel_memory: bool,
    /// F3 item: CPU usage & free RAM (`DARNER_PANEL_CPU`).
    #[serde(default = "default_true")]
    pub panel_cpu: bool,
    /// F3 item: hardware summary (`DARNER_PANEL_SPECS`).
    #[serde(default = "default_true")]
    pub panel_specs: bool,
    /// F3 item: live trend graphs (`DARNER_PANEL_GRAPHS`).
    #[serde(default = "default_true")]
    pub panel_graphs: bool,
    /// F3 item: overlay self-cost (`DARNER_PANEL_COST`).
    #[serde(default)]
    pub panel_cost: bool,
    // ---- F1 Lighting & Shadow Details ----
    /// Shadow lift percent (`DARNER_SHADOW_LIFT`: 0..=100, step 10% -> 0.00..0.30).
    #[serde(default)]
    pub shadow_lift_pct: u8,
    /// Neutral probe fill light (`DARNER_PROBE_NEUTRAL`: on=`0.3`, off=`0`).
    #[serde(default = "default_true")]
    pub probe_neutral: bool,
    /// Estimated specular ambient (`DARNER_AMBIENT_SPECULAR`: on=`1`, off=empty).
    #[serde(default = "default_true")]
    pub ambient_specular: bool,
    /// Fog brightness cap (`DARNER_AMBIENT_AIR`: `"1"` / `"1.5"` / `"2"` / `""` unlimited).
    #[serde(default = "default_ambient_air")]
    pub ambient_air: String,
    /// Water depth lighting (`DARNER_WATER_LIGHT=1`, off by default to avoid black blocks).
    #[serde(default)]
    pub water_light: bool,
    /// Skip face-relocation and heat-haze passes (`DARNER_LEAVE_OUT`, on by default).
    #[serde(default = "default_true")]
    pub skip_face_heat: bool,
    /// Repaint texture refresh interval (`DARNER_PAINTED_EVERY`: 0=off, 1=every frame, 4=every 4).
    #[serde(default)]
    pub painted_every: u8,
    // ---- F1 Memory, FG & Controls ----
    /// Direct GPU view of title RAM (`DARNER_INPLACE_VIEW`: 0=off, 1=partial, 2=partial+buffers).
    #[serde(default)]
    pub inplace_view: u8,
    /// VRAM budget ceiling MB (`DARNER_VRAM_BUDGET_MB`: 0=auto, 4096..12288).
    #[serde(default)]
    pub vram_budget_mb: u32,
    /// Soft views to reduce cut-scene stutter (`DARNER_SOFT_VIEWS=copies`, on by default).
    #[serde(default = "default_true")]
    pub soft_views: bool,
    /// Do not stall waiting for texture uploads (`DARNER_TEXTURE_NO_WAIT=1`, on by default).
    #[serde(default = "default_true")]
    pub texture_no_wait: bool,
    /// Skip write-back for large write-combined buffers (`DARNER_WC_NO_BACK=1`, on by default).
    #[serde(default = "default_true")]
    pub wc_no_back: bool,
    /// Preserve early depth testing (`DARNER_EARLY_DEPTH=1`, on by default).
    #[serde(default = "default_true")]
    pub early_depth: bool,
    /// Pause frame gen during cutscenes/video (`DARNER_MOVIE_GATE=1`, off by default).
    #[serde(default)]
    pub movie_gate: bool,
    /// Force 3x MFG on RTX 40 (`DARNER_FORCE_MFG_RTX40=1`, off by default).
    #[serde(default)]
    pub force_mfg_rtx40: bool,
    /// Experimental PC FSR 4 (`DARNER_PC_FSR=1`, primarily for RX 9000 GPUs, off by default).
    #[serde(default)]
    pub pc_fsr4: bool,
    /// Lock cursor to window (`DARNER_MOUSE_CAPTURE=1`).
    #[serde(default)]
    pub mouse_capture: bool,
    // ---- F1 Advanced Pipeline Debug ----
    /// Submission relay stage (`DARNER_RELAY`: 2 / 1 / 0).
    #[serde(default = "default_stage2")]
    pub relay_stage: u8,
    /// Card sequence steps (`DARNER_CARD_STEPS`: 2 / 1 / 0).
    #[serde(default = "default_stage2")]
    pub card_steps: u8,
    /// Indirect draw batching (`DARNER_INDIRECT_BATCH`: 2 / 1 / 0).
    #[serde(default = "default_stage2")]
    pub indirect_batch: u8,
    /// Direct fill after placed copy (`DARNER_PLACED_FILLS=1`).
    #[serde(default)]
    pub placed_fills: bool,
    /// Narrow GPU sync barriers (`DARNER_NARROW_BARRIERS=1`).
    #[serde(default)]
    pub narrow_barriers: bool,
    /// Keep constant heap resident in place (`DARNER_PORT_CONSTANTS=1`).
    #[serde(default)]
    pub port_constants: bool,
    /// Join 8 submission parts (`DARNER_JOIN_PARTS=8`, on by default).
    #[serde(default = "default_true")]
    pub join_parts: bool,
    /// Async submission thread (`DARNER_ASYNC_SUBMIT=1`).
    #[serde(default)]
    pub async_submit: bool,
    /// Minimum buffer size (KB) for card diffing (`DARNER_CARD_BUFFERS_MIN_KB`: 64 / 1024).
    #[serde(default = "default_card_min_kb")]
    pub card_buffers_min_kb: u32,
    // ---- Extra F1 Synced Options ----
    /// Frame generation backend (`DARNER_FG_BACKEND` <-> `menu_style.ini: fg_backend`).
    #[serde(default)]
    pub fg_backend: FgBackend,
    /// DualSense adaptive triggers (`DARNER_DS_TRIGGERS` <-> `menu_style.ini: ds_triggers`).
    #[serde(default = "on_by_default")]
    pub ds_triggers: bool,
    /// Total VRAM cap MB (0=default, 4096..12288, `DARNER_CARD_BUDGET_MB` <-> `menu_style.ini: card_budget`).
    #[serde(default)]
    pub card_budget_mb: u32,
    /// Motion blur (`DARNER_MOTION_BLUR` <-> `settings.ini: motion_blur`).
    #[serde(default)]
    pub motion_blur: MotionBlur,
    /// First-person camera (`DARNER_FIRST_PERSON` <-> `settings.ini: first_person`).
    #[serde(default)]
    pub first_person: bool,
    /// Mouse look sensitivity percent (100 = 1.0x, `DARNER_MOUSE_SENS` <-> `controls.ini: sensitivity`).
    #[serde(default = "default_mouse_sens_pct")]
    pub mouse_sensitivity_pct: u16,
    /// ADS mouse sensitivity percent (100 = 1.0x, `DARNER_ADS_SENS` <-> `controls.ini: ads_sensitivity`).
    #[serde(default = "default_mouse_sens_pct")]
    pub ads_sensitivity_pct: u16,
    /// Unarmed left-click melee (`DARNER_LMB_MELEE` <-> `controls.ini: lmb_melee`).
    #[serde(default)]
    pub lmb_melee: bool,
    /// Mouse flight steering (`DARNER_FLIGHT_MOUSE` <-> `controls.ini: flight_mouse`).
    #[serde(default)]
    pub flight_mouse: bool,
    /// Keyboard driving (`DARNER_KEYBOARD_DRIVING` <-> `controls.ini: keyboard_driving`, on by default).
    #[serde(default = "default_true")]
    pub keyboard_driving: bool,
    /// Invert mouse Y axis (`DARNER_MOUSE_INVERT_Y` <-> `controls.ini: invert_y`).
    #[serde(default)]
    pub mouse_invert_y: bool,
    /// Invert mouse wheel (`DARNER_WHEEL_INVERT` <-> `controls.ini: wheel_invert`).
    #[serde(default)]
    pub wheel_invert: bool,
    // ---- Remaining F1 Menu Items (100% Two-Way Sync) ----
    /// Native render scale when external upscaling is off (`DARNER_SCALING_MODE` <-> `settings.ini: scaling_mode`).
    #[serde(default)]
    pub scaling_mode: String,
    /// Gamma level (-1=game default, 0..=30, 15=2.4, `DARNER_GAMMA` <-> `settings.ini: gamma`).
    #[serde(default = "default_gamma_unset")]
    pub gamma_level: i8,
    /// Exposure compensation EV (""=default 0.0, "-2.0".."+2.0", `DARNER_EXPOSURE` <-> `settings.ini: exposure`).
    #[serde(default)]
    pub exposure_ev: String,
    /// Native Fuji3510 yellow-tint removal (`LARP_FUJI3510=1`, D3D12 present 16³ 3D LUT without ReShade).
    #[serde(default)]
    pub fuji3510_deyellow: bool,
    /// Low-end playable preset: lowers shadow/reflection/volumetric/water/particle/BVH/tessellation to maximize native FPS.
    #[serde(default)]
    pub low_end_playable: bool,
    /// Clean boot: temporarily disable all third-party DLL mods in `mods\`.
    #[serde(default)]
    pub disable_all_custom_mods: bool,
    /// NVIDIA DLSS Ray Reconstruction (`settings.ini: ray_reconstruction`, uses `nvngx_dlssd.dll`).
    #[serde(default)]
    pub dlss_rr: bool,
    /// Force 16x anisotropic filtering (`LARP_ANISO_16=1`).
    #[serde(default = "default_true_opt")]
    pub aniso_16: bool,
    /// Native DLSS 5 neural rendering (`settings.ini: neural_rendering`, NVIDIA RTX only, no ReShade).
    #[serde(default)]
    pub neural_rendering: bool,
    /// Native DLSS 5 neural rendering scale (`settings.ini: neural_rendering_scale`: ""/"100%"/"75%"/"50%").
    #[serde(default)]
    pub neural_rendering_scale: String,
    /// Intel XeSS 3.0 FG + XeLL multiplier (0=off, 2=2x, 3=3x, 4=4x; exclusive with Reflex/DLSS/FSR FG).
    #[serde(default)]
    pub xess_fg_mult: u8,
    /// Built-in game TAA (""=auto [off with upscaling], "0"/"1"/"2", `DARNER_TAA` <-> `settings.ini: taa`).
    #[serde(default)]
    pub taa_mode: String,
    /// HUD scale (""=default, "50%".."150%", `DARNER_HUD_SCALE` <-> `settings.ini: hud_scale`).
    #[serde(default)]
    pub hud_scale: String,
    /// NVAPI CVV VRAM virtualization (`DARNER_NVAPI_CVV` <-> `settings.ini: nvapi_cvv`).
    #[serde(default)]
    pub nvapi_cvv: bool,
    /// Frame generator override (""=auto, "dlss"/"fsr"/"mvfg"/"ditto", `DARNER_FRAME_GENERATOR` <-> `settings.ini: frame_generator`).
    #[serde(default)]
    pub frame_generator_override: String,
    /// Motion blur limit (""=default, "4"/"8"/"12"/"16"/"24"/"32", `DARNER_MOTION_BLUR_LIMIT` <-> `settings.ini: motion_blur_limit`).
    #[serde(default)]
    pub motion_blur_limit: String,
    /// Motion blur scale (""=default, "0.25"/"0.5"/"0.75"/"1"/"1.5"/"2", `DARNER_MOTION_BLUR_SCALE` <-> `settings.ini: motion_blur_scale`).
    #[serde(default)]
    pub motion_blur_scale: String,
    /// VSync interval (""=default, "0"/"1"/"2", `DARNER_SYNC_INTERVAL` <-> `settings.ini: sync_interval`).
    #[serde(default)]
    pub sync_interval: String,
    /// F1 menu style (false=Darner modern, true=classic, `DARNER_MENU_STYLE` <-> `menu_style.ini: style`).
    #[serde(default)]
    pub menu_style_classic: bool,
    /// F1 menu background transparency (0..=80 step 10, default 20, `DARNER_MENU_SEE` <-> `menu_style.ini: see`).
    #[serde(default = "default_menu_see_pct")]
    pub menu_see_pct: u8,
    /// F1 menu text size (""/"small"/"medium"/"large"/"xlarge", `DARNER_MENU_TEXT` <-> `menu_style.ini: text`).
    #[serde(default)]
    pub menu_text_size: String,
    /// NVIDIA shadow shader replace (""=enabled default, "0"=skip 191ecaed66eea3b1, `DARNER_NVIDIA_SHADOW_REPLACE` -> `LARP_NVIDIA_SHADOW_REPLACE`).
    #[serde(default)]
    pub nvidia_shadow_replace: String,
    // === Additional F1 Menu Fields (Full Two-Way Sync) ===
    /// HDR paper white (`settings.ini: hdr_paper_white`, ""=default, "80".."500").
    #[serde(default)]
    pub hdr_paper_white: String,
    /// HDR peak nits (`settings.ini: hdr_peak_nits`, ""=default, "400".."4000").
    #[serde(default)]
    pub hdr_peak_nits: String,
    /// Ultrawide HUD placement (`settings.ini: hud_placement`, ""=default, "centered" / "screen edges").
    #[serde(default)]
    pub hud_placement: String,
    /// Vignette (`settings.ini: vignette`, ""=default, "on" / "off").
    #[serde(default)]
    pub vignette: String,
    /// Film grain (`settings.ini: film_grain`, ""=default, "on" / "off").
    #[serde(default)]
    pub film_grain: String,
    /// Lens flares (`settings.ini: lens_flares`, ""=default, "on" / "off").
    #[serde(default)]
    pub lens_flares: String,
    /// Third-person on-foot FOV (`settings.ini: fov_third_on_foot`, ""=default, "80".."120").
    #[serde(default)]
    pub fov_third_on_foot: String,
    /// Third-person vehicle FOV (`settings.ini: fov_third_vehicle`, ""=default, "80".."120").
    #[serde(default)]
    pub fov_third_vehicle: String,
    /// First-person on-foot FOV (`settings.ini: fov_first_on_foot`, ""=default, "80".."120").
    #[serde(default)]
    pub fov_first_on_foot: String,
    /// First-person vehicle FOV (`settings.ini: fov_first_vehicle`, ""=default, "80".."120").
    #[serde(default)]
    pub fov_first_vehicle: String,
    /// DualSense trigger strength (`menu_style.ini: ds_trigger_strength`, ""/strong/medium/weak/off).
    #[serde(default)]
    pub ds_trigger_strength: String,
    /// DualSense lightbar color (`menu_style.ini: ds_lightbar`, ""/dynamic/off/blue/red/amber/magenta/white).
    #[serde(default)]
    pub ds_lightbar: String,
    /// DualSense haptics (`menu_style.ini: ds_haptics`, ""/auto/1/0).
    #[serde(default)]
    pub ds_haptics: String,
    /// DualSense haptics gain (`menu_style.ini: haptics_gain`, ""/0/4/6/8/10/12/14).
    #[serde(default)]
    pub haptics_gain: String,
    /// F3 performance overlay mode (`menu_style.ini: perf_overlay`, ""/0/mini/1).
    #[serde(default)]
    pub perf_overlay: String,
    /// Overlay panel scale (`menu_style.ini: panel_scale`, ""/50..150).
    #[serde(default)]
    pub panel_scale: String,
    /// Overlay panel corner (`menu_style.ini: panel_corner`, ""/top-left/top-right/bottom-left/bottom-right).
    #[serde(default)]
    pub panel_corner: String,
    /// Overlay panel color theme (`menu_style.ini: panel_color`, ""/black/plum/graphite/navy/petrol/forest/wine/violet/brown/midnight).
    #[serde(default)]
    pub panel_color: String,
    /// Show details in mini overlay (`menu_style.ini: panel_small_detail`, default true).
    #[serde(default = "default_true_opt")]
    pub panel_small_detail: bool,
    /// Stretch output to fill screen (`menu_style.ini: stretch`, default false).
    #[serde(default)]
    pub stretch: bool,
    /// Small-object cull threshold (`settings.ini: small_cull_threshold`, ""=default, "0"/"0.5"/"1"/"2"/"4").
    #[serde(default)]
    pub small_cull_threshold: String,
    /// Direct ReBAR VRAM writes (legacy boolean kept for serde compatibility; runtime uses `heap_direct_mode`).
    #[serde(default)]
    pub heap_direct: bool,
    /// Three-state ReBAR Direct Heap policy (Auto: on for NVIDIA/Intel, off for AMD to prevent TDR).
    #[serde(default)]
    pub heap_direct_mode: HeapDirectMode,
    /// VODKA v0.9.1 raw ray-traced reflections (`settings.ini: raw_reflections`, NVIDIA RTX + DLSS RR required).
    #[serde(default)]
    pub raw_reflections: bool,
    /// Optional performance shader pack (`bin\shader-replace-perf`, off by default).
    #[serde(default)]
    pub perf_shader_pack: bool,
}

fn default_true_opt() -> bool {
    true
}

fn default_ambient_air() -> String {
    "1".to_string()
}

fn default_stage2() -> u8 {
    2
}

fn default_card_min_kb() -> u32 {
    64
}

impl Default for LaunchOptions {
    fn default() -> Self {
        LaunchOptions {
            preset: Preset::Auto,
            texture: TextureQuality::Auto,
            texture_detail: TextureDetail::Auto,
            alias_targets: false,
            heap_twin: false,
            sharpen: Sharpen::Off,
            sharpener: Sharpener::Nis,
            hdr: false,
            upscaler: UpscalerKind::Auto,
            community_perf_opts: true,
            turbo_mode: true,
            series_s_out: SeriesSOut::Native1080,
            dlss_mode: DlssMode::Quality,
            reflex: ReflexMode::Off,
            mip_bias: MipBias::Off,
            ui_language: UiLanguage::Auto,
            // Full HD by default: the title renders at 1280x720 inside instead of 2560x1440
            // (4K, the size a Series X wrote in its settings). Measured on an RTX 4070 SUPER,
            // Series X: about 20 fps in the world at 4K, 24-30 at 1080p.
            resolution: Resolution::P1080,
            custom_width: 1920,
            custom_height: 1080,
            // Default borderless fullscreen (`VICTORY_FULLSCREEN=1`).
            window: WindowMode::Borderless,
            keyboard: Keyboard::Auto,
            clean_memory: true,
            mouse_keyboard: false,
            log: LogLevel::Default,
            warm_first: false,
            overlay: true,
            auto_a: false,
            frametime_dump: false,
            smooth_motion: false,
            framegen: FrameGen::Off,
            mfg_mode: MfgMode::Auto,
            console: Console::SeriesX,
            fps_cap: FpsCap::Unlimited,
            dlss_preset: DlssPreset::Default,
            serial_translate: false,
            eager_textures: false,
            raytracing: false,
            bvh_stub: true,
            ambient: true,
            ambient_mode: AmbientMode::Estimate,
            read_bounce: false,
            // Default 1 GB shader heap on NVIDIA to avoid device-lost crashes; skipped on AMD/Intel.
            shader_heap: crate::nvgpu::SHADER_HEAP_1GB,
            skip_bink: false,
            // Off by default (v1.2.1+): camera/normal replacement can flicker dark areas.
            ambient_precise: false,
            engine_features: EngineFeatures::Auto,
            texture_first: true,
            shadow_quality: ShadowQuality::Auto,
            controls_mode: ControlsMode::Auto,
            tkc_controls: false,
            vehicle_auto_center: false,
            map_key_speed: MapKeySpeed::Medium,
            ime_english: true,
            auto_flush: true,
            disable_alias_share: false,
            ultrawide_mode: UltrawideMode::AutoNative,
            rt_mode: RtMode::Off,
            rt_tlas_prune: RtTlasPrune::Off,
            async_compute: false,
            volumetrics_half_rate: false,
            advisor: false,
            hud_right: false,
            panel: false,
            panel_opacity: 0,
            panel_fps: true,
            panel_game: true,
            panel_picture: true,
            panel_gpu: true,
            panel_memory: true,
            panel_cpu: true,
            panel_specs: true,
            panel_graphs: true,
            panel_cost: false,
            shadow_lift_pct: 0,
            probe_neutral: true,
            ambient_specular: true,
            ambient_air: "1".to_string(),
            water_light: false,
            skip_face_heat: true,
            painted_every: 0,
            inplace_view: 0,
            vram_budget_mb: 0,
            soft_views: true,
            texture_no_wait: true,
            wc_no_back: true,
            early_depth: true,
            movie_gate: false,
            force_mfg_rtx40: false,
            pc_fsr4: false,
            mouse_capture: false,
            relay_stage: 2,
            card_steps: 2,
            indirect_batch: 2,
            placed_fills: false,
            narrow_barriers: false,
            port_constants: false,
            join_parts: true,
            async_submit: false,
            card_buffers_min_kb: 64,
            fg_backend: FgBackend::Auto,
            ds_triggers: true,
            card_budget_mb: 0,
            motion_blur: MotionBlur::Default,
            first_person: false,
            mouse_sensitivity_pct: 100,
            ads_sensitivity_pct: 100,
            lmb_melee: false,
            flight_mouse: false,
            keyboard_driving: true,
            mouse_invert_y: false,
            wheel_invert: false,
            scaling_mode: String::new(),
            gamma_level: -1,
            exposure_ev: String::new(),
            fuji3510_deyellow: false,
            low_end_playable: false,
            disable_all_custom_mods: false,
            dlss_rr: false,
            aniso_16: true,
            neural_rendering: false,
            neural_rendering_scale: String::new(),
            xess_fg_mult: 0,
            taa_mode: String::new(),
            hud_scale: String::new(),
            nvapi_cvv: false,
            frame_generator_override: String::new(),
            motion_blur_limit: String::new(),
            motion_blur_scale: String::new(),
            sync_interval: String::new(),
            menu_style_classic: false,
            menu_see_pct: 20,
            menu_text_size: String::new(),
            nvidia_shadow_replace: String::new(),
            hdr_paper_white: String::new(),
            hdr_peak_nits: String::new(),
            hud_placement: String::new(),
            vignette: String::new(),
            film_grain: String::new(),
            lens_flares: String::new(),
            fov_third_on_foot: String::new(),
            fov_third_vehicle: String::new(),
            fov_first_on_foot: String::new(),
            fov_first_vehicle: String::new(),
            ds_trigger_strength: String::new(),
            ds_lightbar: String::new(),
            ds_haptics: String::new(),
            haptics_gain: String::new(),
            perf_overlay: String::new(),
            panel_scale: String::new(),
            panel_corner: String::new(),
            panel_color: String::new(),
            panel_small_detail: true,
            stretch: false,
            small_cull_threshold: String::new(),
            heap_direct: false,
            heap_direct_mode: HeapDirectMode::Auto,
            raw_reflections: false,
            perf_shader_pack: false,
        }
    }
}

impl LaunchOptions {
    /// Compute an 8-pixel-aligned `DARNER_NATIVE_SIZE` for native ultrawide fill (height >= 1440).
    /// e.g. `2560x1080` -> `3408x1440`, `3440x1440` -> `3440x1440`, `5120x1440` -> `5120x1440`.
    pub fn ultrawide_native_size(&self) -> Option<(u32, u32)> {
        let (w, h) = self.size()?;
        if !self.is_ultrawide() || h == 0 {
            return None;
        }
        let target_h = h.max(1440);
        let scaled_w = ((u64::from(w) * u64::from(target_h) + u64::from(h / 2)) / u64::from(h)) as u32;
        // 8-pixel aligned, capped at 5120 (32:9).
        let aligned_w = ((scaled_w + 4) / 8 * 8).clamp(2560, 5120);
        let aligned_h = ((target_h + 4) / 8 * 8).clamp(1440, 2160);
        Some((aligned_w, aligned_h))
    }

    /// Effective ray-tracing mode (combines legacy `raytracing: bool` with `rt_mode`).
    pub fn effective_rt(&self) -> RtMode {
        if self.rt_mode != RtMode::Off {
            self.rt_mode
        } else if self.raytracing {
            RtMode::Hardware
        } else {
            RtMode::Off
        }
    }
    /// The display size to report, `None` for VIctory's default (or an out-of-range custom size).
    pub fn size(&self) -> Option<(u32, u32)> {
        match self.resolution {
            Resolution::Custom => self
                .custom_valid()
                .then_some((self.custom_width, self.custom_height)),
            other => other.fixed_size(),
        }
    }

    /// Whether the custom size is one VIctory accepts.
    pub fn custom_valid(&self) -> bool {
        (WIDTH_RANGE.0..=WIDTH_RANGE.1).contains(&self.custom_width)
            && (HEIGHT_RANGE.0..=HEIGHT_RANGE.1).contains(&self.custom_height)
    }

    /// Whether the output aspect ratio is wider than 16:9 (21:9 / 32:9).
    /// Threshold 1.80 avoids rounding quirks on 16:10 / 16:9 displays.
    pub fn is_ultrawide(&self) -> bool {
        self.size()
            .is_some_and(|(width, height)| height > 0 && width as f32 / height as f32 > 1.80)
    }

    /// Whether DLSS upscaling is active for this session.
    /// Frame generation requires upscaling (otherwise the title hits `__debugbreak` at `+0x2219650`).
    pub fn upscaling_on(&self, framegen: FrameGen, dlss_upscaling: bool) -> bool {
        dlss_upscaling && (self.dlss_mode.is_on() || framegen != FrameGen::Off)
    }

    /// The variables the options set: the preset's, then one table row per option that left its
    /// default. The user's own overrides go after these and win.
    pub fn env_pairs(&self) -> Vec<Pair> {
        self.env_pairs_with(self.framegen, false)
    }

    /// [`Self::env_pairs`] with the frame generator already resolved (`Auto` -> concrete mode)
    /// and told whether this GPU supports DLSS Super Resolution (`VICTORY_DLSS`).
    pub fn env_pairs_with(&self, framegen: FrameGen, dlss_upscaling: bool) -> Vec<Pair> {
        // On NVIDIA, DLAA + FSR 3 FG is rejected by the engine; turn FSR 3 off.
        let framegen = if dlss_upscaling && self.dlss_mode == DlssMode::Dlaa && framegen == FrameGen::Fsr3 {
            FrameGen::Off
        } else {
            framegen
        };
        let mut pairs = self.preset.overrides();
        // Inject upstream .30.02 benchmark group so `run` matches `play`.
        for (key, value) in BENCH_GROUP {
            pairs.push(((*key).to_string(), (*value).to_string()));
        }
        // Inject remaining `play` SETTINGS defaults for flicker/ordering fixes on `run`.
        for (key, value) in PLAY_REST {
            pairs.push(((*key).to_string(), (*value).to_string()));
        }
        // Explicit texture budget overrides preset (manual overrides still win last).
        if let Some(percent) = self.texture.percent() {
            pairs.push((TEXTURE_ROOM.to_string(), percent.to_string()));
        }
        // Cap texture budget at 80% while frame generation is active (FG needs ~1.5-2 GB extra VRAM).
        if framegen != FrameGen::Off {
            for (key, value) in pairs.iter_mut() {
                if key == TEXTURE_ROOM
                    && let Ok(percent) = value.parse::<u32>()
                    && percent > 80
                {
                    *value = "80".to_string();
                }
            }
        }
        // Omit sharpening env var when off (engine defaults to 0).
        if self.sharpen != Sharpen::Off {
            pairs.push((SHARPEN.to_string(), format!("{:.2}", self.sharpen.value())));
        }
        if self.sharpener == Sharpener::Cas {
            pairs.push(("DARNER_SHARPENER".to_string(), "cas".to_string()));
        }
        if self.hdr {
            pairs.push(("DARNER_HDR".to_string(), "1".to_string()));
        }
        // Graphics heap twin: only emit when explicitly enabled by the user.
        if self.heap_twin {
            pairs.push((HEAP_TWIN.to_string(), "1".to_string()));
        }
        // Forward Series S output size override when above 1080p (matches F1 `S_OUT`).
        if self.console == Console::SeriesS {
            match self.series_s_out {
                SeriesSOut::Native1080 => {}
                SeriesSOut::Out1440 => {
                    pairs.push(("DARNER_NATIVE_1440P".to_string(), "1".to_string()));
                }
                SeriesSOut::Out4k => {
                    pairs.push(("DARNER_NATIVE_SIZE".to_string(), "3840x2160".to_string()));
                }
            }
        }
        // Transient render-target memory aliasing (off by default).
        if self.alias_targets {
            pairs.push((ALIAS_TARGETS.to_string(), "2".to_string()));
        }
        if let Some((w, h)) = self.size() {
            // Controls both window size and title output size (legacy `VICTORY_OUTPUT` removed).
            pairs.push((DISPLAY_MODE.to_string(), format!("{w}x{h}")));
        }
        if self.window == WindowMode::Borderless {
            // Borderless fullscreen; pass `stretch` when ultrawide Stretch mode is selected.
            let fs = if self.is_ultrawide() && self.ultrawide_mode == UltrawideMode::Stretch {
                "stretch"
            } else {
                "1"
            };
            pairs.push((FULLSCREEN.to_string(), fs.to_string()));
        }
        // Native Darner controls and input settings.
        if let Some(controls) = self.controls_mode.env_value() {
            pairs.push((CONTROLS.to_string(), controls.to_string()));
        }
        if self.mouse_keyboard {
            pairs.push((MNK.to_string(), "1".to_string()));
        }
        if self.mouse_capture {
            pairs.push(("DARNER_MOUSE_CAPTURE".to_string(), "1".to_string()));
        }
        if self.vehicle_auto_center {
            pairs.push((VEHICLE_AUTO_CENTER.to_string(), "1".to_string()));
        }
        if let Some(speed) = self.map_key_speed.env_value() {
            pairs.push((KEY_STICK_MENU.to_string(), speed.to_string()));
        }
        if self.ime_english {
            pairs.push((IME_ENGLISH.to_string(), "1".to_string()));
        }
        // Low commit-memory auto-flush defaults to on; emit `0` only when disabled.
        if !self.auto_flush {
            pairs.push((AUTO_FLUSH.to_string(), "0".to_string()));
        }
        // Disable alias pool VRAM sharing only when explicitly turned off.
        if self.disable_alias_share {
            pairs.push(("DARNER_ALIAS_SHARE".to_string(), "0".to_string()));
        }
        // ---- F2 / F3 Overlay & HUD ----
        if self.advisor {
            pairs.push(("DARNER_ADVISOR".to_string(), "1".to_string()));
        }
        if self.hud_right {
            pairs.push(("DARNER_HUD_SIDE".to_string(), "right".to_string()));
        }
        if self.panel {
            pairs.push(("DARNER_PANEL".to_string(), "1".to_string()));
        }
        if self.panel_opacity > 0 {
            pairs.push(("DARNER_PANEL_SEE".to_string(), self.panel_opacity.to_string()));
        }
        for (on, key) in [
            (self.panel_fps, "DARNER_PANEL_FPS"),
            (self.panel_game, "DARNER_PANEL_GAME"),
            (self.panel_picture, "DARNER_PANEL_PICTURE"),
            (self.panel_gpu, "DARNER_PANEL_GPU"),
            (self.panel_memory, "DARNER_PANEL_MEMORY"),
            (self.panel_cpu, "DARNER_PANEL_CPU"),
            (self.panel_specs, "DARNER_PANEL_SPECS"),
            (self.panel_graphs, "DARNER_PANEL_GRAPHS"),
        ] {
            if !on {
                pairs.push((key.to_string(), "0".to_string()));
            }
        }
        if self.panel_cost {
            pairs.push(("DARNER_PANEL_COST".to_string(), "1".to_string()));
        }
        // ---- F1 Lighting, VRAM, FG & Pipeline Details ----
        if self.shadow_lift_pct > 0 {
            let clamped = (self.shadow_lift_pct / 10).min(10);
            let val = match clamped {
                10 => "0.3".to_string(),
                n => format!("{:.2}", f64::from(n) * 0.03),
            };
            pairs.push(("DARNER_SHADOW_LIFT".to_string(), val));
        }
        if !self.probe_neutral {
            pairs.push(("DARNER_PROBE_NEUTRAL".to_string(), "0".to_string()));
        }
        if !self.ambient_specular {
            pairs.push(("DARNER_AMBIENT_SPECULAR".to_string(), "0".to_string()));
        }
        if self.water_light {
            pairs.push(("DARNER_WATER_LIGHT".to_string(), "1".to_string()));
        }
        if !self.skip_face_heat {
            pairs.push(("DARNER_LEAVE_OUT".to_string(), String::new()));
        }
        if self.painted_every > 0 {
            pairs.push(("DARNER_PAINTED_EVERY".to_string(), self.painted_every.to_string()));
        }
        if self.inplace_view > 0 {
            pairs.push(("DARNER_INPLACE_VIEW".to_string(), self.inplace_view.to_string()));
        }
        if self.vram_budget_mb > 0 {
            pairs.push(("DARNER_VRAM_BUDGET_MB".to_string(), self.vram_budget_mb.to_string()));
        }
        if !self.soft_views {
            pairs.push(("DARNER_SOFT_VIEWS".to_string(), "0".to_string()));
        }
        if !self.texture_no_wait {
            pairs.push(("DARNER_TEXTURE_NO_WAIT".to_string(), "0".to_string()));
        }
        if !self.wc_no_back {
            pairs.push(("DARNER_WC_NO_BACK".to_string(), "0".to_string()));
        }
        if !self.early_depth {
            pairs.push(("DARNER_EARLY_DEPTH".to_string(), "0".to_string()));
        }
        if self.movie_gate {
            pairs.push(("DARNER_MOVIE_GATE".to_string(), "1".to_string()));
        }
        if self.force_mfg_rtx40 && self.mfg_mode != MfgMode::Off {
            pairs.push(("DARNER_FORCE_MFG_RTX40".to_string(), "1".to_string()));
        }
        if self.pc_fsr4 {
            pairs.push(("DARNER_PC_FSR".to_string(), "1".to_string()));
        }
        if self.relay_stage != 2 {
            pairs.push((RELAY.to_string(), self.relay_stage.to_string()));
        }
        if self.card_steps != 2 {
            pairs.push(("DARNER_CARD_STEPS".to_string(), self.card_steps.to_string()));
        }
        if self.indirect_batch != 2 {
            pairs.push(("DARNER_INDIRECT_BATCH".to_string(), self.indirect_batch.to_string()));
        }
        if self.placed_fills {
            pairs.push(("DARNER_PLACED_FILLS".to_string(), "1".to_string()));
        }
        if self.narrow_barriers {
            pairs.push(("DARNER_NARROW_BARRIERS".to_string(), "1".to_string()));
        }
        if self.port_constants {
            pairs.push(("DARNER_PORT_CONSTANTS".to_string(), "1".to_string()));
        }
        if !self.join_parts {
            pairs.push(("DARNER_JOIN_PARTS".to_string(), "1".to_string()));
        }
        if self.async_submit {
            pairs.push((ASYNC_SUBMIT.to_string(), "1".to_string()));
        }
        if self.card_buffers_min_kb != 64 {
            pairs.push((
                "DARNER_CARD_BUFFERS_MIN_KB".to_string(),
                self.card_buffers_min_kb.to_string(),
            ));
        }
        let log = match self.log {
            LogLevel::Default => None,
            LogLevel::Warn => Some("warn"),
            LogLevel::Info => Some("info"),
            LogLevel::Debug => Some("debug"),
        };
        if let Some(value) = log {
            pairs.push((LOG.to_string(), value.to_string()));
        }
        if !self.overlay {
            pairs.push((FPS_LINE.to_string(), "0".to_string()));
        }
        // Legacy `auto_a` and `frametime_dump` are no longer emitted (never read by this engine).
        // Ocean height/displacement read-back must stay on so buoyancy/swimming work.
        pairs.push((TEXTURE_BACK.to_string(), "1".to_string()));
        // Indirect-light stand-in yields to hardware/software ray tracing automatically.
        let rt = self.effective_rt();
        let ambient = self.ambient && rt == RtMode::Off;
        let ambient_val = if ambient {
            self.ambient_mode.ambient_value()
        } else {
            "0"
        };
        pairs.push((AMBIENT.to_string(), ambient_val.to_string()));
        // Also emit `DARNER_AMBIENT` so `play` overrides its default `0.8`.
        pairs.push(("DARNER_AMBIENT".to_string(), ambient_val.to_string()));
        if ambient {
            if let Some(hold) = self.ambient_mode.hold_value() {
                pairs.push((AMBIENT_HOLD.to_string(), hold.to_string()));
            }
            if !self.ambient_air.trim().is_empty() {
                pairs.push((AMBIENT_AIR.to_string(), self.ambient_air.trim().to_string()));
            }
            if self.ambient_precise {
                pairs.push((AMBIENT_CAMERA.to_string(), "title".to_string()));
                pairs.push((AMBIENT_NORMALS.to_string(), "title".to_string()));
            }
        }
        if self.read_bounce {
            pairs.push((READ_BOUNCE.to_string(), "1".to_string()));
        }
        if self.skip_bink {
            pairs.push((SKIP_BINK.to_string(), "1".to_string()));
        }
        match rt {
            RtMode::Hardware => {
                // Hardware ray tracing (DXR 1.1).
                pairs.push(("VICTORY_HW_RT".to_string(), "1".to_string()));
                pairs.push(("VICTORY_COMMIT_FLOOR_MB".to_string(), "512".to_string()));
                pairs.push(("VICTORY_MEMORY_FLOOR_MB".to_string(), "256".to_string()));
            }
            RtMode::Software => {
                // Software ray tracing (aligned with F1 `DARNER_MENU_RT=software`).
                pairs.push(("VICTORY_BVH_BUILDER".to_string(), "1".to_string()));
            }
            RtMode::Off => {
                // Force traversal miss when RT is off (aligned with Darner `play::SETTINGS`).
                pairs.push((BVH_MISS.to_string(), "1".to_string()));
                if self.bvh_stub {
                    // Skip unused XboxBvhBuilder builds when RT is off.
                    pairs.push((BVH_STUB.to_string(), "1".to_string()));
                }
            }
        }
        // (Ported from VIctory-NVIDIA) Frame generation.
        match framegen {
            FrameGen::Off => {}
            FrameGen::Auto | FrameGen::Fsr3 => {
                let fsr_val = if self.pc_fsr4 { "4" } else { "1" };
                pairs.push((FSR_FRAMEGEN.to_string(), fsr_val.to_string()));
                if !dlss_upscaling
                    && !pairs
                        .iter()
                        .any(|(k, _)| k == "DARNER_PC_FSR" || k == "VICTORY_PC_FSR")
                {
                    // AMD / Intel GPUs use PC FidelityFX (`DARNER_PC_FSR=1`) for upscaling + FSR 3.1 / 4 FG.
                    pairs.push(("DARNER_PC_FSR".to_string(), "1".to_string()));
                }
                pairs.push((FRAMEGEN_X.to_string(), "2".to_string()));
                // Keep parallel submission enabled on Darner FSR 3.
                pairs.push((ASYNC_SUBMIT.to_string(), "1".to_string()));
                pairs.push((RELAY.to_string(), "2".to_string()));
                // `DARNER_TEX_PARK_LESS_MB` is set by `session::make_plan`.
            }
            FrameGen::Dlss | FrameGen::Dlss3x | FrameGen::Dlss4x => {
                pairs.push((FRAMEGEN.to_string(), "1".to_string()));
                pairs.push((
                    FRAMEGEN_X.to_string(),
                    framegen.multiplier().unwrap_or(2).to_string(),
                ));
                // MFG Unlocker is added selectively by `session::make_plan` based on detected GPU capability.
                // DLSS FG requires the relay submission line (`THIN=1` + `ASYNC_SUBMIT=1` + `RELAY=2`).
                pairs.push((THIN.to_string(), "1".to_string()));
                pairs.push((ASYNC_SUBMIT.to_string(), "1".to_string()));
                pairs.push((RELAY.to_string(), "2".to_string()));
                // `VICTORY_STREAMLINE_DIR` is resolved in `make_plan`.
            }
        }
        // DLSS upscaling is required whenever FG is on; otherwise it follows the user's pick.
        let upscaling = self.upscaling_on(framegen, dlss_upscaling);
        if upscaling {
            if !pairs.iter().any(|(k, _)| k == DLSS) {
                pairs.push((DLSS.to_string(), "1".to_string()));
            }
            pairs.push((DLSS_MODE.to_string(), self.dlss_mode.value().to_string()));
        }
        // DLSS model preset (`default` omits the variable).
        if self.dlss_preset != DlssPreset::Default {
            pairs.push((DLSS_PRESET.to_string(), self.dlss_preset.value().to_string()));
        }
        // Select Series X render path (`RENDER_1080P` / `NATIVE_1440P` / default 4K).
        if self.console == Console::SeriesX
            && let Some((_, height)) = self.size()
        {
            if height <= 1080 && !upscaling {
                pairs.push((RENDER_1080P.to_string(), "1".to_string()));
            } else if height <= 1440 {
                pairs.push((NATIVE_1440P.to_string(), "1".to_string()));
            }
        }
        // FPS cap via `FRAME_INTERVAL_US` (matches `play --fps`).
        if self.fps_cap != FpsCap::Unlimited {
            let us = (1_000_000.0 / f64::from(self.fps_cap.value())).round() as u32;
            pairs.push((FRAME_INTERVAL_US.to_string(), us.to_string()));
        }
        // Native 4K (no upscaling or DLAA) needs enlarged RT heap and scene pool budgets to avoid +0x2219650 crash.
        let native_4k = self.console == Console::SeriesX
            && self.size().is_some_and(|(_, height)| height >= 2160)
            && (!upscaling || self.dlss_mode == DlssMode::Dlaa);
        if native_4k {
            pairs.push(("VICTORY_RT_HEAP_MB".to_string(), "8000".to_string()));
            pairs.push(("VICTORY_SCENE_POOL_MB".to_string(), "1600".to_string()));
        }
        // Render repair overrides (user's manual overrides still apply afterward).
        if self.serial_translate {
            pairs.push((THIN.to_string(), "0".to_string()));
        }
        if self.eager_textures {
            pairs.push((LAZY_TEXTURES.to_string(), "0".to_string()));
        }
        // Leave pipeline priority/wait timeout at Darner's native defaults (LOWEST + PIPELINE_BOOST).
        // Disable warmup self-restart for non-interactive launches.
        pairs.push((WARMUP_RESTART.to_string(), "0".to_string()));
        pairs
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// Texture LOD Bias exposes exactly the 20 F1 menu entries: 3 special modes + 17 fixed steps.
    #[test]
    fn mip_bias_has_exactly_the_twenty_menu_steps() {
        assert_eq!(MipBiasStep::ALL.len(), 17, "fixed offset steps");
        assert_eq!(MipBias::ALL.len(), 3, "Off / Auto / Auto-Soft");
        assert_eq!(MipBiasStep::ALL.len() + MipBias::ALL.len(), 20, "20 total steps");

        // Starts at -3.00, step 0.25, ends at +1.00.
        for (i, step) in MipBiasStep::ALL.iter().enumerate() {
            let want = -3.0 + 0.25 * i as f32;
            let got: f32 = step.value().parse().expect("numeric step must parse");
            assert!(
                (got - want).abs() < 0.001,
                "{step:?}: expected {want}, got {got}"
            );
        }
        assert_eq!(MipBiasStep::ALL[0].value(), "-3");
        assert_eq!(MipBiasStep::ALL[16].value(), "1");
    }

    /// Every step round-trips cleanly and special modes are not treated as numbers.
    #[test]
    fn mip_bias_values_roundtrip() {
        for step in MipBiasStep::ALL {
            let mode = MipBias::Offset(step);
            assert_eq!(MipBias::from_value(mode.value()), mode, "{step:?}");
            // Accept leading `+` as well as compact engine output.
            let plus = format!("+{}", step.value()).replace("+-", "-");
            assert_eq!(MipBias::from_value(&plus), mode, "{plus}");
        }
        for mode in MipBias::ALL {
            if mode != MipBias::Off {
                assert_eq!(MipBias::from_value(mode.value()), mode, "{mode:?}");
            }
        }
        // Empty string means Off, matching engine `parse("")`.
        assert_eq!(MipBias::from_value(""), MipBias::Off);
        assert_eq!(MipBias::from_value("  AUTO  "), MipBias::Auto);
        // Non-0.25 steps fall back to Off to match engine behavior.
        assert_eq!(MipBias::from_value("-0.13"), MipBias::Off);
    }

    /// Reflex values match the three branches of `saved("DARNER_REFLEX")`.
    #[test]
    fn reflex_values_match_the_engine_branches() {
        assert_eq!(ReflexMode::Off.value(), "", "Off is empty string in engine");
        assert_eq!(ReflexMode::On.value(), "on");
        assert_eq!(ReflexMode::Boost.value(), "boost");
        for mode in ReflexMode::ALL {
            assert_eq!(ReflexMode::from_value(mode.value()), mode, "{mode:?}");
            assert!(!mode.label().trim().is_empty());
        }
        // Unrecognized values fall back to Off.
        assert_eq!(ReflexMode::from_value("nonsense"), ReflexMode::Off);
    }

    /// UI language only exposes locale tags actually shipped in `locales/`.
    #[test]
    fn ui_language_tags_are_the_ones_the_engine_ships() {
        assert_eq!(UiLanguage::Auto.value(), "auto");
        assert_eq!(UiLanguage::ZhCn.value(), "zh-CN");
        assert_eq!(UiLanguage::En.value(), "en");
        for lang in UiLanguage::ALL {
            assert_eq!(UiLanguage::from_value(lang.value()), lang, "{lang:?}");
        }
        // Case-insensitive and `zh` shorthand parse cleanly.
        assert_eq!(UiLanguage::from_value("zh-cn"), UiLanguage::ZhCn);
        assert_eq!(UiLanguage::from_value("zh"), UiLanguage::ZhCn);
        assert_eq!(UiLanguage::from_value("EN"), UiLanguage::En);
        assert_eq!(UiLanguage::from_value("fr"), UiLanguage::Auto);
    }

    /// Only 2x fits comfortably on <= 8 GB cards; 3x/4x warns about 0x887A0007 hangs.
    #[test]
    fn only_two_times_fits_an_eight_gigabyte_card() {
        let eight = 8u64 << 30;
        let sixteen = 16u64 << 30;

        // 8 GB: allow 2x, warn on 3x/4x.
        assert!(multiplier_fits_card(eight, FrameGen::Dlss));
        assert!(multiplier_fits_card(eight, FrameGen::Fsr3));
        assert!(multiplier_fits_card(eight, FrameGen::Off));
        assert!(!multiplier_fits_card(eight, FrameGen::Dlss3x));
        assert!(!multiplier_fits_card(eight, FrameGen::Dlss4x));

        // 12 / 16 GB: allow all multipliers.
        for big in [12u64 << 30, sixteen] {
            for fg in FrameGen::ALL {
                assert!(multiplier_fits_card(big, fg), "{fg:?} should fit on {big} bytes");
            }
        }

        // Unknown VRAM (0): allow all multipliers.
        for fg in FrameGen::ALL {
            assert!(multiplier_fits_card(0, fg), "{fg:?} should be allowed when VRAM is unknown");
        }

        // Boundary: exact 9 GiB counts as 8 GB tier; +1 byte moves above it.
        assert!(!multiplier_fits_card(EIGHT_GB_VRAM_CEIL, FrameGen::Dlss4x));
        assert!(multiplier_fits_card(EIGHT_GB_VRAM_CEIL + 1, FrameGen::Dlss4x));
    }

    /// 3x/4x return a warning hint on 8 GB cards; 2x/Auto/Off stay neutral.
    #[test]
    fn four_and_six_times_warn_on_an_eight_gigabyte_card() {
        for fast in [FrameGen::Dlss3x, FrameGen::Dlss4x] {
            let (text, warn) = fast.eight_gb_hint();
            assert!(warn, "{fast:?} should show a warning");
            assert!(text.contains("2x"), "{text}");
        }
        for steady in [FrameGen::Dlss, FrameGen::Fsr3, FrameGen::Auto, FrameGen::Off] {
            let (text, warn) = steady.eight_gb_hint();
            assert!(!warn, "{steady:?} should not warn");
            assert!(!text.is_empty());
        }
    }

    /// Native 4K (without upscaling) raises the hardcoded RT heap and scene pool budgets.
    #[test]
    fn native_4k_raises_the_titles_memory_budgets() {
        let native = LaunchOptions {
            resolution: Resolution::P2160,
            dlss_mode: DlssMode::Off,
            ..LaunchOptions::default()
        };
        let pairs = native.env_pairs_with(FrameGen::Off, true);
        let get = |name: &str| {
            pairs
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.as_str())
        };
        assert_eq!(get("VICTORY_RT_HEAP_MB"), Some("8000"));
        assert_eq!(get("VICTORY_SCENE_POOL_MB"), Some("1600"));

        // With upscaling enabled, internal render is below 4K so budgets stay untouched.
        let upscaled = LaunchOptions {
            resolution: Resolution::P2160,
            ..LaunchOptions::default()
        };
        let pairs = upscaled.env_pairs_with(FrameGen::Off, true);
        assert!(!pairs.iter().any(|(key, _)| key == "VICTORY_RT_HEAP_MB"), "{pairs:?}");
    }

    /// DLAA renders at native resolution, emits `dlaa`, and enlarges 4K budgets.
    #[test]
    fn dlaa_is_native_and_gets_the_bigger_budget() {
        let options = LaunchOptions {
            resolution: Resolution::P2160,
            dlss_mode: DlssMode::Dlaa,
            ..LaunchOptions::default()
        };
        assert!(options.upscaling_on(FrameGen::Off, true), "DLAA counts as upscaling on");
        let pairs = options.env_pairs_with(FrameGen::Off, true);
        let get = |name: &str| {
            pairs
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.as_str())
        };
        assert_eq!(get(DLSS), Some("1"));
        assert_eq!(get(DLSS_MODE), Some("dlaa"));
        assert_eq!(get("VICTORY_RT_HEAP_MB"), Some("8000"), "native 4K needs enlarged RT heap");
        assert_eq!(get("VICTORY_SCENE_POOL_MB"), Some("1600"));
    }

    /// DLAA drops FSR 3 FG (incompatible in engine) while preserving DLSS FG.
    #[test]
    fn dlaa_drops_fsr_frame_generation_only() {
        let options = LaunchOptions {
            dlss_mode: DlssMode::Dlaa,
            ..LaunchOptions::default()
        };
        let fsr = options.env_pairs_with(FrameGen::Fsr3, true);
        assert!(
            !fsr.iter().any(|(key, _)| key == FSR_FRAMEGEN),
            "DLAA should not emit FSR 3 FG: {fsr:?}"
        );
        let dlss_fg = options.env_pairs_with(FrameGen::Dlss, true);
        assert!(
            dlss_fg.iter().any(|(key, value)| key == FRAMEGEN && value == "1"),
            "DLSS FG should remain enabled: {dlss_fg:?}"
        );
    }

    /// Ultrawide detection covers custom 21:9/32:9 sizes without catching 16:10 or 16:9.
    #[test]
    fn ultrawide_outputs_are_recognised() {
        let custom = |width, height| LaunchOptions {
            resolution: Resolution::Custom,
            custom_width: width,
            custom_height: height,
            ..LaunchOptions::default()
        };
        assert!(custom(5120, 1440).is_ultrawide(), "32:9 should count as ultrawide");
        assert!(custom(3440, 1440).is_ultrawide(), "21:9 should count as ultrawide");
        assert!(!custom(2560, 1440).is_ultrawide(), "16:9 is not ultrawide");
        assert!(!custom(3840, 2160).is_ultrawide(), "4K 16:9 is not ultrawide");
        assert!(!custom(1920, 1200).is_ultrawide(), "16:10 is not ultrawide");
        let preset = LaunchOptions {
            resolution: Resolution::P1440,
            ..LaunchOptions::default()
        };
        assert!(!preset.is_ultrawide());
    }

    /// Ocean read-back must remain on so boats float and swimming works.
    #[test]
    fn the_ocean_read_back_stays_on() {
        let pairs = LaunchOptions::default().env_pairs_with(FrameGen::Off, false);
        let value = pairs
            .iter()
            .rev()
            .find(|(k, _)| k == TEXTURE_BACK)
            .map(|(_, v)| v.as_str());
        assert_eq!(value, Some("1"), "{pairs:?}");
    }

    /// Ambient stand-in yields automatically whenever ray tracing is enabled.
    #[test]
    fn the_ambient_stand_in_yields_to_ray_tracing() {
        // Default keeps camera/normal overrides off to prevent dark-area flicker.
        let plain = LaunchOptions::default().env_pairs_with(FrameGen::Off, false);
        assert!(
            plain.iter().any(|(k, v)| k == AMBIENT && v == "0.8"),
            "ambient stand-in should stay on when RT is off: {plain:?}"
        );
        assert!(plain.iter().any(|(k, _)| k == AMBIENT_AIR), "{plain:?}");
        assert!(
            !plain.iter().any(|(k, _)| k == AMBIENT_CAMERA || k == AMBIENT_NORMALS),
            "camera/normal overrides should be off by default: {plain:?}"
        );

        // Emitted when explicitly enabled.
        let precise = LaunchOptions {
            ambient_precise: true,
            ..LaunchOptions::default()
        }
        .env_pairs_with(FrameGen::Off, false);
        assert!(
            precise.iter().any(|(k, _)| k == AMBIENT_CAMERA),
            "should emit AMBIENT_CAMERA when enabled: {precise:?}"
        );
        assert!(precise.iter().any(|(k, _)| k == AMBIENT_NORMALS), "{precise:?}");

        let rt = LaunchOptions {
            raytracing: true,
            ambient_precise: true,
            ..LaunchOptions::default()
        }
        .env_pairs_with(FrameGen::Off, false);
        assert!(
            rt.iter().any(|(k, v)| k == AMBIENT && v == "0"),
            "ambient must be 0 when RT is on: {rt:?}"
        );
        assert!(
            !rt.iter().any(|(k, _)| k == AMBIENT_AIR
                || k == AMBIENT_CAMERA
                || k == AMBIENT_NORMALS),
            "auxiliary ambient vars must be omitted when RT is on: {rt:?}"
        );
        assert!(rt.iter().any(|(k, _)| k == "VICTORY_HW_RT"), "{rt:?}");
        // Saved checkbox is preserved when RT is turned back off.
        let back = LaunchOptions {
            raytracing: false,
            ..LaunchOptions::default()
        }
        .env_pairs_with(FrameGen::Off, false);
        assert!(back.iter().any(|(k, v)| k == AMBIENT && v == "0.8"), "{back:?}");
    }

    /// Upstream .30.02 benchmark group must reach the environment on the `run` path too.
    #[test]
    fn the_bench_group_reaches_the_environment() {
        let pairs = LaunchOptions::default().env_pairs_with(FrameGen::Off, false);
        for (key, value) in BENCH_GROUP {
            assert!(
                pairs.iter().any(|(k, v)| k == key && v == value),
                "{key}={value} missing from environment: {pairs:?}"
            );
        }
        // Excluded intentionally: CARD_ALL is RAM-gated, UNIFIED_BACK was reverted upstream.
        assert!(!pairs.iter().any(|(k, _)| k == CARD_ALL), "{pairs:?}");
        assert!(!pairs.iter().any(|(k, _)| k == "VICTORY_UNIFIED_BACK"), "{pairs:?}");
    }

    /// `texture_first` defaults on; sampled marks stay off across all VRAM tiers on Darner.
    #[test]
    fn texture_first_picks_the_upstream_values() {
        assert!(LaunchOptions::default().texture_first, "defaults to Darner native 24 ms / catch-up on");
        let opts = LaunchOptions::default();
        assert!(!opts.engine_features.for_vram(8 * 1024 * 1024 * 1024));
        assert!(!opts.engine_features.for_vram(16 * 1024 * 1024 * 1024));
    }

    /// Shadow quality maps to 1/2/3; Auto switches from Low to High at 12 GB VRAM.
    #[test]
    fn shadow_quality_follows_the_card() {
        let gb = 1024u64 * 1024 * 1024;
        assert_eq!(ShadowQuality::Low.level(8 * gb), 1);
        assert_eq!(ShadowQuality::Medium.level(8 * gb), 2);
        assert_eq!(ShadowQuality::High.level(8 * gb), 3);
        assert_eq!(ShadowQuality::Auto.level(8 * gb), 1, "8 GB uses Low");
        assert_eq!(ShadowQuality::Auto.level(11 * gb), 1);
        assert_eq!(ShadowQuality::Auto.level(12 * gb), 3, "12 GB+ uses High");
        assert_eq!(ShadowQuality::Auto.level(24 * gb), 3);
    }

    /// Env pair format must match `VICTORY_SETTINGS_SET=0x188:0x1`.
    #[test]
    fn shadow_quality_pair_writes_the_settings_field() {
        let (key, value) = ShadowQuality::High.pair(8 * 1024 * 1024 * 1024);
        assert_eq!(key, "VICTORY_SETTINGS_SET");
        assert_eq!(value, "0x188:0x3");
        let (_, auto_low) = ShadowQuality::Auto.pair(8 * 1024 * 1024 * 1024);
        assert_eq!(auto_low, "0x188:0x1");
    }

    /// Remaining `play` SETTINGS entries must also reach the `run` path environment.
    #[test]
    fn the_rest_of_the_play_table_reaches_the_environment() {
        let pairs = LaunchOptions::default().env_pairs_with(FrameGen::Off, false);
        for (key, value) in PLAY_REST {
            assert!(
                pairs.iter().any(|(k, v)| k == key && v == value),
                "{key}={value} missing from environment: {pairs:?}"
            );
        }
        // Key anti-flicker guards explicitly verified.
        for key in [
            "VICTORY_NAN_SCRUB",
            "VICTORY_PRELUDE_UPLOADS",
            "VICTORY_SHOW_NEW_LATER",
            "VICTORY_POOL_SMALL",
            "VICTORY_LEVELS_ON_DEMAND",
            "VICTORY_EARLY_DEPTH",
            "VICTORY_TABLED_REREAD",
        ] {
            assert!(pairs.iter().any(|(k, _)| k == key), "{key} missing: {pairs:?}");
        }
    }

    /// CARD_ALL is only enabled on systems with 24 GB+ RAM.
    #[test]
    fn card_all_waits_for_enough_system_memory() {
        assert!(!card_all_for(0));
        assert!(!card_all_for(16));
        assert!(card_all_for(24));
        assert!(card_all_for(64));
    }

    #[test]
    fn the_defaults_set_full_hd_and_a_borderless_window() {
        let pairs = LaunchOptions::default().env_pairs();
        // Default display mode and borderless fullscreen.
        assert!(
            pairs.iter().any(|(k, v)| k == DISPLAY_MODE && v == "1920x1080"),
            "{pairs:?}"
        );
        assert_eq!(
            pairs.iter().find(|(k, _)| k == FULLSCREEN).map(|(_, v)| v.as_str()),
            Some("1")
        );
        // Do not override legacy Vice-Tay pipeline wait/priority vars.
        for key in ["VICTORY_PIPELINE_WAIT_MS", "VICTORY_PIPELINE_LOWEST", "VICTORY_SCREEN_WAIT_MS"] {
            assert!(!pairs.iter().any(|(k, _)| k == key), "{key} should not be overridden: {pairs:?}");
        }
    }

    #[test]
    fn every_choice_maps_to_its_variable() {
        let options = LaunchOptions {
            preset: Preset::Quality,
            resolution: Resolution::P1440,
            window: WindowMode::Borderless,
            keyboard: Keyboard::Azerty,
            log: LogLevel::Debug,
            ..LaunchOptions::default()
        };
        let pairs = options.env_pairs();
        let get = |name: &str| {
            pairs
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.as_str())
        };
        assert_eq!(get(DISPLAY_MODE), Some("2560x1440"));
        assert_eq!(get(LOG), Some("debug"));
        assert_eq!(get("VICTORY_CARD_WINDOWS_MB"), Some("0"));
        assert_eq!(get("VICTORY_TEXTURE_STAGE_MB"), Some("192"));
    }

    #[test]
    fn the_overlay_toggle_drives_the_frame_rate_line() {
        let options = LaunchOptions {
            overlay: false,
            ..LaunchOptions::default()
        };
        let pairs = options.env_pairs();
        let get = |name: &str| {
            pairs
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.as_str())
        };
        assert_eq!(get(FPS_LINE), Some("0"));
        // On by default: omit the var so the engine shows the FPS line.
        assert!(LaunchOptions::default().overlay);
        assert!(!LaunchOptions::default()
            .env_pairs()
            .iter()
            .any(|(k, _)| k == FPS_LINE));
    }

    #[test]
    fn auto_picks_the_generator_the_card_can_run() {
        // RTX 40/50 -> DLSS FG; others -> FSR 3 FG.
        assert_eq!(FrameGen::Auto.resolved(true), FrameGen::Dlss);
        assert_eq!(FrameGen::Auto.resolved(false), FrameGen::Fsr3);
        // Explicit selections stay unchanged.
        assert_eq!(FrameGen::Fsr3.resolved(true), FrameGen::Fsr3);
        assert_eq!(FrameGen::Dlss.resolved(false), FrameGen::Dlss);
        assert!(FrameGen::ALL.contains(&FrameGen::Auto));
    }

    #[test]
    fn mfg_mode_policy_covers_rtx_20_30_40_50_and_manual_overrides() {
        // RTX 20/30: always enable MFG for DLSS FG.
        assert!(MfgMode::Auto.resolve(FrameGen::Dlss, true, false, false));
        assert!(MfgMode::Auto.resolve(FrameGen::Dlss3x, true, false, false));
        assert!(MfgMode::Auto.resolve(FrameGen::Dlss4x, true, false, false));
        assert!(!MfgMode::Auto.resolve(FrameGen::Fsr3, true, false, false));
        assert!(!MfgMode::Auto.resolve(FrameGen::Off, true, false, false));

        // RTX 40: native at 2x, MFG for 3x/4x.
        assert!(!MfgMode::Auto.resolve(FrameGen::Dlss, true, true, false));
        assert!(MfgMode::Auto.resolve(FrameGen::Dlss3x, true, true, false));
        assert!(MfgMode::Auto.resolve(FrameGen::Dlss4x, true, true, false));

        // RTX 50: native multi-frame, MFG off.
        assert!(!MfgMode::Auto.resolve(FrameGen::Dlss, true, true, true));
        assert!(!MfgMode::Auto.resolve(FrameGen::Dlss3x, true, true, true));
        assert!(!MfgMode::Auto.resolve(FrameGen::Dlss4x, true, true, true));

        // Manual overrides.
        assert!(MfgMode::On.resolve(FrameGen::Dlss, true, true, false));
        assert!(MfgMode::On.resolve(FrameGen::Dlss4x, true, true, true));
        assert!(!MfgMode::On.resolve(FrameGen::Fsr3, true, false, false));
        assert!(!MfgMode::On.resolve(FrameGen::Dlss, false, false, false));
        assert!(!MfgMode::Off.resolve(FrameGen::Dlss, true, false, false));
        assert!(!MfgMode::Off.resolve(FrameGen::Dlss4x, true, true, false));
    }

    #[test]
    fn resolve_framegen_enforces_smooth_motion_mutex_and_amd_pc_fsr() {
        // NVIDIA + Smooth Motion: DLSS FG resolves to Off; FSR 3 is unaffected.
        let sm_dlss = LaunchOptions {
            smooth_motion: true,
            framegen: FrameGen::Dlss4x,
            ..LaunchOptions::default()
        };
        assert_eq!(resolve_framegen(&sm_dlss, true, true, false), FrameGen::Off);

        let sm_auto_40 = LaunchOptions {
            smooth_motion: true,
            framegen: FrameGen::Auto,
            ..LaunchOptions::default()
        };
        assert_eq!(resolve_framegen(&sm_auto_40, true, true, false), FrameGen::Off);
        // RTX 30 Auto resolves to FSR 3, which does not conflict with Smooth Motion.
        assert_eq!(resolve_framegen(&sm_auto_40, true, false, false), FrameGen::Fsr3);

        // AMD / Intel (dlss_upscaling=false): FSR 3 and Auto remain active.
        let amd_fsr = LaunchOptions {
            framegen: FrameGen::Fsr3,
            ..LaunchOptions::default()
        };
        assert_eq!(resolve_framegen(&amd_fsr, false, false, false), FrameGen::Fsr3);
        let amd_off = LaunchOptions {
            framegen: FrameGen::Off,
            ..LaunchOptions::default()
        };
        assert_eq!(resolve_framegen(&amd_off, false, false, false), FrameGen::Off);

        // AMD FSR 3 env vars: emit DARNER_PC_FSR=1 and VICTORY_FSR_FRAMEGEN=1 (or 4 when pc_fsr4=true).
        let amd_pairs = amd_fsr.env_pairs_with(FrameGen::Fsr3, false);
        assert!(amd_pairs.iter().any(|(k, v)| k == "DARNER_PC_FSR" && v == "1"));
        assert!(amd_pairs.iter().any(|(k, v)| k == FSR_FRAMEGEN && v == "1"));
        let amd_fsr4 = LaunchOptions {
            framegen: FrameGen::Fsr3,
            pc_fsr4: true,
            ..LaunchOptions::default()
        };
        let amd_pairs4 = amd_fsr4.env_pairs_with(FrameGen::Fsr3, false);
        assert!(amd_pairs4.iter().any(|(k, v)| k == "DARNER_PC_FSR" && v == "1"));
        assert!(amd_pairs4.iter().any(|(k, v)| k == FSR_FRAMEGEN && v == "4"));
    }

    /// Sampled marks (`SAMPLED_MARKS`) default off across all tiers on Darner.
    #[test]
    fn engine_features_follow_vram() {
        assert!(!EngineFeatures::Auto.for_vram(8 * 1024 * 1024 * 1024));
        assert!(!EngineFeatures::Auto.for_vram(0), "unknown VRAM defaults off");
        assert!(!EngineFeatures::Auto.for_vram(12 * 1024 * 1024 * 1024));
        assert!(!EngineFeatures::Auto.for_vram(16 * 1024 * 1024 * 1024));
        assert!(EngineFeatures::On.for_vram(0), "explicit On enables it");
        assert!(!EngineFeatures::Off.for_vram(24 * 1024 * 1024 * 1024));
    }

    /// Darner texture detail tiers and transient target aliasing switch.
    #[test]
    fn darner_texture_detail_and_alias_targets_work() {
        assert_eq!(TextureDetail::Auto.env_value(8 * 1024 * 1024 * 1024), Some("medium"));
        assert_eq!(TextureDetail::Auto.env_value(12 * 1024 * 1024 * 1024), None);
        assert_eq!(TextureDetail::Auto.env_value(0), None);
        assert_eq!(TextureDetail::Medium.env_value(16 * 1024 * 1024 * 1024), Some("medium"));
        assert_eq!(TextureDetail::Full.env_value(8 * 1024 * 1024 * 1024), None);

        // ALIAS_TARGETS=2 defaults off; emits "2" when enabled.
        let off = LaunchOptions::default().env_pairs_with(FrameGen::Off, true);
        assert!(!off.iter().any(|(k, _)| k == ALIAS_TARGETS));
        assert!(off.iter().any(|(k, v)| k == "VICTORY_TEX_PARK" && v == "1"));
        assert!(!off.iter().any(|(k, _)| k == "VICTORY_UAV_FOLD"));

        let on = LaunchOptions {
            alias_targets: true,
            ..LaunchOptions::default()
        }
        .env_pairs_with(FrameGen::Off, true);
        assert!(on.iter().any(|(k, v)| k == ALIAS_TARGETS && v == "2"));

        // BVH_STUB=1 defaults on when RT is off; omitted when disabled or RT is on.
        assert!(off.iter().any(|(k, v)| k == BVH_STUB && v == "1"));
        let stub_off = LaunchOptions {
            bvh_stub: false,
            raytracing: false,
            ..LaunchOptions::default()
        }
        .env_pairs_with(FrameGen::Off, true);
        assert!(!stub_off.iter().any(|(k, _)| k == BVH_STUB));
        let stub_with_rt = LaunchOptions {
            bvh_stub: true,
            raytracing: true,
            ..LaunchOptions::default()
        }
        .env_pairs_with(FrameGen::Off, true);
        assert!(!stub_with_rt.iter().any(|(k, _)| k == BVH_STUB));
    }

    #[test]
    fn only_rtx_40_and_50_take_dlss_frame_generation() {
        assert!(!dlss_framegen_capable("NVIDIA GeForce RTX 3070"));
        assert!(!dlss_framegen_capable("NVIDIA GeForce RTX 2080 Ti"));
        assert!(dlss_framegen_capable("NVIDIA GeForce RTX 4060 Laptop GPU"));
        assert!(dlss_framegen_capable("NVIDIA GeForce RTX 4070 SUPER"));
        assert!(dlss_framegen_capable("NVIDIA GeForce RTX 5080"));
    }

    #[test]
    fn an_nvidia_card_upscales_with_dlss_whatever_the_generator() {
        let options = LaunchOptions {
            framegen: FrameGen::Auto,
            ..LaunchOptions::default()
        };
        let pairs = options.env_pairs_with(FrameGen::Fsr3, true);
        let get = |name: &str| {
            pairs
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.as_str())
        };
        assert_eq!(get(DLSS), Some("1"));
        // Default Quality preset.
        assert_eq!(get(DLSS_MODE), Some("quality"));
        // FSR 3 env var remains present when FSR generates frames.
        assert_eq!(get(FSR_FRAMEGEN), Some("1"));
        // Turning FG off keeps upscaling enabled.
        let off = options.env_pairs_with(FrameGen::Off, true);
        assert!(
            off.iter().any(|(k, v)| k == DLSS && v == "1"),
            "disabling FG should not disable upscaling: {off:?}"
        );
        // If upscaling is turned off while FG stays on, force upscaling back on.
        let manual = LaunchOptions {
            dlss_mode: DlssMode::Off,
            ..LaunchOptions::default()
        };
        let manual = manual.env_pairs_with(FrameGen::Fsr3, true);
        assert!(
            manual.iter().any(|(k, v)| k == DLSS && v == "1"),
            "upscaling must be forced on when FG is active: {manual:?}"
        );
        // Both off: omit both vars.
        let neither = manual_with_no_framegen();
        assert!(
            !neither.iter().any(|(k, _)| k == DLSS || k == DLSS_MODE),
            "{neither:?}"
        );
        // Non-NVIDIA GPUs never emit DLSS vars.
        let no_dlss = options.env_pairs_with(FrameGen::Fsr3, false);
        assert!(!no_dlss.iter().any(|(k, _)| k == DLSS || k == DLSS_MODE), "{no_dlss:?}");
    }

    /// Both upscaling and frame generation off (true native render).
    fn manual_with_no_framegen() -> Vec<Pair> {
        let options = LaunchOptions {
            dlss_mode: DlssMode::Off,
            framegen: FrameGen::Off,
            ..LaunchOptions::default()
        };
        options.env_pairs_with(FrameGen::Off, true)
    }

    /// Enabling every switch at once still yields one consistent env table without empty values.
    #[test]
    fn every_switch_at_once_still_makes_one_sane_table() {
        let options = LaunchOptions {
            preset: Preset::Tuned,
            resolution: Resolution::P1080,
            window: WindowMode::Borderless,
            framegen: FrameGen::Dlss4x,
            texture: TextureQuality::High,
            sharpen: Sharpen::Crisp,
            dlss_mode: DlssMode::Quality,
            dlss_preset: DlssPreset::K,
            fps_cap: FpsCap::Sixty,
            console: Console::SeriesX,
            serial_translate: true,
            eager_textures: true,
            raytracing: true,
            mouse_keyboard: true,
            engine_features: EngineFeatures::On,
            clean_memory: true,
            warm_first: true,
            smooth_motion: true,
            log: LogLevel::Debug,
            ..LaunchOptions::default()
        };
        let pairs = options.env_pairs_with(FrameGen::Dlss4x, true);
        assert!(!pairs.is_empty());
        for (key, value) in &pairs {
            assert!(
                key.starts_with("VICTORY_") || key.starts_with("DARNER_"),
                "{key}"
            );
            assert!(!value.trim().is_empty(), "{key} is empty");
        }
        // Both `VICTORY_SHARPEN` and `VICTORY_DLSS` must be present.
        assert!(pairs.iter().any(|(k, v)| k == SHARPEN && v == "0.70"), "{pairs:?}");
        assert!(pairs.iter().any(|(k, v)| k == DLSS && v == "1"), "{pairs:?}");
        // Upscaling and sharpen must not receive contradictory values.
        for key in [DLSS, DLSS_MODE, SHARPEN] {
            let values: Vec<&str> = pairs
                .iter()
                .filter(|(k, _)| k == key)
                .map(|(_, v)| v.as_str())
                .collect();
            assert!(
                values.len() <= 1 || values.windows(2).all(|w| w[0] == w[1]),
                "{key} received conflicting values: {values:?}"
            );
        }
    }

    #[test]
    fn the_render_repairs_are_switches_of_their_own() {
        let options = LaunchOptions {
            serial_translate: true,
            eager_textures: true,
            ..LaunchOptions::default()
        };
        let pairs = options.env_pairs();
        let last = |name: &str| {
            pairs
                .iter()
                .rev()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.as_str())
        };
        assert_eq!(last(THIN), Some("0"));
        assert_eq!(last(LAZY_TEXTURES), Some("0"));
        // Defaults keep parallel translation on (`THIN=1`) and lazy textures unchanged.
        let defaults = LaunchOptions::default().env_pairs();
        let def_last = |name: &str| {
            defaults
                .iter()
                .rev()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.as_str())
        };
        assert_eq!(def_last(THIN), Some("1"));
        assert!(!defaults.iter().any(|(k, _)| k == LAZY_TEXTURES), "{defaults:?}");
        // Darner FSR 3 keeps parallel submission enabled and explicitly sets 2x.
        let fsr = LaunchOptions {
            framegen: FrameGen::Fsr3,
            ..LaunchOptions::default()
        }
        .env_pairs();
        assert!(
            !fsr.iter().any(|(k, v)| k == THIN && v == "0"),
            "Darner FSR 3 should not force THIN=0: {fsr:?}"
        );
        assert!(
            fsr.iter().any(|(k, v)| k == FRAMEGEN_X && v == "2"),
            "FSR 3 should emit 2x multiplier: {fsr:?}"
        );
    }

    /// Darner parallel submission flags, Series X render paths, controls, and auto-flush.
    #[test]
    fn darner_perf_path_and_controls_reach_environment() {
        // 1080p without DLSS -> RENDER_1080P=1; 1440p -> NATIVE_1440P=1; 4K -> neither.
        let amd_1080 = LaunchOptions {
            resolution: Resolution::P1080,
            console: Console::SeriesX,
            ..LaunchOptions::default()
        }
        .env_pairs_with(FrameGen::Off, false);
        assert!(amd_1080.iter().any(|(k, v)| k == RENDER_1080P && v == "1"));
        assert!(!amd_1080.iter().any(|(k, _)| k == NATIVE_1440P));
        // Core Darner submission relay vars must all be present.
        for key in [
            "VICTORY_THIN",
            "VICTORY_JOIN_PARTS",
            "VICTORY_RELAY",
            "VICTORY_RELAY_COPY",
            "VICTORY_WIDE_BACK",
            "VICTORY_INDIRECT_WINDOW",
            "VICTORY_UPLOAD_AHEAD",
            "VICTORY_SHOW_AFTER",
            "VICTORY_MAP_THREADS",
            "VICTORY_TEXTURE_NO_WAIT",
        ] {
            assert!(amd_1080.iter().any(|(k, _)| k == key), "{key} missing");
        }
        let amd_1440 = LaunchOptions {
            resolution: Resolution::P1440,
            console: Console::SeriesX,
            ..LaunchOptions::default()
        }
        .env_pairs_with(FrameGen::Off, false);
        assert!(amd_1440.iter().any(|(k, v)| k == NATIVE_1440P && v == "1"));
        assert!(!amd_1440.iter().any(|(k, _)| k == RENDER_1080P));
        let amd_4k = LaunchOptions {
            resolution: Resolution::P2160,
            console: Console::SeriesX,
            ..LaunchOptions::default()
        }
        .env_pairs_with(FrameGen::Off, false);
        assert!(!amd_4k.iter().any(|(k, _)| k == NATIVE_1440P || k == RENDER_1080P));

        // Controls and auto-flush defaults vs custom values.
        assert!(amd_1080.iter().any(|(k, v)| k == IME_ENGLISH && v == "1"));
        assert!(!amd_1080.iter().any(|(k, _)| k == AUTO_FLUSH), "on by default, omit 0");
        let custom = LaunchOptions {
            controls_mode: ControlsMode::DualSense,
            vehicle_auto_center: true,
            map_key_speed: MapKeySpeed::Fast,
            ime_english: false,
            auto_flush: false,
            fps_cap: FpsCap::Sixty,
            ..LaunchOptions::default()
        }
        .env_pairs_with(FrameGen::Off, false);
        assert!(custom.iter().any(|(k, v)| k == CONTROLS && v == "dualsense"));
        assert!(custom.iter().any(|(k, v)| k == VEHICLE_AUTO_CENTER && v == "1"));
        assert!(custom.iter().any(|(k, v)| k == KEY_STICK_MENU && v == "0.75"));
        assert!(!custom.iter().any(|(k, _)| k == IME_ENGLISH));
        assert!(custom.iter().any(|(k, v)| k == AUTO_FLUSH && v == "0"));
        assert!(custom.iter().any(|(k, v)| k == FRAME_INTERVAL_US && v == "16667"));
    }

    #[test]
    fn quality_is_exactly_mains_quality_set() {
        let quality = Preset::Quality.overrides();
        let expected: Vec<Pair> = jiangche_core::run::QUALITY
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect();
        assert_eq!(quality, expected);
        assert_eq!(quality.len(), 3);
    }

    /// Ray tracing uses hardware DXR 1.1 (`VICTORY_HW_RT=1`) without `VICTORY_BVH_BUILDER`.
    #[test]
    fn raytracing_is_the_hardware_one() {
        let rt = LaunchOptions {
            raytracing: true,
            ..LaunchOptions::default()
        };
        let pairs = rt.env_pairs_with(FrameGen::Off, false);
        assert!(pairs.iter().any(|(k, v)| k == "VICTORY_HW_RT" && v == "1"), "{pairs:?}");
        assert!(!pairs.iter().any(|(k, _)| k == "VICTORY_BVH_BUILDER"), "{pairs:?}");
        assert!(!pairs.iter().any(|(k, _)| k == "VICTORY_BVH_MISS"), "{pairs:?}");
        // Default off: omit RT flags and include VICTORY_BVH_MISS=1.
        let off = LaunchOptions::default();
        let pairs = off.env_pairs_with(FrameGen::Off, false);
        assert!(!pairs.iter().any(|(k, _)| k == "VICTORY_HW_RT"), "{pairs:?}");
        assert!(!pairs.iter().any(|(k, _)| k == "VICTORY_BVH_BUILDER"), "{pairs:?}");
        assert!(pairs.iter().any(|(k, v)| k == "VICTORY_BVH_MISS" && v == "1"), "{pairs:?}");
    }

    /// Frame generation caps texture budget at 80% to leave ~20% headroom on the card.
    #[test]
    fn frame_generation_keeps_a_fifth_of_the_card() {
        let get = |options: &LaunchOptions, framegen| {
            options
                .env_pairs_with(framegen, true)
                .into_iter()
                .filter(|(key, _)| key == TEXTURE_ROOM)
                .last()
                .map(|(_, value)| value.parse::<u32>().expect("a number"))
        };
        // 12 GB tier stays at 80%.
        let twelve = LaunchOptions {
            preset: Preset::Safe12,
            ..LaunchOptions::default()
        };
        assert_eq!(get(&twelve, FrameGen::Off), Some(80));
        assert_eq!(get(&twelve, FrameGen::Dlss), Some(80));
        assert_eq!(get(&twelve, FrameGen::Dlss4x), Some(80));
        // 16 GB+ tier drops from 92% to 80% when FG is on.
        let sixteen = LaunchOptions {
            preset: Preset::Safe16,
            ..LaunchOptions::default()
        };
        assert_eq!(get(&sixteen, FrameGen::Off), Some(92));
        assert_eq!(get(&sixteen, FrameGen::Dlss), Some(80));
        // 8 GB tier stays at Darner's default 80%.
        let eight = LaunchOptions {
            preset: Preset::Safe8,
            ..LaunchOptions::default()
        };
        assert_eq!(get(&eight, FrameGen::Dlss), Some(80));
        // Explicit Save VRAM (70%) is never raised to 80%.
        let save = LaunchOptions {
            preset: Preset::Safe12,
            texture: TextureQuality::Save,
            ..LaunchOptions::default()
        };
        assert_eq!(get(&save, FrameGen::Dlss), Some(70));
        // Unchanged with FG off.
        assert_eq!(get(&save, FrameGen::Off), Some(70));
    }

    /// Explicit texture budget selection overrides the preset.
    #[test]
    fn the_texture_choice_wins_over_the_preset() {
        let mut options = LaunchOptions {
            texture: TextureQuality::High,
            ..LaunchOptions::default()
        };
        let pairs = options.env_pairs_with(FrameGen::Off, false);
        assert!(
            pairs
                .iter()
                .any(|(key, value)| key == TEXTURE_ROOM && value == "86"),
            "High = 86%"
        );
        options.texture = TextureQuality::Ultra;
        let pairs = options.env_pairs_with(FrameGen::Off, false);
        assert!(pairs.iter().any(|(key, value)| key == TEXTURE_ROOM && value == "92"));
        // Auto follows preset without emitting an override.
        options.texture = TextureQuality::Auto;
        let pairs = options.env_pairs_with(FrameGen::Off, false);
        assert!(!pairs.iter().any(|(key, _)| key == TEXTURE_ROOM));
    }

    #[test]
    fn the_8_gb_preset_cuts_the_card_reserves_below_the_profiles() {
        let pairs = Preset::LowVram.overrides();
        let get = |name: &str| {
            pairs
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.parse::<u32>().expect("a number"))
        };
        let profile = |name: &str| {
            jiangche_core::run::TUNED
                .iter()
                .find(|(k, _)| *k == name)
                .map(|(_, v)| v.parse::<u32>().expect("a number"))
                .expect("in the tuned set")
        };
        for name in ["VICTORY_CARD_WINDOWS_MB", "VICTORY_CARD_BUFFERS_MB"] {
            let low = get(name).expect("set by the preset");
            assert!(
                low < profile(name),
                "{name}: {low} is not below the profile"
            );
        }
        // `VICTORY_TEXTURE_MAX_SIZE` is no longer emitted because this engine ignores it.
        assert_eq!(get("VICTORY_TEXTURE_MAX_SIZE"), None);
        // The texture room is not in the tuned set any more: the preset sits below VIctory's default (90).
        assert!(get("VICTORY_TEXTURE_ROOM_PERCENT").expect("set by the preset") < 90);
        assert!(Preset::ALL.contains(&Preset::LowVram));
    }

    #[test]
    fn the_12_gb_preset_sits_between_fast_and_the_8_gb_one() {
        let value = |preset: Preset, name: &str| {
            preset
                .overrides()
                .into_iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.parse::<u32>().expect("a number"))
                .expect("set by the preset")
        };
        let fast = |name: &str| {
            jiangche_core::run::TUNED
                .iter()
                .find(|(k, _)| *k == name)
                .map(|(_, v)| v.parse::<u32>().expect("a number"))
                .expect("in the tuned set")
        };
        for name in ["VICTORY_CARD_WINDOWS_MB", "VICTORY_CARD_BUFFERS_MB"] {
            let mid = value(Preset::MidVram, name);
            // Fast's windows are 1024 MB too, since the Vice-Tay set: the buffers carry the difference.
            assert!(mid <= fast(name), "{name}: {mid} is above Fast");
            assert!(
                mid > value(Preset::LowVram, name),
                "{name}: {mid} is not above 8 GB"
            );
        }
        // 12 GB tier also omits the unread `VICTORY_TEXTURE_MAX_SIZE`.
        assert!(
            !Preset::MidVram
                .overrides()
                .iter()
                .any(|(k, _)| k == "VICTORY_TEXTURE_MAX_SIZE"),
            "12 GB tier should not emit unread texture max size"
        );
        assert!(Preset::ALL.contains(&Preset::MidVram));
    }

    #[test]
    fn a_custom_size_is_checked_against_victorys_bounds() {
        let mut options = LaunchOptions {
            resolution: Resolution::Custom,
            custom_width: 1366,
            custom_height: 768,
            // Windowed here so that the nothing-set check below stays about the size alone.
            window: WindowMode::Windowed,
            ..LaunchOptions::default()
        };
        assert_eq!(options.size(), Some((1366, 768)));
        options.custom_width = 100;
        assert_eq!(options.size(), None);
        assert!(!options.env_pairs().iter().any(|(k, _)| k == DISPLAY_MODE));
        options.custom_width = 1366;
        options.custom_height = 5000;
        assert!(!options.custom_valid());
    }

    #[test]
    fn the_legend_shows_the_keys_of_the_layout() {
        assert_eq!(Keyboard::Azerty.move_keys(), "Z Q S D");
        assert_eq!(Keyboard::Qwerty.move_keys(), "W A S D");
        assert!(Keyboard::Auto.move_keys().contains("AZERTY"));
        assert!(Keyboard::Qwertz.shoulder_keys().contains("Y C"));
    }

    /// Names the launcher offers that the **old** Vice-Tay tree in `third_party/victory` does not
    /// read. `third_party` is not the engine we ship any more (that one is `vn-src`, the upstream
    /// `play` line): `VICTORY_FPS_LINE` is read there (`host/menu.rs`), it is only missing from the
    /// stale tree this test can see. `VICTORY_TEXTURE_MAX_SIZE` is read by neither.
    const UNREAD_BY_VICE_TAY: [&str; 14] = [
        "VICTORY_FPS_LINE",
        // Read only in the newer base's `victory-hle/src/modules/icon.rs`.
        "VICTORY_ICON",
        // Darner native NIS sharpening (absent in legacy `third_party/victory`).
        "VICTORY_SHARPEN",
        // Darner texture detail and transient target aliasing (mapped to `DARNER_*`).
        "VICTORY_TEXTURE_QUALITY",
        "VICTORY_ALIAS_TARGETS",
        // Ported from Foxhound PR #418 (empty BVH build stub).
        "VICTORY_BVH_STUB",
        // Darner native render paths, frame interval, controls, and auto-flush.
        "VICTORY_NATIVE_1440P",
        "VICTORY_RENDER_1080P",
        "VICTORY_FRAME_INTERVAL_US",
        "VICTORY_CONTROLS",
        "VICTORY_VEHICLE_AUTO_CENTER",
        "VICTORY_KEY_STICK_MENU",
        "VICTORY_IME_ENGLISH",
        "VICTORY_AUTO_FLUSH",
    ];

    #[test]
    fn every_variable_an_option_names_exists_in_victorys_sources() {
        let victory = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("third_party")
            .join("victory")
            .join("crates");
        if !victory.is_dir() {
            return;
        }
        let mut sources = String::new();
        collect_rs(&victory, &mut sources);
        let preset_names: Vec<String> = Preset::Quality
            .overrides()
            .into_iter()
            .chain(Preset::LowVram.overrides())
            .chain(Preset::MidVram.overrides())
            .map(|(k, _)| k)
            .collect();
        for name in ENV_NAMES
            .iter()
            .copied()
            .chain(preset_names.iter().map(String::as_str))
        {
            if UNREAD_BY_VICE_TAY.contains(&name) {
                continue;
            }
            assert!(
                sources.contains(&format!("\"{name}\"")),
                "{name} is read nowhere in third_party/victory"
            );
        }
    }

    fn collect_rs(dir: &Path, into: &mut String) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect_rs(&path, into);
            } else if path.extension().is_some_and(|e| e == "rs")
                && let Ok(text) = std::fs::read_to_string(&path)
            {
                into.push_str(&text);
            }
        }
    }
    #[test]
    fn the_display_size_follows_the_resolution() {
        let display = |resolution| {
            LaunchOptions {
                resolution,
                ..LaunchOptions::default()
            }
            .env_pairs()
            .into_iter()
            .find(|(k, _)| k == DISPLAY_MODE)
            .map(|(_, v)| v)
        };
        assert_eq!(display(Resolution::P1080).as_deref(), Some("1920x1080"));
        assert_eq!(display(Resolution::P720).as_deref(), Some("1280x720"));
        assert_eq!(display(Resolution::P900).as_deref(), Some("1600x900"));
        // Default omits DISPLAY_MODE so the engine chooses.
        assert_eq!(display(Resolution::Default), None);
    }

    #[test]
    fn a_new_launcher_plays_in_full_hd() {
        let pairs = LaunchOptions::default().env_pairs();
        assert!(
            pairs.iter().any(|(k, v)| k == DISPLAY_MODE && v == "1920x1080"),
            "{pairs:?}"
        );
    }

    #[test]
    fn ambient_modes_and_read_bounce_emit_expected_darner_vars() {
        let hold = LaunchOptions {
            ambient: true,
            ambient_mode: AmbientMode::Hold,
            read_bounce: true,
            ..LaunchOptions::default()
        };
        let pairs = hold.env_pairs_with(FrameGen::Off, true);
        let get = |k: &str| pairs.iter().rev().find(|(key, _)| key == k).map(|(_, v)| v.as_str());
        assert_eq!(get("DARNER_AMBIENT"), Some("0.8"));
        assert_eq!(get(AMBIENT_HOLD), Some("0.6"));
        assert_eq!(get(READ_BOUNCE), Some("1"));

        let constant = LaunchOptions {
            ambient: true,
            ambient_mode: AmbientMode::Constant,
            ..LaunchOptions::default()
        };
        let pairs = constant.env_pairs_with(FrameGen::Off, true);
        let get = |k: &str| pairs.iter().rev().find(|(key, _)| key == k).map(|(_, v)| v.as_str());
        assert_eq!(get("DARNER_AMBIENT"), Some("constant:0.3"));
        assert_eq!(get(AMBIENT), Some("constant:0.3"));
        assert_eq!(get(AMBIENT_HOLD), None);
        assert_eq!(get(READ_BOUNCE), None);
    }

    /// Only NIS remains: legacy `cas` deserializes cleanly and normalizes to `Nis`.
    #[test]
    fn the_sharpener_is_always_nis() {
        assert_eq!(Sharpener::ALL, [Sharpener::Nis], "only one option exposed");
        assert_eq!(Sharpener::Cas.normalized(), Sharpener::Nis, "legacy value normalizes to NIS");
        assert_eq!(Sharpener::Nis.normalized(), Sharpener::Nis);
        assert_eq!(Sharpener::Cas.env_value(), "", "never emit cas");
        assert_eq!(Sharpener::default(), Sharpener::Nis);
        let old: Sharpener = serde_json::from_str("\"cas\"").expect("legacy value must deserialize");
        assert_eq!(old.normalized(), Sharpener::Nis);
    }

    /// Graphics heap twin requires Windows 11 24H2 (build 26100+) and a real GPU upload heap.
    #[test]
    fn the_heap_twin_needs_windows_11_24h2_and_a_real_upload_heap() {
        let yes = Ok(true);
        let no = Ok(false);
        let unknown = Err("no device".to_string());

        assert!(!heap_twin_ok(None, yes.clone()), "off when build is unknown");
        assert!(!heap_twin_ok(Some(22_631), yes.clone()), "Win11 23H2 lacks upload heap support");
        assert!(!heap_twin_ok(Some(26_099), yes.clone()), "build below 26100 rejected");
        assert!(heap_twin_ok(Some(26_100), yes.clone()), "24H2 + upload heap allowed");
        assert!(heap_twin_ok(Some(26_200), yes.clone()));
        assert!(heap_twin_ok(Some(27_000), yes), "newer builds allowed");

        assert!(!heap_twin_ok(Some(26_100), no.clone()), "24H2 without upload heap rejected");
        assert!(!heap_twin_ok(Some(27_000), no), "newer build without upload heap rejected");
        assert!(!heap_twin_ok(Some(26_100), unknown), "unknown probe result stays off");

        assert_eq!(WIN_11_24H2_BUILD, 26_100, "matches engine resource::SHARE_FROM_BUILD");
    }

    /// Heap twin is omitted unless explicitly enabled.
    #[test]
    fn the_heap_twin_is_not_sent_unless_asked() {
        let opts = LaunchOptions::default();
        assert!(!opts.heap_twin, "off by default");
        let pairs = opts.env_pairs_with(FrameGen::Off, true);
        assert!(
            !pairs.iter().any(|(k, _)| k == HEAP_TWIN),
            "should not emit VICTORY_HEAP_TWIN by default"
        );

        let mut on = LaunchOptions::default();
        on.heap_twin = true;
        let pairs = on.env_pairs_with(FrameGen::Off, true);
        assert!(
            pairs
                .iter()
                .any(|(k, v)| k == HEAP_TWIN && v == "1"),
            "emit 1 when enabled"
        );
    }

    /// Frame generation always uses upstream's 2300 MB `DARNER_TEX_PARK_LESS_MB` value.
    #[test]
    fn every_card_with_framegen_uses_the_upstream_tex_park_less_mb() {
        let vram_8g = 8u64 << 30;
        let vram_12g = 12u64 << 30;
        for vram in [0, vram_8g, vram_12g] {
            assert_eq!(tex_park_less_mb_for(vram, FrameGen::Off), None, "no reservation when FG is off");
            for fg in [FrameGen::Dlss, FrameGen::Dlss3x, FrameGen::Dlss4x, FrameGen::Fsr3, FrameGen::Auto] {
                assert_eq!(
                    tex_park_less_mb_for(vram, fg),
                    Some("2300"),
                    "{vram} bytes VRAM + {fg:?} should use upstream 2300"
                );
            }
        }
    }
}
