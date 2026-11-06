# Agent Stream：Thinking 与独立压缩项

归档状态：随 10-15 父任务按用户要求归档，见[归档说明](../archive-note.md)；以下交付回执为前一实施轮结果，归档轮没有重跑产品验证。

状态：**原生实现已交付，仍非整个 10-15 计划验收**。用户最终要求：

1. “正在思考”后不要再次显示“思考中”。
2. compact 不放临时通知条，改成独立 Stream item，有进行中与完成态。
3. 样式与常规信息一致；不做专属卡片、配色或图标。

本稿替代此前将压缩摘要保留在 action-chain 内、仅在 footer 表达运行态的方案。浏览器 preview 未更新。

## 1. Thinking 标题

活跃 group 以“正在思考”／`Thinking` 表达当前动作，不再把 `SessionThinking` 再拼进 latest detail，避免“正在思考 · 思考中”或“Thinking · Thinking”。没有其他 detail 时不渲染空的 detail 槽，也没有多余分隔符。真正的 target/preview 值仍按原路径保留；原始思考内容、子项标签、展开、Copy 和真实错误不删除。

前一轮修复的“错误：思考中”也保持修复：组的聚合失败不参与当前 Thinking action 标签，失败工具仍在自己的子项中标记。

## 2. 独立 compact Stream item

使用现有只读信息行的共同 icon/status、文字、hover、disclosure 和 section 体系，无专属卡片、badge、背景、token 节省率或伪造耗时。

```text
进行中：  [现有运行指示]  正在压缩上下文                 运行中
完成后：  [现有完成状态]  上下文压缩                     已完成
展开后：                 摘要原文                 [复制原文]
```

- 真实 `compaction_start` 创建一项；对应结束在同一项原位更新，不新增第二张完成卡片。
- 进行中没有摘要时不提供空展开按钮。只有存在真实 summary／error 内容才展开。
- `compaction_end` 的规范化结果和历史 compaction entry 使用相同中立 summary 内容；复制保持原始摘要字符串，不复制标题或 JSON 包装。
- 完成后默认收起，沿用现有有界阅读区、独立滚动、键盘 Space/Enter 与精确 Copy。
- 取消、失败、重试、进程断开不标记成成功；真实错误作为该 operation 的内容，不再额外加一份相同 Diagnostic。
- 只有开始事件才表示正在进行。RPC command admission、面板等待队列和旧历史摘要不创建假的 Running。
- 去除 `begin_compact` 中五秒临时“Compacting context…” banner。通用命令拒绝／原始请求失败仍走现有反馈，草稿恢复不变。
- 不改写 Pi JSONL，不增加第二份 session store 或实际停止／重试／回复能力。

### 与 action-chain 的关系

**按用户新的独立项要求，compact 不再被 action-chain 包裹。** 它在主 Stream 中直接可见，同时成为两侧工具信息组的边界。普通连续信息的组归属、统计排序和默认收起不变；compact 不计入两侧组操作数。新语义同样适用于保存的 compaction summary。没有真实实时 compact 状态的只读子会话，仅显示已有保存摘要。

## 3. 生命周期与身份

- 中立 `TimelineItem::Compaction(CompactionItem)` 与现有 conversation/snapshot 同源，保留本地 operation ID、状态、可选规范化 summary、原始错误和来源。
- Pi adapter 负责解读结果；domain/UI 不读 `firstKeptEntryId` 等 Pi schema。规范化 message 附带源适配证明的 `CompactionBoundary`（first kept entry identity 与 before tokens），不拿这些字段计算节省率。
- 精确 source entry ID 优先关联；尚无 entry ID 的实时结果可用经过验证的 boundary 与完整 blocks 对应历史。不同已知 entry ID 即使摘要相同也保留独立项。
- start→end、start→append→end、Full/Incremental 确认保留同一显示/展开身份。snapshot 恢复后新 operation 的本地 ID 不冲突。
- retry 的等待与再次 start 使用同一 operation，避免遗留永久 Queued 项；有结果的成功仍不代表整个 Agent turn 结算。
- 手动 RPC fallback 只更新该 exact lease/retained owner 下实际观察到的 stream-item ID，不让旧请求更新其他压缩。生产者响应可确认真实结束，但不改写已返回的超时请求收据。
- 已确认停止／退出／AgentSettled 不留下永久 Running。迟到的已识别完成结果不结束新的 Running 项，也不复活父 phase。

### 关联限制

Pi start/end 本身没有 operation ID。若一个自定义 producer 省略所有可对应的 entry/boundary 信息，不能保证任意迟到事件与历史记录唯一对应；本实现不按摘要正文相似度建立全局去重。缺少可靠关联的未知来源完整保留，不宣称所有 producer 顺序组合已验收。真实已安装候选的普通结果包含已核对的 boundary 字段，实际 app-selected producer 仍需单独验收。

## 4. 排队与计时边界

前一切片的 `/compact` pending intent 保持普通中性队列行：忙时等待，资源空闲后发送 typed RPC，可移除，abort/new/clear 取消，不跨应用重启保存。pending 与正在运行的 Stream operation 是不同事实，不能在待执行时显示“正在压缩”。

整轮 WorkDuration 与单次 compact 不同，本轮不增加压缩耗时、预计时间或 before→after token 数。已存在的总工作时钟不重命名为压缩时长。没有自动展开、自动置顶、打断用户阅读或新的控制按钮。

## 5. 主要代码 owner

| 文件 | 责任 |
| --- | --- |
| `crates/domain/src/session/conversation.rs` | 中立 operation timeline value |
| `crates/domain/src/session/projection/compaction.rs` | start/end、已保存摘要、RPC fallback 和 interruption |
| `crates/domain/src/session/projection.rs`, `projection/appended.rs` | 复用现有历史归并、snapshot 与 source identity |
| `crates/pi/src/protocol/decode.rs`, `event.rs` | source result normalization 与 boundary proof |
| `crates/backend/src/backend/native_commands.rs` | exact RPC owner/stream item 对应；保持 once-terminal 收据 |
| `crates/backend/src/sessions/resource/{routing,state}.rs` | 原位 source invalidation、退出/停止边界 |
| `crates/ui-message/src/{projection,groups,information}.rs` | 一项普通信息行、独立分组边界、稳定显示 key、Thinking 去重复 |
| `crates/ui-sessions/src/panel/native_commands.rs` | 移除仅 compact running 的临时通知 |
| `crates/ui-subagents/src/stream/canonical.rs` | 保存摘要 source entry 纳入 canonical 身份 |

## 6. 验证与证据

日志目录：`/tmp/octarium-compaction-stream/`。测试是独立构造 fixture，不复制真实会话正文，不运行 provider、不启动真实 Pi 对话。

- `pi/tests/domain_projection/compaction_stream.rs`：开始/结束同项、父 phase 不被摘要结算、saved 同文不同 ID、append-before-end、真实取消/失败/retry、迟到旧结果、新旧历史、snapshot ID。
- `pi/tests/domain_projection/{diagnostics,message_assembly,history_replay}.rs`：继续核对原错误与摘要文本；期望值迁移至 operation item，不弱化失败原因、原文或游标断言。
- `ui-sessions/panel/tests/transcript/compaction.rs`：真实 wire decode→Backend→snapshot→原生界面，group 收起仍直接可见，start/end 同 key，真实 pointer 展开与 Copy，历史确认不重复且保留展开、中文/明暗/窄宽检查；取消不显示 done。
- `panel/tests/transcript/groups.rs`：中英 Thinking 组无重复 action，token/state-only refresh 仍保留真实失败子项。
- 原始 compact RPC deadline/late success、native owner 和 settings 刷新测试继续通过；不把新的 Stream 显示当作原始请求成功。

最新串行回执：Backend 完整 library **862 passed**（`delivery-backend.log`）；Sessions 完整 library **551 passed / 28 ignored**（`delivery-sessions.log`）；子会话 **90 + 1 + 4 passed**（`delivery-child.log`）；domain **43**、i18n **21**、Pi **162 / 3 ignored + 53 integration**（`core-final.log`、`projection-final.log`）；共享消息 **60**（`message-final.log`）。本地原生 compact **2** 项、无 admission banner **1** 项另有 `native-final.log` / `no-banner.log`。

Workspace all-target check、全目标/全特性 Clippy `-D warnings`、`cargo fmt --all -- --check` 均通过（`delivery-check.log` / `delivery-clippy.log` / `delivery-format.log`）；本轮 paths 的 `git diff --check` 与文档相对链接检查通过。所有计数对应检查时的 dirty tree，包含并行测试，不能把增长全部归给本轮。没有 stage/commit，没有真实 session 写入、provider 调用或重置并行工作。

本稿不把早先失败或旧版本 PASS 当作最终验收。GPUI TestPlatform 证据不等于真实 OS 剪贴板、compositor、辅助技术、IME 或生产者兼容验收。原生人工视觉检查与 10-15 其余 AC 仍独立开放。
