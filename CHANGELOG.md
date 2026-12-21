# Changelog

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
