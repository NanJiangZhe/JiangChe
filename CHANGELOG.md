# Changelog

## v5.2.2 (2026-12-24)

Upgraded to VODKA v0.9.2 engine base with fresh 4-round multi-scene PGO (Fat-LTO + cgu=16, shader-cache safe).

### Engine & Stability

- **VODKA v0.9.2 merge (243 files updated)**: Persistent window placement (`windowplace`), DualSense Bluetooth/USB haptics & adaptive triggers upgrade, unified input-driven button prompts, controller remapping backend, and frame cadence improvements.
- **DLSS 5 VRAM pressure backoff fix**: Extended `RELAPSE_FRAMES` to `600` (`skuza/vodka#132`) to stop repeated pause/rebuild loops under sustained memory pressure.
- **250 Hz input polling preserved**: Kept `4 ms` `THREAD_PRIORITY_ABOVE_NORMAL` input polling thread without `title_thread` pinning.
- **Reduced log spam**: Downgraded `LARP_RR_RAW_STAMP_VERDICT` from `INFO` to `DEBUG` (eliminates ~50 MB/hour of redundant log output).

### Packaging

- Updated PE binary version metadata (`VS_FIXEDFILEINFO` and strings) across engine, launcher, and installer to `5.2.2.0`.

## v5.2.1 (2026-12-31b)

Upgraded to VODKA v0.9.1 engine base with adaptive hardware tuning, Raw Reflections UI gating, 250 Hz input polling fix, optional performance shader pack, and keybind/process reliability fixes (4-round Fat-LTO PGO, shader-cache safe).

### Engine & Graphics

- **VODKA v0.9.1 merge (227 upstream commits)**: Script guard, DirectStorage shield, target-view reset, cull-first scheduling, and 6 updated local-shadow / road replacement shaders.
- **Mip & streaming optimizations**: Lock-free upload readback (PR #4448), AVX2 non-temporal streaming loads (PR #4969, `LARP_MIPS_AVX2_STREAM`), and early background CPU mip recording (`LARP_MIP_EARLY`).
- **Raw Reflections (`raw_reflections`)**: Synced bidirectionally via `settings.ini` and strictly gated on NVIDIA RTX + DLSS Super Resolution + Ray Reconstruction.
- **Optional performance shader pack (`bin\shader-replace-perf`)**: Rebased cleanly onto v0.9.1 (all 197 compiled DXIL files match); disabled by default.

### Launcher & Reliability

- **Input polling thread (`gameinput.rs`)**: Halved polling interval from `8 ms` to `4 ms` (`250 Hz`), removed `title_thread()` affinity pinning, and raised thread priority to `THREAD_PRIORITY_ABOVE_NORMAL` so saturated 6-core CPUs (`95-98%` load) no longer stall key-release or steering updates.
- **Three-state ReBAR Direct Heap (`LARP_HEAP_DIRECT`)**: `Auto` enables direct writes on NVIDIA/Intel (cuts `prep_ms` significantly in testing) while keeping AMD off to prevent TDR.
- **16 GB RAM DirectStorage cap**: Automatically tightens BCPack/ZLIB caps to `4 GB / 1024 MB` on <=16 GB RAM systems to reduce paging spikes.
- **Unified native keybinds**: Bumped config schema to `8` (defaults back to native VODKA KBM so F1 and `bindings.ini` remapping work), fixed case-insensitive `bindings.ini` overwrite bug, and separated F1 (`bindings.ini`) vs F9 (`truekeys.ini`) UI controls.
- **Stale process cleanup**: Automatically terminates leftover `JiangCheEngine.exe` / `JiangCheVI.exe` / `larp.exe` processes before launch to prevent `os error 32` cache and NR session lock conflicts.

## v5.2.0 (2026-12-31a)

Upgraded to VODKA v0.9.0 engine base with 6 source-verified fixes, crash guards, 4-round Fat-LTO PGO, and a pure open-source launcher layout.

### Engine & Graphics

- **Headlight shadow ripples (`D16_S8` bias)**: Scaled `DepthBias` by 256x when 16-bit depth is hosted as 24-bit (`LARP_D16_BIAS=0` disables).
- **DLSS FG camera mode (`LARP_FG_CAMERA`)**: Defaults to `projection` (identity clip-to-clip matrices) to reduce fast-pan ghosting; set `real` for legacy CPU camera behavior.
- **XeSS FG stutter collapse fix**: Skips `xellSleep` by default (`LARP_XELL_SLEEP=1` re-enables), requires 2 consecutive valid frames before resuming, and enables before tagging resources.
- **AMD night building window barrier (`LARP_AMD_NIGHT_BARRIER`)**: Orders UAV writes after `CS_DistanceWindowEmissivesCulling` (`a1f6cdf8874960a9`) on AMD GPUs only (default on).
- **Anti-`0x80000003` pool guards**: Ported `jobpool` 4x scaling (`LARP_JOBPOOL_SCALE`) and `poolfull` soft-empty return (`LARP_POOL_EMPTY_SOFT`).
- **12 GB VRAM sharpness & anti-OOM guard (`LARP_VRAM_GUARD`)**: Holds FG-reserve excursions at level 1 on >=11 GiB cards while jumping straight to level 3/4 at 98%/99% on 10-14 GiB cards.
- **Hotkeys & Version Alignment**: Changed default `panel_key` from `F9` to `F2`, fixed stale `F9`/`F10` hints in `locales/en.json`, and updated engine/F3/launcher/installer metadata to `v5.2.0 (2026-12-31a)`.

### Pure Open-Source Launcher

- Removed the Co-op tab and all `revived*` code, removed all built-in trainers and built-in mods, removed anti-tamper handshakes and update files — only the **Custom Mods** manager remains.
- Default engine language switched cleanly to `en-US` and removed hardcoded `LARP_RAIN_FIX=1` env lock.

## v5.1.5 (2026-12-30b)

Targeted fixes for output resolution launch overrides and Series X upscaler defaults.

### Fixes

- **Output Resolution (`LARP_RESOLUTION`)**: Fixed 2K / 4K / 720p / 900p selections falling back to `1080p`. Because VODKA 0.8.1 treats `resolution` as an `at_launch()` option and ignores `settings.ini`, `write_larp_switches()` now emits `LARP_RESOLUTION` for all non-default resolutions (mapping `900p` to `1664x936`).
- **Direct-Launch Resolution Fallback (`settings.rs`)**: Restored reading `resolution = WxH` from `settings.ini` when `LARP_RESOLUTION` is unset, preventing Series X from falling back to native 4K (`3840x2160`) when launching the engine executable directly.
- **Series X Upscaler Defaults (`advice.rs`)**: Aligned Series X recommendations with VODKA 0.8.1's `50%` baseline to prevent over-scaling regressions (`12 GB` tier → `Performance`, `16 GB` tier → `Balanced`, `20 GB+` tier → `Quality` instead of forcing native `DLAA`).
- **Descriptor Capture Guard (`draw.rs`)**: Restored the empty-slice early return in `TableSnapshot::capture_halves()` to skip no-op descriptor reads. (Raw-deflate fallback remains opt-in via `LARP_RAW_DEFLATE_FALLBACK=1` to preserve strict zlib Adler-32 retry and cache integrity.)

## v5.1.4 (2026-12-30a)

English Special Edition built for clean source distribution and GitHub Releases.

### Highlights

- **Engine Core (VODKA 0.8.1 base + targeted fixes)**
  - Compiled for `x86-64-v3` with PGO tuning options.
  - Restored hidden-window `WM_WINDOWPOSCHANGING` intercept (`LARP_PRELOAD_HIDDEN=1`) for headless shader precompilation.
  - Streamline now initializes unconditionally on NVIDIA gameplay devices when XeSS FG is disabled, fixing DLSS Frame Generation showing `Unavailable` in F1 and allowing instant in-game toggling without restarting.
- **Desktop Launcher & Startup Sequence**
  - Fixed Launcher-to-F1 (`settings.ini`) desync: launching now pulls newer F1 edits first and merges all launcher-managed keys back into `settings.ini` (preserving unmanaged F1 keys); `frame_generation = default` now pulls back cleanly as `Off`.
  - Restored the original `splash` startup animation.
  - Frame generation backend and generator override now default cleanly to **Auto** without being overwritten when pulling `menu_style.ini`.
  - Direct-engine launch automatically syncs selected trainer module state before generating `larp-switches.ini`.
- **Display & Ultrawide Aspect-Ratio Fixes**
  - Fixed 32:9, 21:9, and 16:10 aspect-ratio cropping caused by DPI-unaware borderless watcher conflicts (`borderless_fullscreen = false` in `uw-options.ini`).
  - Added `5120x1440`, `3840x1600`, and `2560x1080` presets plus custom `WxH` fallback in `unlisted_resolution()`.
- **Single-File Installer (`JiangChe-Setup-v5.1.4.exe`)**
  - Standalone pure-Rust + egui installer with streaming `zstd` overlay payload and 32-byte `JCVIINST` trailer + SHA-256 verification.
  - Windows 11 native DWM rounded corners, automatic window centering, and UAC-aware `ShellExecuteW` app launch / folder open.
  - Lossless overwrite upgrade: preserves saves, user `.ini` files, logs, custom mods, and user tracks; updates enabled `mods\*.dll` and `bin\dxgi.dll` in place.
  - Normalized directory picker: choosing a drive root (e.g. `E:\`) automatically appends `\JiangChe`.
  - Lightweight `Uninstall.exe` stub (strips appended payload to save ~450 MB per installation).
