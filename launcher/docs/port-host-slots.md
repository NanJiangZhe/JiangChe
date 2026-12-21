# 移植：宿主槽位层 + 采样优先回收（上游 VIctory-NVIDIA）

目标：把上游 `descriptor/host.rs` 的宿主描述符槽模型与 `resource.rs` 的 `slot_evict`
搬进本仓库，再接 `sampled.rs`，让 8 GB 卡在「新区域流式载入」时不丢 draw、不缺贴图。

上游参考（已解压）：
- `D:/Build/vn-src-nvidia/VIctory-NVIDIA-main/crates/victory-gpu/src/descriptor/host.rs`
- 同目录 `sampled.rs`、`resource.rs`
- 关键提交：`d7c2d8a`（393,216 动态槽）、`739f8339`（采样优先 + slot_evict 修复）

现状：本仓库 `resource.rs` 没有 `slot_evict` / `room_line` / `slot_plan`，
也没有 `HostHeap` 的槽位编号；`descriptor/host.rs` 只有 `DYNAMIC`、`PORTABLE_VIEWS`、
`dynamic_slots()`。所以这条是**结构性移植**，不是补丁。

## 步骤

1. `descriptor/host.rs`
   - 对齐 `dynamic_slots_for(count, null, requested)` 的预算算法（保留我们的 `PORTABLE_VIEWS`）。
   - 搬 `HostHeap` 槽位模型：`evictable_slots`、`evict_slots`、`slots_showing`、`tabled_out`。
   - 先保证 `cargo build -p victory` 通过，行为可以仍走旧路径（开关默认关）。

2. `sampled.rs`
   - 搬 `MARKS`/`PARTS`/`TAKEN` 与 `sampled_lately(index, frames)`。
   - 在 `draw.rs` 绑定采样时按槽号打点（`VICTORY_SAMPLED_MARKS=1`）。

3. `resource.rs`
   - 接 `slot_evict(video, idle_ms, frames)`：`over_budget` 时 `evict_idle_ms=3000`、
     `protect_ms=10000`；高/低水位与 `room_line` 对齐；先还 TEXTURES 再取槽，避免与
     `HostHeap::mirror` 的 AB-BA 死锁。
   - 用 `sampled_lately` 把「最近被采样」的排到最后回收。

4. 验收
   - 8 GB 档进游戏，走到新区域时看：有无 `no free dynamic descriptor slots`、
     `VICTORY_PIPELINE_DROP_LOG=1` 的丢 draw 计数、贴图是否还缺。
   - 通过后再发版；不通过只保留开关，默认关。

## 现状基线（2026-11-30e）

- 引擎 `bin/victory.exe` = `e8787b3e…`（XMem 预留、动态槽可调、BVH miss 三条补丁）
- 启动器 `0f8df105…` 起支持光追开关；8 GB 自动 `VICTORY_DYNAMIC_SLOTS=393216`
- 312 项测试通过；源码树干净
