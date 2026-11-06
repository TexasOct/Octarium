# Codex / OpenCode 滚动迟滞诊断

日期：2026-11-04。包含公共终端链路的原因分析和后续修复记录；未修改 Desktop 或 ACP。下面的原因分析保留修复前基线，当前实现与验证见「修复进展」。

## 结论与证据边界

当前最强的共同瓶颈证据在 Octarium 的终端绘制路径，其次是 PTY worker 的固定轮询等待。不是 adapter 的工作状态观察逻辑在处理滚轮，也没有证据证明两个 agent 本身都存在相同的滚动队列缺陷。

以下绘制测量来自 **debug 构建、真实 TerminalPanel、原生字体与离屏 renderer**，使用密集的合成文本。它不是实际 agent 工作负载、发布版结果或可见窗口的端到端呈现时延。不能用这些数字直接宣称发布版只有某个 FPS。尚需优化构建与真实窗口复测。

## 1. 绘制：大量独立图元的重叠排序

[paint.rs](../../../crates/ui-terminal/src/panel/paint.rs) 对每个可见 cell 进行样式/cache 查找，随后逐 glyph 调用 GPUI。已有 shaping cache 和锁外绘制并没有消除每帧图元提交与排序。

安装的 GPUI `gpui-pre 0.3.10` 在 `Scene::insert` 为没有共享 paint layer 的图元调用 `BoundsTree::insert`。这一空间树用于计算重叠顺序，遍历与插入不是固定成本；场景完成时还会排序图元。这里不据此断言实际复杂度为 O(n²)。

用 [scroll_latency example](../../../crates/ui-terminal/examples/scroll_latency.rs) 测完整 panel 的强制重绘：

| 视口 | 实际网格 | 正常 scene p50 / p95 | 临时共享 layer 对照 p50 / p95 |
| --- | --- | --- | --- |
| 900×600 | 112×32 | 36.35 / 49.22 ms | 7.45 / 7.96 ms |
| 1600×1000 | 202×54 | 141.03 / 149.67 ms | 23.21 / 24.71 ms |
| 2400×1400 | 304×76 | 372.97 / 389.04 ms | 48.50 / 59.96 ms |

对照只把 viewport 绘制放进单一 `paint_layer`，其余绘制路径与工作负载不变。在 1600×1000、2400×1400 下，scene 构建时间分别下降约 6.1 倍、7.7 倍，表明逐图元顺序计算是重要成本，而不是仅仅缺少 shaping cache。

**该实验已经撤销，不能直接作为修复。** 共享 layer 要求保持非重叠/正确绘制顺序；终端的背景、光标、斜体外伸、组合字符、字体回退和 IME 可能重叠，强行归并会有显示错误。

40 次测量的终端锁占用累计为 5.86 / 16.03 / 33.02 ms，等待锁累计均小于 0.05 ms，远小于 scene 成本。因此这个单进程控制不支持把主要迟滞归因于终端锁争用；它也不排除真实并发大量输出时出现争用。

离屏 screenshot 的 GPU raster/readback 单独计时，没有计入 scene。它含读回与离屏测试开销，不能当作可见窗口的 GPU 呈现成本。

## 2. PTY：输入和输出都可能等待下一次 8 ms 轮询

修复前，[terminal.rs](../../../crates/backend/src/terminal.rs) 的 worker 每轮处理输入、读取输出并检查退出，最后无条件 `thread::sleep(Duration::from_millis(8))`，提交输入不会唤醒它。若输入刚错过一次处理、子进程输出又刚错过读取，会经历两个轮询相位。当前 Unix 实现已经替换为 readiness/wake 等待。

实际 PTY 控制：子进程收到原生 SGR wheel 后立即输出带完整同步更新边界的短帧；不经过模型、网络或 UI。80 次 `write` → emulator 可见帧：

- p50 **16.928 ms**，p95 **19.817 ms**，最大 **20.234 ms**。
- 包含子进程调度与测试的 200 μs 检查间隔，不声称精确分离每个阶段。

绕过 Octarium worker，直接在隔离 PTY 中运行已安装的 **Codex 0.166.0**，使用临时 CODEX_HOME、合成的 1,000 行本地 provider 回复：20 次 wheel → 收到完整帧，p50 **0.44 ms**、p95 **0.57 ms**；120 次连续滚轮之后观测到的输出拖尾约 **0.3 ms**。这是原生输出延迟，不含画面呈现；该控制不能替代 OpenCode 的独立原生测量。provider 只连接本地 fixture，但未使用 OS 网络沙箱。

这说明该次 Codex 控制没有复现显著的 agent 自身滚动拖尾，而公共 PTY 轮询确实增加了可感知底噪。不能将 17–20 ms 与某一帧 p95 简单相加，声称已经得到端到端分位数。

## 3. 已确认但未证实触发本次问题：同步更新缺少超时结算

修复前 worker 只调用 VTE `advance`，没有处理其同步更新超时。安装的 `vte 0.15.0` 提供约 150 ms 的超时机制，但需要宿主检查 deadline 并结束积压的同步段。

[回归控制](../../../crates/backend/src/terminal/tests/latency.rs) 让子进程输出 `CSI ? 2026 h` 和帧内容，不发送结束标记：原实现超过 500 ms 仍不可见，断言失败。补齐 deadline 后，该测试已转为默认执行且通过的回归；不再保留为 ignored 的失败复现。

该缺陷可能造成停顿或长拖尾，但当前 Codex 控制的同步开始/结束边界完整，尚无证据证明用户这次滚动正好触发了丢失结束标记。不要把已确认的缺陷等同于已确认的主因。

## 修复顺序

1. **正确性有保证的绘制批次**：减少空间排序/图元数量；背景、光标、文字/外伸与 IME 分层，只有可证明不重叠的图元才共享 layer。必须用像素比较覆盖组合字符、宽字符、斜体、选区、光标、emoji、裁剪与 IME，再跑大视口控制。
2. **事件驱动的 PTY 等待**：输入提交和 PTY 可读能够唤醒 worker，保留每轮有界读取、FIFO、背压与 close/reap 保证。不能简单删掉 sleep 变为忙等。
3. **补全同步更新 deadline**：到期 flush 并发布 dirty，覆盖完整边界、缺失边界、持续输出与退出清理。将已知失败测试变绿。
4. **优化构建和可见窗口的端到端复测**：同时记录 wheel 接纳、PTY 写入、输出读取、同步提交、UI scene 和实际 present；统计连续滚动后的 backlog/tail。单独控制 Codex 与 OpenCode，并记录视口、文本密度、构建 profile、刷新率。

## 可复现入口

```sh
# 无 agent、无网络：公共 PTY 控制（显式实时诊断）
cargo test -p octarium-backend --lib native_mouse_round_trip_latency_control -- --ignored --nocapture

# 默认正确性回归：缺失同步结束边界也会提交
cargo test -p octarium-backend --lib synchronized_frame_without_end_marker_eventually_becomes_visible -- --nocapture

# 完整 panel 的正常绘制路径；需要平台离屏 renderer
cargo run -p octarium-ui-terminal --example scroll_latency
```

共享 layer 对照不是永久的配置开关，也没有留在生产代码中。单个 native cell 像素比较仍不足以证明大 viewport 的流畅性；早先 22×72 固定网格的虚拟窗口控制低估了更大真实网格的成本。

## 修复进展

### 公共 PTY 与同步更新

- Unix worker 使用 [readiness/wake](../../../crates/backend/src/terminal/wait.rs)：输入先入有界队列再唤醒，PTY 可读/待写分别参与 `poll`。不再以固定 8 ms sleep 驱动正常 I/O，也没有改成忙等；非 Unix 保留原有有界轮询退路。
- 保留每轮 64 个命令、16 次读取及原有 pending-byte 背压。部分写入与超过单轮预算的队列继续按 FIFO 推进；即使 wake 已合并/消费，也不会遗留下一批输入。关闭从独立 atomic+wake 进入，不依赖输入队列空位。
- VTE 同步 deadline 在空闲、持续输出和 EOF 路径都结算；EOF 先提交最后一帧。等待时限同时考虑同步刷新、子进程退出检查与 500 ms close escalation。原物理 owner、SIGHUP/强杀和 reap 保证不变。
- 永久 poll 失败只记录并进入一次有界清理，不对坏 descriptor 忙循环；并发 shutdown 争用 worker 锁也计入调用者 deadline。

相同的 80 次真实 PTY 控制：p50 **16.928 → 0.411 ms**，p95 **19.817 → 0.457 ms**，最大 **20.234 → 0.487 ms**。仍只测输入提交到 emulator 帧可见，包含测试检查间隔，不能称为可见窗口端到端时延。

### 保序绘制与剩余瓶颈

每个原生 glyph 使用独立的 ordering barrier，沿用继承的 clip，保留相邻 cell、字体回退、emoji 与组合 glyph 的重叠顺序。没有把多个可重叠 glyph 放入同一 layer；GPUI 会按纹理/图元种类归并同层内容，不能靠共享 layer 换取错误的快速结果。

同一 debug 完整 panel 控制的 scene p50 / p95：

| 视口 | 修复前 | 当前保序路径 |
| --- | --- | --- |
| 900×600 | 36.35 / 49.22 ms | 29.02 / 30.98 ms |
| 1600×1000 | 141.03 / 149.67 ms | 99.02 / 103.61 ms |
| 2400×1400 | 372.97 / 389.04 ms | 234.38 / 237.62 ms |

绘制有改善，但大视口的 debug 场景构建仍明显偏慢，**尚未解决全部绘制成本**。这条安全路径没有复现不正确共享 layer 对照的全部收益。后续应继续减少可证明不重叠图元的排序成本，或在 renderer 层提供保序批次能力；不能把 PTY 的大幅降延迟包装成整个画面的同倍提升。

当前针对性验证：Backend 的 21 个 terminal/等待测试、ui-terminal 的 36 个库测试通过；原生离屏比较仍为 **33,792 像素零差异**。回归覆盖超过单轮预算的确定性队列、parser 查询回复、饱和队列关闭、持续输出的同步超时、EOF 最后帧、永久 poll 故障、wake 合并与 shutdown 锁争用。实时延迟控制保持显式 ignored，避免用机器速度阈值阻塞常规 CI。受影响包 check/test-check/clippy 通过。尚未完成 Codex/OpenCode 可见窗口的实际 present/backlog 复测。

本轮完整工作区 fmt、全目标 check、全 feature clippy 均通过。串行测试已通过 Backend 库的 995 个测试（1 个实时诊断 ignored），随后停在此前出现过的 Desktop `navigator_native_rename_preserves_new_session_tabs_before_and_after_snapshot_flush`：`apps/octarium-desktop/src/app/startup/navigation/tests.rs:114`，旧 workspace 的 `session_ids` 仍含迁移 session。该 Desktop 代码未修改，后续包未执行完，不宣称全工作区测试通过。日志：`/tmp/octarium-scroll-fix-workspace-{fmt,check,clippy,tests}.log`。

原因分析阶段的历史验证：ui-terminal 36 个库测试与 Backend 的 9 个原有 PTY 测试通过；当时两个诊断控制默认 ignored，超时控制显式运行时仍预期失败。新诊断源码的主动 LSP、受影响 UI crate 全目标 clippy、局部格式与 diff 检查通过。工作区全目标 check、全 feature clippy 通过；fmt 报告并行 ACP/Backend/UI-sessions 文件差异；串行测试停在 ACP 的 `explicit_connection_discovers_settings_without_prompt_and_fences_each_real_mutation`（`crates/acp/tests/backend_registration.rs:490`，`Busy`）和 `history::first_input_does_not_replay_cached_models_into_session_discovered_settings`（`crates/acp/tests/backend_registration/history.rs:307`，`model-b` 与 `model-a` 不符）。未修改这些并行代码，未宣称全工作区测试通过。日志：`/tmp/octarium-latency-analysis-workspace-{fmt,check,clippy,tests}.log`。
