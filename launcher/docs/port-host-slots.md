# Port: Host Slot Layer + Sampled-First Eviction (upstream VIctory-NVIDIA)

Goal: port the host descriptor slot model from upstream `descriptor/host.rs` and
`slot_evict` from `resource.rs` into this repository, then wire up `sampled.rs`,
so 8 GB cards do not drop draws or miss textures while streaming in new areas.

Upstream references (extracted):
- `D:/Build/vn-src-nvidia/VIctory-NVIDIA-main/crates/victory-gpu/src/descriptor/host.rs`
- Same directory: `sampled.rs`, `resource.rs`
- Key commits: `d7c2d8a` (393,216 dynamic slots), `739f8339` (sampled-first + `slot_evict` fix)

Current state: this repository's `resource.rs` has no `slot_evict` / `room_line` / `slot_plan`,
and `HostHeap` has no slot numbering; `descriptor/host.rs` only has `DYNAMIC`, `PORTABLE_VIEWS`,
and `dynamic_slots()`. This is therefore a **structural port**, not a small patch.

## Steps

1. `descriptor/host.rs`
   - Align the budget algorithm with `dynamic_slots_for(count, null, requested)` (keeping our `PORTABLE_VIEWS`).
   - Port the `HostHeap` slot model: `evictable_slots`, `evict_slots`, `slots_showing`, `tabled_out`.
   - First make sure `cargo build -p victory` passes; behavior can stay on the old path (switch off by default).

2. `sampled.rs`
   - Port `MARKS`/`PARTS`/`TAKEN` and `sampled_lately(index, frames)`.
   - Record marks by slot index when binding sampled resources in `draw.rs` (`VICTORY_SAMPLED_MARKS=1`).

3. `resource.rs`
   - Wire up `slot_evict(video, idle_ms, frames)`: when `over_budget`, use `evict_idle_ms=3000`
     and `protect_ms=10000`; align high/low watermarks with `room_line`; release TEXTURES before
     taking slots to avoid an AB-BA deadlock with `HostHeap::mirror`.
   - Use `sampled_lately` to push recently sampled textures to the back of the eviction queue.

4. Acceptance
   - Launch on the 8 GB profile, walk into a new area, and check for `no free dynamic descriptor slots`,
     the dropped-draw count under `VICTORY_PIPELINE_DROP_LOG=1`, and any missing textures.
   - Release only after passing; otherwise keep the switch defaulted to off.

## Current Baseline (2026-11-30e)

- Engine `bin/victory.exe` = `e8787b3e...` (XMem spare reservation, tunable dynamic slots, BVH miss patches)
- Launcher `0f8df105...` adds the ray-tracing toggle; 8 GB profile sets `VICTORY_DYNAMIC_SLOTS=393216` automatically
- 312 tests passing; clean source tree
