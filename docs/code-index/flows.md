# 跨 crate 调用链

[代码索引](README.md) · [规范索引](../spec/README.md) · [验证入口](verification.md)

只列跨 owner 的稳定入口和方向，详细模块、符号和测试留在各 crate README。
箭头不是额外的依赖规则，也不是执行通过的证据。

> UI 正在从 GPUI 迁到 NSH。headless owner（`api`、`service`、`sessions`、`pi`、
> `domain`、`store`、`host`）仍是当前代码；GPUI 视图已移入各 crate 的 `reference/`，
> 只作行为迁移输入。现行 UI 入口是
> [`apps/octarium-client/src/nsh/`](../../apps/octarium-client/src/nsh/README.md)。

## 启动与依赖注入

[Client main](../../apps/octarium-client/src/main.rs) →
[IPC client](../../apps/octarium-client/src/ipc.rs) →
[daemon IPC](../../apps/octarium-daemon/src/ipc.rs) →
[daemon backend](../../apps/octarium-daemon/src/backend.rs)。
具体产品 agent 在 daemon 组合；client 不构造执行器。
迁移前的 GPUI 组合链保留在
[reference composition](../../apps/octarium-client/reference/app/)
和 [ui-app launch](../../crates/ui-app/reference/launch.rs)。

规范：[runtime composition](../spec/architecture/runtime-dependency-composition-contract.md)、
[activated preferences](../spec/workspace/client-preference-persistence-contract.md)。
验证：[Daemon](../../apps/octarium-daemon/README.md#tests-and-checks)。

## 会话发送与观察

[Sessions controller authority](../../crates/ui-sessions/src/controller/authority.rs) →
[typed requests](../../crates/ui-sessions/src/controller/typed_client/commands.rs) →
[API commands](../../crates/api/src/commands.rs) →
[prompt admission](../../crates/service/src/prompt.rs) →
[session runtime service](../../crates/sessions/src/service.rs) →
[Pi supervisor](../../crates/pi/src/process/supervisor.rs)。

回程从 Pi 解码与 [Domain projection](../../crates/domain/README.md#module-routes)
到保留快照，经 [typed client](../../crates/ui-sessions/src/controller/typed_client.rs)
采纳到 [client resource](../../crates/ui-sessions/src/resource/client.rs)，再由
[Message](../../crates/ui-message/README.md) / [Text](../../crates/ui-text/README.md) 呈现。
Runtime resource 与 client resource 是不同 owner。
saved opening 走 [opening](../../crates/service/src/opening.rs) 和
[Pi saved history](../../crates/pi/src/history/saved.rs)，不从只读历史入口推断已启动进程。

规范：[会话操作契约](../spec/sessions/README.md)、[Pi boundary](../spec/architecture/pi-rpc-gui-contract.md)。
验证：[Sessions](../../crates/ui-sessions/README.md#tests-and-scoped-verification)、
[Service tests](../../crates/service/README.md#tests)、
[Pi projection](../../crates/pi/tests/domain_projection.rs)。

## 子代理观察与子会话

[Pi bridge](../../crates/pi/assets/subagents_bridge.mjs) →
[wire observation](../../crates/pi/src/protocol/subagents/observation.rs) →
[Domain observation](../../crates/domain/src/session/subagents/observation.rs) → 保留 observation。
展示侧由 [Subagents browser/surface](../../crates/ui-subagents/README.md#follow-the-cross-owner-seams) 负责。

主动 inspection/child history 反向经过 [Sessions inspection](../../crates/ui-sessions/src/controller/inspection.rs) →
[Service inspection](../../crates/service/src/inspection.rs)、
[child history](../../crates/service/src/child_history.rs) 与
[watch invalidation](../../crates/service/src/child_history/watch.rs)。
未 hydrate 时保留真实的 messages/literal/task/output fallback。child steering 同样走 typed authority；
观察或视图存在不赋予 runtime start/stop 权限。

规范：[subagent observation](../spec/sessions/subagent-observation-contract.md)。
验证：[Subagents](../../crates/ui-subagents/README.md#tests-and-scoped-verification)、
[Service inspection tests](../../crates/service/src/tests/inspection.rs)、
[Pi bridge tests](../../crates/pi/tests/node/subagents_bridge.test.mjs)。

## 工作区选择与显式关闭

普通选择：[workspace navigation intents](../../crates/ui-workspace/src/navigation.rs) →
retained navigation →
[remote workspace observation](../../apps/octarium-client/src/ipc/workspace_client.rs) →
[daemon workspace owner](../../apps/octarium-daemon/src/backend/state.rs)。
普通选择保留 resident owners，不用旧 stop-before-mount 路线替代前台选择。

显式关闭：close intent →
[Sessions exact close](../../crates/ui-sessions/src/controller/authority/close.rs) →
[release](../../crates/service/src/release.rs)；未提交准备的连接所有权与 EOF 清理由
[close custody](../../crates/service/src/close_ownership.rs) 持有，不依赖 UI controller 存活。
普通选择、tab close、window close 和 headless rebind 不是同一个动作。
迁移前的 App close coordination 与 native close 在
[ui-app/reference](../../crates/ui-app/reference/app/)。

规范：[workspace 索引](../spec/workspace/README.md)、[retained owner](../spec/sessions/retained-runtime-owner-contract.md)。
状态：[当前 B3](../plans/current-status.md#后端当前完成到哪里)。
验证：[Host tests](../../crates/host/src/backend_host/tests.rs)。

## Dock 页面接入与恢复

迁移前链路（UI 重建的参考）：
[Framework registry](../../crates/ui-framework/reference/registry.rs) →
[Workspace registration](../../crates/ui-workspace/reference/registration.rs) →
[App feature hosting](../../crates/ui-app/reference/hosting.rs) → 各 feature 的 host/codec。
持久化数据由 [Store neutral dock](../../crates/store/src/workspaces/dock.rs) 定义，
[Dock snapshot](../spec/workspace/workspace-dock-snapshot-contract.md) 描述语义。
host key 不是 Backend 操作权限。

接入步骤：[adding a page](../../crates/ui-framework/docs/adding-a-page.md)。
验证：[Framework](../../crates/ui-framework/README.md#tests-and-scoped-checks)、
[Workspace tests](../../crates/ui-workspace/README.md)。

## 文件编辑与预览

[Files surface/editor](../../crates/ui-files/README.md#module-groups) → injected policy/job ports →
[file IPC](../../apps/octarium-client/src/ipc/files.rs) →
[Daemon file service](../../apps/octarium-daemon/src/backend/files.rs) →
[Store file mechanics](../../crates/store/src/files/service.rs)。
路径验证、冲突检测、图像分块和 native watch 资源由 daemon 负责；client 保留 buffer、draft 和呈现。
保存、draft delivery 和 close 保留原请求与 canonical buffer 的身份。
Markdown/Mermaid preview 由 Files 请求并交给 [Text renderer](../../crates/ui-text/README.md)。

规范：[syntax binding](../spec/ui/syntax-resource-binding-contract.md)、
[Markdown/file links](../spec/ui/markdown-rendering-contract.md)、
[file admission](../spec/architecture/pi-rpc-gui-contract.md)。
验证：[Files](../../crates/ui-files/README.md#tests-and-scoped-checks)、
[Daemon file integration](../../apps/octarium-daemon/README.md#tests-and-checks)。
