# JiangChe

**[Latest Release (v5.2.2)](https://github.com/NanJiangZhe/JiangChe/releases/tag/v5.2.2)** · **[Changelog](CHANGELOG.md)** · **[License (GPL-3.0-or-later)](LICENSE)**

**JiangChe** is a high-performance Windows x64 fork of `larp` / `VODKA`, an Xbox Series compatibility layer, paired with a standalone pure-Rust Liquid-Glass desktop launcher and single-file installer. It runs a user-supplied Xbox Series title on PC with focused improvements to frame pacing, VRAM stability, hybrid CPU scheduling, ultrawide support, and setup simplicity.

> **Disclaimer:** This **source repository** contains no original game files, game code, game assets, saves, shader caches, copyrighted audio, or proprietary SDK binaries. The standalone Windows installer (`JiangChe-Setup-v5.2.2.exe`) attached to GitHub Releases bundles redistributable runtime libraries (`D3D12` Agility SDK, NVIDIA Streamline / DLSS, AMD FidelityFX FSR, Intel XeSS / XeLL, and SDL3) for zero-setup launch. Supply your own legal copy of the Xbox Series title. This project is independent of any game developer or publisher.

## Requirements

- **Operating System:** Windows 10 (2004 / 19041+) or Windows 11 (x64)
- **CPU:** `x86-64-v3` CPU with AVX2 support (adaptive worker scaling enabled for hybrid P/E-core architectures)
- **GPU:** Direct3D 12 GPU and driver supporting Enhanced Barriers, Shader Model 6.6, Resource Binding Tier 3 (direct descriptor indexing), and 32-lane wave operations (DXR required for hardware ray tracing)
- **Memory / VRAM:** 8 GB+ VRAM recommended (dedicated SSD strongly recommended for streaming and shader caches)

## GPU & Upscaling / Frame Generation Matrix

| GPU Vendor / Family | Upscalers | Frame Generation | Low Latency | Status |
| --- | --- | --- | --- | --- |
| **NVIDIA RTX 20 / 30 / 40 / 50** | DLSS, FSR 3, XeSS, Game Default (TAAU) | DLSS FG (2×–4×; native on RTX 40/50, Streamline/MFG path on RTX 20/30), FSR 3 FG, XeSS FG | Reflex / XeLL | Primary tested |
| **AMD Radeon RX 6000 / 7000 / 9000** | FSR 3, XeSS, Game Default (TAAU) | FSR 3 FG, XeSS FG | Anti-Lag 2 / XeLL | Experimental (RDNA 2+) |
| **Intel Arc** | XeSS, FSR 3, Game Default (TAAU) | XeSS FG (2×–4×), FSR 3 FG | XeLL | Supported |

- Single unified engine (`JiangCheEngine.exe`) automatically adapts to NVIDIA, AMD, and Intel GPUs.
- Streamline initializes unconditionally on NVIDIA gameplay devices when XeSS FG is disabled, enabling instant in-game DLSS Frame Generation toggling without restarting.
- Frame generation backend and generator override default cleanly to **Auto**.

## Quick Start

1. Download `JiangChe-Setup-v5.2.2.exe` and `SHA256SUMS.txt` from the [v5.2.2 Release](https://github.com/NanJiangZhe/JiangChe/releases/tag/v5.2.2).
2. Verify the installer SHA-256 hash in PowerShell:
   ```powershell
   Get-FileHash -Algorithm SHA256 .\JiangChe-Setup-v5.2.2.exe
   ```
3. Run `JiangChe-Setup-v5.2.2.exe`, choose your destination folder (drive roots such as `E:\` automatically append `\JiangChe`), and click **Install Now**.
   - Existing installations are detected as **Lossless Upgrade**: saves (`data\`), user `.ini` configurations, logs, custom mods, and user tracks are preserved automatically.
   - Legacy portable `data\` folders are safely migrated into `Documents\JiangChe\data` without deleting the original files.
   - `Uninstall.exe` strips the appended payload to reclaim ~450 MB per installation.
4. Click **Launch JiangChe** (or use the Desktop / Start Menu shortcut), select your game directory, optionally run background shader precompilation, and press **Play**.

## Key Features & Optimizations

- **`x86-64-v3` & 4-round PGO engine core (VODKA v0.9.1 base):** Includes script guard, DirectStorage shield, Raw Reflections (`raw_reflections`, gated on NVIDIA RTX + DLSS + RR), three-state ReBAR Direct Heap (`LARP_HEAP_DIRECT`), optional `shader-replace-perf` pack, `D16_S8` depth-bias scaling (`LARP_D16_BIAS`), DLSS FG Projection camera mode (`LARP_FG_CAMERA`), XeSS FG resume hysteresis, AMD night window flicker barrier (`LARP_AMD_NIGHT_BARRIER`), `jobpool` / `poolfull` anti-`0x80000003` crash guards, and 12 GB VRAM anti-blur + anti-OOM protection (`LARP_VRAM_GUARD`).
- **Maximum Purity Open-Source Build:** Zero built-in trainers, zero built-in mods, zero co-op tab, zero anti-tamper handshakes, and zero update checkers — only the **Custom Mods** manager is included. Updates are installed cleanly by overwriting with a newer setup executable.
- **Instant DLSS Frame Generation toggling:** Unconditional Streamline initialization on NVIDIA gameplay devices (when XeSS FG is off) fixes F1 showing `Unavailable` and removes the need to restart after changing FG settings.
- **Reliable Launcher-to-F1 sync:** Launching pulls any newer F1 (`settings.ini`) changes first, then merges all launcher-managed keys back while preserving 100+ unmanaged F1 keys; `frame_generation = default` syncs back cleanly as `Off`.
- **Ultrawide & aspect-ratio fixes:** Added `5120x1440`, `3840x1600`, and `2560x1080` presets plus custom `WxH` fallback and disabled the conflicting DPI-unaware borderless watcher (`borderless_fullscreen = false` in `uw-options.ini`).
- **VRAM & driver stability:** Ownership rollback on high-pressure heap allocations, `ReadNow` mip readback fence lifetime fixes, DXCache probe SRW deadlock mitigation, and driver-version gating (`< 580.00`) for DLSS Ray Reconstruction preset F.
- **Headless silent shader warmup:** Hidden-window `SWP_SHOWWINDOW` intercept keeps precompilation strictly headless without flashing the game window.
- **Pure-Rust Liquid-Glass Launcher & Installer:** Zero external runtime requirements (no WebView2 needed), embedded fonts, OpenGL-to-DX12 automatic fallback, original `splash` startup animation, DWM rounded corners, and UAC-aware launch.

## In-Game Overlays & Shortcuts

| Shortcut | Action |
| --- | --- |
| **F1** | Open / close in-game Settings menu (Graphics, Display, Controls, Key bindings, Advanced) |
| **F2** | Toggle compact FPS & frame time overlay |
| **F3** | Toggle dual-column full performance & VRAM pool overlay |
| **F7** | Toggle first-person view (experimental) |
| **F8** | Immediately trim idle VRAM |
| **Alt+Enter** | Toggle borderless fullscreen |

## Verification (`v5.2.0 / 2026-12-31a`)

- Automated checks passed: `larp-gpu` (149 passed), `larp-game settings` (17 passed), `larp-hle settings` (105 passed), `jobpool`/`poolfull` (12 passed), and `jiangche-launcher` English tests.
- Strict source & payload gates: zero CJK characters, zero privacy leaks, zero anti-tamper handshakes, zero bundled trainers/mods/update checkers.

## Troubleshooting & Environment Variables

Restart the game after changing an environment variable.

| Variable | Effect |
| --- | --- |
| `LARP_DATA_DIR` | Override active data directory (saves and `settings.ini`) |
| `LARP_CACHE_DIR` | Override active shader cache directory |
| `LARP_RESOLUTION` | Override output resolution (e.g. `3440x1440`, `5120x1440`) |
| `LARP_ULTRAWIDE=1` | Enable built-in Ultrawide aspect-ratio & HUD fixes |
| `LARP_D16_BIAS=0` | Disable `D16_S8` depth-bias scaling (headlight shadow ripple fix) |
| `LARP_FG_CAMERA=real` | Switch DLSS FG camera mode from `projection` (default) back to CPU `real` |
| `LARP_XELL_SLEEP=1` | Re-enable `xellSleep` inside XeSS Frame Generation |
| `LARP_AMD_NIGHT_BARRIER=0` | Disable AMD nighttime window-visibility barrier |
| `LARP_VRAM_GUARD=0` | Disable 10-14 GiB anti-OOM pressure thresholds (98%/99%) |
| `LARP_PRELOAD_HIDDEN=1` | Keep shader precompilation window strictly hidden |
| `LARP_HITCH_MS=100` | Log frames of 100 ms or longer (`0` disables hitch logs) |
| `LARP_BG_ECORES=0` | Disable efficiency-core background scheduling on hybrid CPUs |
| `LARP_LAZY_PIPELINES=1` | Skip full pipeline list replay at startup (saves RAM/time, may hitch on first visit) |

## Building from Source

Requires Rust 1.88+ (MSVC toolchain on Windows).

### Compatibility Engine (`engine/`)

```powershell
cd engine
$env:RUSTFLAGS = "-C target-cpu=x86-64-v3"
cargo build --release -p larp --bin vodka
```

### Desktop Launcher & Installer (`launcher/`)

```powershell
cd launcher
cargo test -p jiangche-launcher --bin jiangche-launcher -- about::tests larp_direct::tests
cargo test -p jiangche-installer
cargo build --release -p jiangche-launcher
cargo build --release -p jiangche-installer
```

## Layout

- `engine/` — Windows x64 Xbox Series compatibility layer (Rust / D3D12)
- `launcher/` — Standalone desktop launcher (`jiangche-launcher`), CLI (`jiangche-core`), input bridge (`jiangche-mnk`), and single-file zstd installer (`jiangche-installer`)
- `release/` — Local release output directory (gitignored; contains `JiangChe-Setup-*.exe` and `SHA256SUMS.txt` for GitHub Releases)

## Credits & License

Built upon the open-source work of:

- **`larp` / `larpcity/larp`** — Core Xbox Series compatibility layer foundation
- **`VODKA`** ([skuza-oss/vodka](https://github.com/skuza-oss/vodka)) — v0.9.0 engine base, performance benchmarks, and runtime tooling
- **`anyxboxx`** — Original pure-Rust / egui launcher skeleton
- **`Darner`** (TrustNo1 and contributors) — Mouse & keyboard controls, menu hooks, and post-processing toggles
- **`VI-Ultrawide`** (outcome) — Built-in ultrawide and arbitrary-resolution patches
- **`MFG-Unlocker`** (dashdogy) — Multi-frame generation support on RTX 20/30/40
- **`larp-more-better`**, **`PengVIn`**, **`GIMZZY`**, and community contributors

Licensed under the **GNU General Public License v3.0 or later (GPL-3.0-or-later)** — see [LICENSE](LICENSE).
