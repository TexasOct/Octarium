# 审查基线与证据

[计划](README.md) · [实施与门禁](implement.md) · [旧计划完整记录](../../../.archive/11-17-session-message-window/records.md)

上一会话审查了 `main` 的 `3291eb74` 及当时的工作区。它记录了普通流式显示、历史读取和尾端跟随可用，也指出完整链路尚未验收。任务重组时在 `05863bf6` 复核了下列生产入口：

| 项目 | 复核证据与边界 |
| --- | --- |
| 游标失效 | [NSH 的历史入口](../../../apps/octarium-client/src/nsh/window/session.rs#L48)进入现有 pager；[查询准入](../../../crates/ui-sessions/src/controller/history.rs#L769)从 `next_older` 取边界，自动重试仅针对 Busy/QueueFull；[服务端](../../../crates/service/src/backend/history/pages.rs#L97)将 stale view 报作 ReadFailed。生产 Tail 恢复未验收。 |
| 翻页跳过 | [HistoryPager::apply_page](../../../crates/ui-sessions/src/controller/history.rs#L164)把旧页前插，超 4096 时可能从同一端删除并继续推进游标。生产未接入独立 `MessageWindow` 状态机；本次未跑原生滚动。 |
| B5 | [既有 service 测试](../../../crates/service/src/backend/tests/preview_lane/custody/rpc_suffix.rs#L23)锁定当前阻塞行为：相关历史回执无法越过拒绝的 head。[预览结束投影](../../../crates/domain/src/session/projection/order.rs#L180)没有把匹配预览的正文合入 end；短 end 丢后缀是代码路径风险，尚未在真实 Pi 复现。旧计划已记录的 FIFO 正文保留和历史冲突回归不等于 B5 关闭。 |
| 历史页字节上限 | [页限制](../../../crates/agent-protocol/src/history.rs#L14)只按条数（最多 512）；open 另有 metadata 预算。[IPC reader](../../../apps/octarium-client/src/ipc/remote/reader.rs#L20)跨分片汇总 `HistoryData`，单帧限额不约束累积页负载。未验收扫描、整页与接收累积的字节上限。 |
| P2 | [现有字段补丁](../../../crates/wire/src/conversation/patch.rs#L454)已做版本校验，streaming 字段仍整体替换。历史页的 `HistoryData` 是另一条链路，不是实时 `StreamDelta`。 |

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
