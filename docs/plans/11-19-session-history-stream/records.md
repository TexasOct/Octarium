# 审查基线与证据

[计划](README.md) · [实施与门禁](implement.md) · [旧计划完整记录](../../../.archive/11-17-session-message-window/records.md)

上一会话审查了 `main` 的 `3291eb74` 及当时的工作区。它记录了普通流式显示、历史读取和尾端跟随可用，也指出完整链路尚未验收。任务重组时在 `05863bf6` 复核了下列生产入口：

| 项目 | 复核证据与边界 |
| --- | --- |
| 游标失效 | [NSH 的历史入口](../../../apps/octarium-client/src/nsh/window/session.rs#L48)进入现有 pager；[查询准入](../../../crates/ui-sessions/src/controller/history.rs#L769)从 `next_older` 取边界，自动重试仅针对 Busy/QueueFull；[服务端](../../../crates/service/src/backend/history/pages.rs#L97)将 stale view 报作 ReadFailed。生产 Tail 恢复未验收。 |
| 翻页跳过 | [HistoryPager::apply_page](../../../crates/ui-sessions/src/controller/history.rs#L164)把旧页前插，超 4096 时可能从同一端删除并继续推进游标。生产未接入独立 `MessageWindow` 状态机；本次未跑原生滚动。 |
| B5 | [既有 service 测试](../../../crates/service/src/backend/tests/preview_lane/custody/rpc_suffix.rs#L23)锁定当前阻塞行为：相关历史回执无法越过拒绝的 head。[预览结束投影](../../../crates/domain/src/session/projection/order.rs#L180)没有把匹配预览的正文合入 end；短 end 丢后缀是代码路径风险，尚未在真实 Pi 复现。旧计划已记录的 FIFO 正文保留和历史冲突回归不等于 B5 关闭。 |
| 历史页字节上限 | [页限制](../../../crates/agent-protocol/src/history.rs#L14)只按条数（最多 512）；open 另有 metadata 预算。[IPC reader](../../../apps/octarium-client/src/ipc/remote/reader.rs#L20)跨分片汇总 `HistoryData`，单帧限额不约束累积页负载。未验收扫描、整页与接收累积的字节上限。 |
| P2 | [字段补丁](../../../crates/wire/src/conversation/patch.rs#L454)已做版本校验；schema 27 起活动流的正文、思考和工具参数以 [WireStreamDelta](../../../crates/wire/src/session/patch/stream_delta.rs) 后缀追加交付，不再整体替换草稿。历史页的 `HistoryData` 仍是另一条链路。 |

## P0 死代码清理

本轮删除了从未接入生产的 `ui/message::window::MessageWindow` 状态机（761 行 + 228 行测试）与客户端 `runtime/session/lane` 的 detail/command 适配器（284 + 238 行 + 397 行测试）。`window` 当时只保留 `MAX_WINDOW_ENTRIES`、`AdmissionError` 和 `checked_entries`，P2 已把这三项迁入 `ui/sessions/src/controller/history/admission.rs`，`ui/message` 不再拥有历史分页的任何准入；`SessionDirectory` 只保留 `SessionKey → 成员槽` 的缓存语义，`lane/activity.rs` 仍是唯一生产消费者。本改动不改变翻页准入行为：控制器侧的 `admit_page` 与游标推进路径未动，上表“翻页跳过”一条仍未关闭。准入合并到单一 owner 属于后续阶段。

## P1 流式增量接线

上一轮的“会话增量”记录已失效：`session.stream_delta.v1` 的双向协商、`OCTARIUM_EXPERIMENTAL_STREAM_DELTA` 开关和“daemon 默认不提供”在后续重构中已从代码移除，只剩编解码与生成器，唯一的调用方是测试。本轮把它接到生产路径，并去掉这层空协商：

- [两条出站编码](../../../apps/octarium-daemon/src/ipc/streams)都把实际交付 revision 传给 `between_with_stream_delta`：workspace 订阅在 `SubscriptionPatchState::encode`，单会话 detail 流在 `SessionDetail::prepare`。`between` 保留为“没有交付游标”的构造器，仅测试使用。
- 生成端仍在临时副本上重放并比对完整目标状态；客户端经 `observe::Receiver` 的 `matches_delivery` 校验区间两端后才应用。
- schema 26 → 27，双端成对升级；`FEATURE_STREAM_DELTA` 常量删除，因为 `MIN == MAX` 使按对端协商没有意义。
- 证据：wire `session::patch::tests`（后缀与整体替换的体积、错偏移/错流被拒）、`observe::tests::session_detail_streaming_suffix_is_applied_through_the_receiver`（生产接收路径）、daemon `subscription::patch::tests::a_streaming_token_append_is_delivered_as_a_suffix_delta`（编码路径回放一致）。
- 仍未验收（与上一轮一致）：启用增量时的原生离尾滚动、原始 Copy 和真实 provider 结束交接。恢复旧行为只需不给 `between_with_stream_delta` 传交付 revision。
- 未做：`hook`/`marker`/`work_duration`/`notification`/`diagnostic` 没有稳定的原生身份，仍是 timeline `Append` 的锚点空档；这些条目变化时整段时间线退化为 `Replace`。补锚点需要领域侧给每个条目一个稳定序号（现有 `timeline_sequences` 只覆盖消息和 hook），不在本轮。

## P2 准入 owner 收敛

`ui/message::window` 整个模块删除（P0 已删状态机，本轮删掉剩下的三个事实）。`MAX_WINDOW_ENTRIES`、`AdmissionError`、`checked_entries` 迁入 `ui/sessions/src/controller/history/admission.rs`，连同四个准入测试一起移动；`ui/message` 不再拥有历史分页的任何准入，只剩"把给定页投影成行"。证据：`octarium-ui-sessions` 的 `controller::history::admission::tests` 四项通过，`octarium-ui-message` 229 项通过（原 233 减去迁出的 4 项）。

## P3 通道与 fence：结论是"已经收敛，不必再删"

复核后原计划的三项只有一项成立，其余两项的前提不成立，记录在此以免下一轮再改一遍：

- **Full 订阅模式是活的**：`ControlLaneShell::subscribe`（[control.rs](../../../apps/octarium-client/src/ipc/control.rs)）用它承载 registry、terminal agent 和 queue recovery 三个资源；只有 `Metadata` 模式没有客户端请求方。据此只删除了客户端的 `RemoteClient::subscribe_metadata`——该入口无法被任何消费者使用，因为三个订阅接收入口（`remote.rs` 的回复校验、`backend.rs` 的两处）都把 metadata 回复当作错误拒绝。
- **两处 fence 不是重复**：投递循环拥有"顺序与区间"（不重放已投递游标之下的东西、会话补丁必须匹配区间两端含 stream delta 的自身序号），`apply_event` 拥有"补丁对基线"（因为 `WireSessionUpdate::apply` 只校验会话身份），并兼作单元测试缝。合并会用一个不可单测的不变量替换一个可单测的本地检查，因此保留并在 [backend.rs](../../../apps/octarium-client/src/ipc/backend.rs) 的循环处写明归属。
- **会话正文本来就只有一个通道**：`SessionSnapshot::workspace_control()` 把 conversation 换成默认值，所以 workspace 订阅永远送不出正文补丁；正文只走 detail 流。

## P4 镜像合并（进行中）

前提变了：本项目仍是内部阶段，不考虑线上 schema 兼容，因此"镜像类型是版本窗口唯一机制"这条反对理由不再成立，开始按叶子到聚合的顺序合并。

已完成 **56 个类型**（`wire` 侧净 −1,855 行，含 `conversation.rs` −1,614、`notice.rs` −158、`numeric_map.rs` −57 迁出等；`domain` 侧 +447 行，含 `clock.rs`、`numeric_map.rs` 与 `message/wire_serde.rs` 三个适配模块；总计净 **−1,408 行**）：

- 字段相同、只差名字的叶子：`MessageRole`、`CompactionBoundary`、`CanonicalEntryKind`。
- `unit_enum_conversions!` 生成的 16 个单位枚举：`MessageVisibility`、`HistoryReconciliation`、`ExtensionMethod`、`ToolCategory`、`TerminalOrigin`、`ActivityState`、`DetachedActivityKind`、`DetachedActivityState`、`TimelineSource`、`MarkerKind`、`DiagnosticOrigin`、`HookEntryKind`、`HookState`、`ActivityKind`、`PlanStepStatus`、`ConversationPhase`。
- `notice.rs` 的三个枚举与两个结构：`MessageNoticeKind`、`MessageNoticeOutcome`、`SupervisorNotice`、`SupervisorNoticeReason`，以及带 `#[serde(tag = "kind")]` / 有界毫秒适配的 `MessageNotice`、`MessageNoticeFact`。
- 无时钟的叶子结构（字段名与类型逐一对齐后才动）：`ExtensionWidgetState`、`TimelineMarker`、`TokenUsage`、`TerminalObservation`、`DetachedActivitySnapshot`、`ToolActivityProjection`、`UnknownTimelineItem`、`HookRetention`、`ToolPresentation`、`ExtensionNotificationLevel`、`ExtensionRequest`、`MessageBlock<T>`、`PlanStep`、`SessionPlan`、`UsageObservation`、`UsageSnapshot`。
- 溯源与流式投影：`BlockIdentity`、`StreamEpoch`、`CompletionHandoff`、`TranscriptSnapshot`、`StreamingText`、`StreamingMessage`、`WorkCompletion`（保留 `nanos < 1_000_000_000` 与 `deny_unknown_fields`）。
- 适配器与聚合主干：`PayloadCoverage`、`MessageDuration`、`NormalizedMessage`（`reported_at` → `reported_at_ms`、`numeric_map`、`execution_ranges` → `{start, end}`、`#[serde(skip)] terminal_body_unavailable`）、`CompactionItem`、`HookEntry`、`HookObservation`、`ActivityItem`、`TimelineItem`（含 `WorkDuration` 的 `{"WorkDuration":{"elapsed_ms":...}}` 适配）。

做法固定为：领域类型直接派生或通过本地适配模块（`domain::clock`、`domain::numeric_map`、`domain::session::message::wire_serde`）实现与原 wire 完全一致的 JSON 编码；删除 wire 定义与双向 `impl`，改成 `pub use octarium_domain::... as Wire...;`；父转换退化为 `.clone()` 或直接检查领域类型。`octarium-wire` 108 项、`octarium-domain` 144 项全绿，`octarium-client` / `octarium-service` / `octarium-ui-message` 编译通过。

剩余（只剩结构或时钟语义确有差异的边界类型）：

1. **进程时钟与客户端本地草稿边界（刻意保留在 wire）**：`WireActivityTiming`、`WireObservedToolTiming`、`WireConversationSnapshot`（含 `Instant` ↔ `WireElapsedMs` / `WireRemainingMs` 相对发送时刻换算）、`WireConversationDrafts`（刻意省略客户端本地 `text_files`）。
2. **历史与图片类型（存在 `HistoryRaw` / `Arc<str>` 形状差异及外部测试结构体字面量构造）**：`WirePromptImage`、`WireEntryMetadata`、`WireSessionEntry`、`WireSessionEntryKind`、`WireHistoryBatch`、`WireSessionLivenessSnapshot`。
3. **不在本轮**：`conversation/subagents.rs`（1,596 行、37 处 `rename_all`，成本最高）、`session.rs` 的队列与权限叶子。

## 重组验证

只重组文档，不变更生产实现。文档链接目标和 `git diff --check` 通过；归档的设计、实施、日志、流式设计和证据文件与原版本一致。

仓库 README 要求的 workspace 验证未通过：`cargo fmt --all -- --check` 报未修改的 Rust 文件有格式差异；`cargo check` 的全目标检查在 `crates/ui-message/src/view/tests.rs:234` 找不到 `div`；全目标全特性 Clippy 在 `octarium-pi` 和 `octarium-ui-terminal` 报 lint；workspace 测试停在 Codex 的 `startup_stderr_cannot_reject_codex_first_send_as_stale_revision`，错误是本地 backend worker 未按时停止。这些结果不作为本计划的行为验收。

后续逐门禁记录 commit、fixture 或真实 provider、运行命令和产物；失败或无法运行的项保留为未验收。

## 本轮实施与验证（基线 `5352a8e6`）

- **H1：** 服务端以 `HistoryResetRequired` 区分失效游标与普通读取失败。重试沿 NSH → mailbox → pager 发起 `before: None` 的 Tail 查询；已读窗和游标只在候选页通过校验后更新。新旧视图需有相同的原始记录作为拼接证据；若没有，保留当前窗口并提示重试或跳到最新。回归使用测试后端验证请求与回执，尚未做真实 Pi/原生 NSH 滚动验收。
- **H2：** 4096 条上限不放宽。不再接收后裁掉刚读到的旧页；整页不适合接入时，原内容、revision 和游标全部保留，并显示窗口已满。没有实现跨上限的滑动窗口；不会用可能过时的视口数据淘汰当前所见条目。
- **C1：** 同来源已识别的截短 `MessageEnd` 保留原稀疏正文，防止短结束包和重复结束包覆盖或重复产行；用内容与权威分支证据完成交接。服务 pump 的回归证明，A 的预览背压不阻塞 B 的只读 `SessionHistoryPage`。这不等于权威 `ReadHistory` 已隔离：`rpc_suffix` 仍证明 runtime 回执会等共享 FIFO 的队首。保留原顺序与账目约束，未改为选择性出队，也未默认开启 Pi 有界 stdout 拉取。B5 未关闭。
- **S1：** 未实施；仍以 C1 通过为前提。**H3：** 按本轮范围排除，字节策略未改。

验证：全工作区 `cargo check --workspace --all-targets --locked --offline` 通过；历史、投影、预览与 ACP 回归 221 项通过，客户端分页/IPC 定向回归 19 项通过。全工作区格式检查仍有既有差异，Clippy 停在 `octarium-pi` 冗余字段名，带 daemon 的全工作区测试仍停在 Codex worker 未按时停止。未将这些定向结果记为原生或完整链路验收。

## C1 / S1 后续实施（基线 `5352a8e6`）

- **C1：** Worker 在预览队首拒绝后分批扫描已持有的原队列；仅处理不同会话、前面没有同会话事件、仍在期限内且来源与代次匹配的权威 `ReadHistory` 回执。晚到回执通过 Pi/Codex/ACP 的定向入口返回，不重新执行普通 poll，也不绕过原有回执消费和历史投影。Pi 为已解码、带 `get_entries` 标签的回执保留 4 个槽和一个最大源记录的额外字节额度；普通队列额度不变。service pump 验证同批、晚到、同会话不越序、字节背压、跨扫描批次和精确交付；Pi supervisor fixture 验证队列满时回执仍能进入并且不消耗 A 的事件；两个模拟 Pi 子进程经真实 stdout 验证了晚到的无命令标签回执可以定向交付，同时保留 A 的原回执。未开启 Pi 有界 stdout poll。真实 provider 的时限验收仍开放；若 B 还有更早的自身记录，或回执余量耗尽，不能保证绕行。
- **S1：** 通过 `session.stream_delta.v1` 和 windowed 订阅双向协商，daemon 默认不提供该能力，测试可设置 `OCTARIUM_EXPERIMENTAL_STREAM_DELTA=1`。同流同槽追加使用交付 revision、流与草稿身份、UTF-8 字节偏移；复用 domain reducer。覆盖正文、思考与工具参数缓冲；开始/结束、块结构变化、不兼容对端与无法证明的变化使用现有字段补丁/快照，不把增量当 canonical commit。客户端拒绝坏增量并用不早于失败事件的权威窗口快照恢复。真实 daemon + fixture agent 的 Unix IPC 验证 Unicode 追加与正文不重发；Unix socket 故障注入验证坏偏移不改变旧缓存；订阅满额时先释放旧订阅，再重试一次。现有 NSH 挂载和 daemon 会话回归通过，但未验收启用增量时的原生离尾滚动、原始 Copy 和真实 provider 结束交接。完整生命周期增量尚未交付。
- **验证：** `cargo check --workspace --all-targets --locked --offline` 通过；核心定向 42 项、daemon 订阅 14 项、客户端 28 项通过。全仓 fmt 仍有差异，Clippy 停在 Pi `stdio.rs:312` 冗余字段名，全套测试停在两项 Codex backend registration 的 worker 停止超时。C1/S1 保持未整体验收，H3 未改。
