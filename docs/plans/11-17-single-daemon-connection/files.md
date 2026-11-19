# 分层文件与责任清单

[计划](README.md) · [设计](design.md) · [实施门禁](implement.md)

**状态：原单连接方案的预期修改面，不是当前已修改清单。** 强制 Unix PTY 复用与通用流框架
不再是实施目标；当前入口见 [承载隔离设计](abstraction.md)，实际改动和验证见 [记录](records.md)。
以下路径以 2026-11-17 计划工作树为基线；实施时先读各 crate
README 与相关 contract。新模块名仅为拆分建议，先用现有 facade，达到职责边界再移动文件。

## 1. Protocol：字节、信封、协商

| 当前入口 | 预期改造／验证 |
| --- | --- |
| `crates/protocol/src/frame.rs` | 非零逻辑 stream 路由、帧／channel 合法矩阵、connection／stream 错误分类 |
| `crates/protocol/src/pty_output.rs` | 保持二进制 codecs，扩展 stream open／close／reset 的承载，不引入 Workspace DTO |
| `crates/protocol/src/limits.rs` | 区分 negotiated limit、implementation quota、stream count、frame／chunk／aggregate；校验前置 |
| `crates/protocol/src/chunk.rs` | chunk 可交错，完整对象不可绕过 aggregate／per-flow admission |
| `crates/protocol/src/version.rs` | 经评审的 protocol/minimum 变更与新旧 peer 拒绝矩阵 |
| `crates/protocol/README.md` | 更新 framing／stream contract 与 tests 路由 |

不在这一层实现 grant、Workspace lease、重连或 provider 判断。

## 2. Transport：实际 IO 与逻辑流 seam

| 当前入口 | 预期改造／验证 |
| --- | --- |
| `crates/transport/src/lanes/unix.rs` | 完整帧写入、真实 write deadline、部分写错误关闭、shutdown 唤醒 |
| `crates/transport/src/output.rs` | 从第二 Unix 连接的 output connector 过渡为可注入逻辑 IO handles；logical cancel 不关闭共享 link |
| `crates/transport/src/session.rs` | 共同 handshake／identity／negotiated limits；不接管业务恢复 |
| `crates/transport/README.md` | 注入 seam、物理／逻辑关闭边界及平台状态 |
| `docs/plans/11-10-quic-direct-remote/contracts.md` | 只提交变更提案，经 integration owner 批准后更新；不直接改冻接口 |
| `docs/plans/11-10-quic-direct-remote/tasks/06-client-link.md` | 协调唯一 BackendLink，不再平行创建 Unix-only recovery owner |

QUIC 继续由现有远程 adapter 层承载；本计划不把 QUIC／TLS 栈加入本地传输依赖。

## 3. Wire：业务 DTO 与边界转换

| 当前入口 | 预期改造／验证 |
| --- | --- |
| `crates/wire/src/lifecycle.rs` | binding acquire／release、request addressing、registry observation 相关 DTO；保留 Workspace 路由 |
| `crates/wire/src/pty.rs` | attach/grant 与逻辑承载映射、精确 lease；metadata／status 仍为 typed DTO |
| `crates/wire/src/session/patch.rs` | runtime release／resource removal 的清晰转换和 atomic apply |
| `crates/wire/src/session/window.rs` | source provenance 不因 window 截断丢失；visible facet 不代替 source version |
| `crates/wire/src/catalog.rs` | 必要 API event/query 语义变化的双向转换，非 transport execution |
| `crates/wire/src/lib.rs` | schema 窗口／capability 与兼容矩阵 |
| `crates/wire/README.md` | binding、registry、source fence 与 stream capability 的边界 |

若 facade 变大，可按现有 `lifecycle.rs`＋`lifecycle/` 拆分；不移动到 protocol，也不以
`#[path]` 保留旧文件布局。

## 4. Client：backend connection owner 与 IPC adapter

| 当前入口 | 预期改造／验证 |
| --- | --- |
| `apps/octarium-client/src/ipc.rs` | 注册连接 owner／mapping／调度私有模块；保留 feature seams |
| `apps/octarium-client/src/ipc/control.rs` | control 不再独立重连；原 operation 的 custody 固定原 generation，显式新意图用当前 link |
| `apps/octarium-client/src/ipc/remote.rs` | 连接级 wire allocator／pending、唯一 writer、协商配额与 first-cause fence |
| `apps/octarium-client/src/ipc/remote/reader.rs` | 唯一 reader：result／subscription／PTY demux，无阻塞业务等待 |
| `apps/octarium-client/src/ipc/remote/subscription.rs` | 独立 subscription incarnation、精确 unsubscribe、replacement headroom |
| `apps/octarium-client/src/ipc/backend.rs` | acquired backend 消费共享连接；service-scoped API sequence；API↔wire mapping；release reducer／history invalidation |
| `apps/octarium-client/src/ipc/backend/history.rs` | source／opening fence、stale／late completion 拒绝，读取仍显式 demand |
| `apps/octarium-client/src/ipc/backend/permissions.rs` | 独立 grant custody／可确认撤销；审计错误时全连接断开条件 |
| `apps/octarium-client/src/ipc/pty/output/scopes.rs` | 从 WorkspaceKey 全量 revoke 改为 binding／generation 精确 scope |
| `apps/octarium-client/src/ipc/pty/output.rs` | 从物理 reader 改逻辑 inbox，保留 cursor／credit／Gap／End／metadata 状态机 |
| `apps/octarium-client/src/ipc/pty/output/input.rs` | 原始输入 receipt 与 logical stream 路由；Unknown 不重放 |
| `apps/octarium-client/src/nsh/runtime/backend_owner.rs` | 继续作为 runtime 获取 typed backend owner 的桥；不在 UI 扩散 socket owner |
| `apps/octarium-client/src/nsh/runtime/workspace.rs` | 切换／辅助 editor／terminal holder 获取独立 binding，drop 精确释放 |
| `apps/octarium-client/src/nsh/runtime/projection.rs` | registry owner 投影、局部 degraded／resync；旧 generation 不覆盖当前状态 |
| `apps/octarium-client/src/nsh/runtime/history.rs` | 显式分页与 source fence 整合、page/live ancestry join 回归，不承担 IO |

建议在现有 `ipc/` 下收拢 connection owner、request identity 与 writer scheduling；不要让
`remote.rs` 同时积累所有新状态。命名及移动在对应任务内确认，不先建空壳 facade。

测试优先扩展 `apps/octarium-client/src/ipc/remote/tests.rs`、
`apps/octarium-client/src/ipc/backend/tests/observation.rs`、
`apps/octarium-client/src/ipc/backend/tests/session_updates.rs`、
`apps/octarium-client/src/ipc/backend/history/tests.rs` 及 `apps/octarium-client/src/ipc/pty/output/tests.rs`。
测试所在当前 module 路由需在实施前确认，不能用过期包名填回归报告。

## 5. Daemon：连接路由与 authority

| 当前入口 | 预期改造／验证 |
| --- | --- |
| `apps/octarium-daemon/src/main.rs` | 迁移后 listener 只接受新业务 handshake；旧 OutputBind 分流按版本门禁退役 |
| `apps/octarium-daemon/src/ipc/connection/serve.rs` | 一个 reader、origin 下 binding registry／cleanup；慢操作异步 admission |
| `apps/octarium-daemon/src/ipc/connection/writer.rs` | 公平多 flow、有界 control reserve、chunk scheduling、真实 write failure fence |
| `apps/octarium-daemon/src/ipc/connection/subscription.rs` | 独立 binding／subscription、aggregate quota 与 replacement 余量 |
| `apps/octarium-daemon/src/ipc/connection/subscription_patch.rs` | 与权威 retained row 一致的 release baseline；projection 后再 diff 不变 |
| `apps/octarium-daemon/src/ipc/dispatch.rs` | binding／workspace／origin 校验，API request／cancel／outcome 路由 |
| `apps/octarium-daemon/src/ipc/dispatch/receipts.rs` | 原始 request 映射与递归 retained query，stable operation ID 不改 |
| `apps/octarium-daemon/src/ipc/ledger.rs` | observer 映射、bounded anti-replay／attach evidence、expiry／Unknown |
| `apps/octarium-daemon/src/ipc/pty_output.rs` | 提取与 Unix socket 无关的 authorize／pump／input state machine，接共享调度器 |
| `apps/octarium-daemon/src/backend/state.rs` | origin 下 binding 生命周期、引用计数、binding 级 close owner／撤销；accepted work 保留 |
| `apps/octarium-daemon/src/backend/state/pty_output.rs` | grant scope、attach high-water、redeem／revoke／teardown quota |
| `apps/octarium-daemon/README.md` | 更新 origin／binding、单连接故障域、PTY 平台状态和 logging |

测试扩展 `apps/octarium-daemon/src/ipc/connection/tests/writer.rs`、
`apps/octarium-daemon/src/ipc/connection/tests/resync.rs`、
`apps/octarium-daemon/src/backend/state/pty_output/tests.rs` 与 ledger／receipt tests；新增跨 binding
和长寿命共享 origin 场景，不只复用单 Workspace happy path。

## 6. API／service／host／UI：只改各自语义

| 当前入口 | 预期改造／验证 |
| --- | --- |
| `crates/api/src/requests.rs` | 复用 `RequestSequence`，保持 ServiceId；不放 wire ID allocator |
| `crates/api/src/events.rs`、`crates/api/src/snapshots.rs` | 如确需语义区分／registry-only seam，在此定义中立契约；不加 socket 字段 |
| `crates/service/src/backend/lifecycle/release.rs` | runtime release 与 captured resource removal 的权威发布 |
| `crates/service/src/backend/lifecycle/close_ownership.rs` | 继续消费 host-local custody；不感知 BindingId／origin wire 值 |
| `crates/service/src/backend/history/pages.rs`、`crates/service/src/backend/lifecycle/opening/pages.rs` | 保留 reader view／opening/native identity／late completion fencing，补测试 |
| `crates/store/src/workspaces/api.rs` | 共享 registry authority lock 下 capture snapshot／durable revision＋注册有界 listener；store-native 通知，无 wire／connection 类型 |
| `crates/store/src/workspaces/api/registry.rs`、`crates/store/src/workspaces/api/sessions.rs`、`crates/store/src/workspaces/api/removal.rs` | 所有实际 commit／adoption 统一通知屏障，含 captured removal 和 client-write refresh／部分失败 |
| `crates/store/src/persistence/preferences/client_store.rs`、`crates/store/src/persistence/split_store/coordinator.rs` | durable membership 写入后的 authority adoption／通知覆盖，无 Workspace worker 时也正确 |
| `crates/service/src/backend/handle.rs`、`crates/service/src/backend/worker.rs` | 保留 Workspace hub 原子性；不再将各 worker 的 registry polling 当唯一全局 live 来源 |
| `crates/host/src/backend_host/owner.rs` | 保管／暴露同一 registry authority，daemon 适配中立 observation；不引入 transport owner |
| `crates/ui/ui-sessions/src/controller/workspace.rs` | 与 release/remove 权威语义一致的 projection；不因 link 共享合并 Backend |
| `crates/ui/ui-message/src/transcripts/history.rs` | 既有 page/live join 的 branch、missing parent／duplicate、handoff 测试 |
| `crates/ui/ui-terminal/src/controller/runtime/tests/output.rs` | parser-consumed credit／Gap／End／metadata／detach 的承载无关回归 |

仅修改契约确有变化的 scoped README/spec；其他历史计划不改写为“已完成”。最终生产修改清单
与实际移动的 module 由 records 记录，不能把本文预期清单当作实施证据。
