# 跨 crate 调用链

[代码索引](README.md) · [规范索引](../spec/README.md) · [验证入口](verification.md)

只列跨 owner 的稳定入口和方向，详细模块、符号和测试留在各 crate README。
箭头不是额外的依赖规则，也不是执行通过的证据。

> UI 正在从 GPUI 迁到 NSH。headless owner（`api`、`service`、`sessions`、`pi`、
> `domain`、`store`、`host`）仍是当前代码；旧 GPUI 参考源码已删除，可从 Git 历史追溯。
> 现行 UI 入口是
> [`apps/octarium-client/src/nsh/`](../../apps/octarium-client/src/nsh/README.md)。

## 启动与依赖注入

[Client main](../../apps/octarium-client/src/main.rs) →
[IPC client](../../apps/octarium-client/src/ipc.rs) →
[daemon IPC](../../apps/octarium-daemon/src/ipc.rs) →
[daemon backend](../../apps/octarium-daemon/src/backend.rs)。
具体产品 agent 在 daemon 组合；client 不构造执行器。
迁移前的 GPUI 组合链仅保留在 Git 历史中。

规范：[runtime composition](../spec/architecture/runtime-dependency-composition-contract.md)、
[activated preferences](../spec/workspace/client-preference-persistence-contract.md)。
验证：[Daemon](../../apps/octarium-daemon/README.md#tests-and-checks)。

## 会话发送与观察

[Sessions mailbox](../../crates/ui-sessions/src/controller/mailbox.rs) →
[original-request custody](../../crates/ui-sessions/src/controller/custody.rs) 与
[actions](../../crates/ui-sessions/src/controller/actions.rs) / [drafts](../../crates/ui-sessions/src/controller/drafts.rs) / [queue](../../crates/ui-sessions/src/controller/queue.rs) →
[API commands](../../crates/api/src/commands.rs) →
[prompt admission](../../crates/service/src/prompt.rs) →
[session runtime service](../../crates/sessions/src/service.rs) →
[Pi supervisor](../../crates/pi/src/process/supervisor.rs)。

回程从 Pi 解码与 [Domain projection](../../crates/domain/README.md#module-routes)
到保留快照，经 [workspace client](../../crates/ui-sessions/src/controller/workspace/client.rs)
和 [mailbox](../../crates/ui-sessions/src/controller/mailbox.rs) 发布到 client，
再由 [Message](../../crates/ui-message/README.md) / [Text](../../crates/ui-text/README.md) 呈现。
Runtime owner 与 client 观察／草稿 owner 不同；这里不再存在旧 typed-client/resource 层。
saved opening 走 [opening](../../crates/service/src/opening.rs) 和
[Pi saved history](../../crates/pi/src/history/saved.rs)，不从只读历史入口推断已启动进程。

规范：[会话操作契约](../spec/sessions/README.md)、[Pi boundary](../spec/architecture/pi-rpc-gui-contract.md)。
验证：[Sessions](../../crates/ui-sessions/README.md#tests)、
[Service tests](../../crates/service/README.md#tests)、
[Pi projection](../../crates/pi/tests/domain_projection.rs)。

## 子代理观察与子会话

[Pi bridge](../../crates/pi/assets/subagents_bridge.mjs) →
[wire observation](../../crates/pi/src/protocol/subagents/observation.rs) →
[Domain observation](../../crates/domain/src/session/subagents/observation.rs) → 保留 observation。
展示侧由 [Subagents pane/reading](../../crates/ui-subagents/README.md#current-compiled-boundary) 负责。

主动 inspection/child history 反向经过 [Sessions inspections](../../crates/ui-sessions/src/controller/inspections.rs) →
[Service](../../crates/service/src/lib.rs)、
[child history](../../crates/service/src/child_history.rs) 与
[watch invalidation](../../crates/service/src/child_history/watch.rs)。
未 hydrate 时保留真实的 messages/literal/task/output evidence；完整 reading 走共享行投影。
当前 NSH 未挂载 child steering、workspace browser 或 Agent Dock；旧契约不代表这些能力已接入。
观察或视图存在不赋予 runtime start/stop 权限。

规范：[subagent observation](../spec/sessions/subagent-observation-contract.md)。
验证：[Subagents](../../crates/ui-subagents/README.md#tests-and-scoped-verification)、
[Service inspection tests](../../crates/service/src/tests/inspection.rs)、
[Pi bridge tests](../../crates/pi/tests/node/subagents_bridge.test.mjs)。

## 工作区选择与显式关闭

普通选择：[client selection](../../apps/octarium-client/src/nsh/selection.rs) 与
[NSH navigation](../../apps/octarium-client/src/nsh/ui/shell/sidebar.rs) →
[remote workspace observation](../../apps/octarium-client/src/ipc/workspace.rs) →
[daemon workspace owner](../../apps/octarium-daemon/src/backend/state.rs)。
普通选择不授权停止 daemon-owned execution；旧 resident/Dock 生命周期是否已迁移，
以 [NSH 当前挂载范围](../../apps/octarium-client/src/nsh/README.md) 为准。

显式 retained-session close 尚未挂载，不能把旧 UI close 链当成当前入口。
Backend 的 [release](../../crates/service/src/release.rs)、未提交准备的连接所有权与 EOF 清理由
[close custody](../../crates/service/src/close_ownership.rs) 持有，不依赖 UI controller 存活。
普通选择、tab close、window close 和 headless rebind 不是同一个动作。
迁移前的 App close coordination 与 native close 仅保留在 Git 历史中。

规范：[workspace 索引](../spec/workspace/README.md)、[retained owner](../spec/sessions/retained-runtime-owner-contract.md)。
状态：[当前 B3](../plans/current-status.md#后端当前完成到哪里)。
验证：[Host tests](../../crates/host/src/backend_host/tests.rs)。

## Dock 页面接入与恢复

旧 Framework registry、Workspace registration 与 App feature hosting 参考源码已删除；
现行接入边界见 [NSH implementation](../../apps/octarium-client/src/nsh/README.md)。
持久化数据由 [Store neutral dock](../../crates/store/src/workspaces/dock.rs) 定义，
[Dock snapshot](../spec/workspace/workspace-dock-snapshot-contract.md) 描述语义。
host key 不是 Backend 操作权限。

页面接入与验证以 [Client](../../apps/octarium-client/README.md) 的当前实现为准；
删除旧参考代码不代表 Dock 行为已完成迁移。

## 文件编辑与预览

[Files surface/editor](../../crates/ui-files/README.md#module-groups) → `WorkspaceService`/`SourceFiles`/`GitService` seams →
[file IPC adapters](../../apps/octarium-client/src/ipc/files.rs) →
[Daemon file service](../../apps/octarium-daemon/src/backend/files.rs) →
[Store file mechanics](../../crates/store/src/files/service.rs)。
路径验证、冲突检测、图像分块和 native watch 资源由 daemon 负责；client 保留 buffer、draft 和呈现。
保存、draft delivery 和 close 保留原请求与 canonical buffer 的身份。
Markdown/Mermaid preview 由 Files 请求并交给 [Text renderer](../../crates/ui-text/README.md)。

规范：[syntax binding](../spec/ui/syntax-resource-binding-contract.md)、
[Markdown/file links](../spec/ui/markdown-rendering-contract.md)、
[file admission](../spec/architecture/pi-rpc-gui-contract.md)。
验证：[Files](../../crates/ui-files/README.md#tests-and-scoped-checks)、
[Daemon file checks](../../apps/octarium-daemon/README.md#tests-and-checks)（旧独立集成包已退役）。

## 终端输出：Unix当前链与跨平台计划

当前Unix：daemon [PTY owner](../../apps/octarium-daemon/src/backend/pty.rs) →
[独立二进制output lane](../../apps/octarium-daemon/src/ipc/pty_output.rs) →
client [有界inbox／异步credit](../../apps/octarium-client/src/ipc/pty/output.rs) →
[VT runtime](../../crates/ui-terminal/src/controller/runtime.rs) → retained native terminal host。
`pty.output.attach` 经控制RPC取得一次性grant；`Consumed`只确认实际VT应用字节。
`pty.read` 保留诊断，不是生产runtime自动回退路径；输入、resize、close仍走控制RPC。

[二进制输出流计划](../plans/11-14-tty-binary-stream/README.md)中的Unix路径已实现；
Windows Named Pipe／remote QUIC adapter与原生性能验收仍未完成。
[文件与 owner 清单](../plans/11-14-tty-binary-stream/files.md)、
[平台前置](../plans/11-14-tty-binary-stream/platforms.md)和
[验证门禁](../plans/11-14-tty-binary-stream/implement.md)独立记录，不能据此推断 Windows 或远程业务已经可用。
