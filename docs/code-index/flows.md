# 跨 crate 调用链

[代码索引](README.md) · [规范索引](../spec/README.md) · [验证入口](verification.md)

只列跨 owner 的稳定入口和方向，详细模块、符号和测试留在各 crate README。
下列路线按当前源码定位，箭头不是额外的依赖规则，也不是本轮执行通过的证据。

## 启动与依赖注入

[Client main](../../apps/octarium-client/src/main.rs) →
[bootstrap](../../apps/octarium-client/src/composition/bootstrap.rs) →
[native composition](../../apps/octarium-client/src/windows/native.rs) →
[ui-app launch](../../crates/ui-app/src/launch.rs) →
[AppView](../../crates/ui-app/src/app.rs)。后台连接从
[RemoteStartup](../../apps/octarium-client/src/app/startup/remote.rs) 进入
[client IPC](../../apps/octarium-client/src/ipc.rs)，连接
[daemon IPC](../../apps/octarium-daemon/src/ipc.rs) 与
[daemon backend](../../apps/octarium-daemon/src/backend.rs)。具体产品 agent 在 daemon
组合；client 不构造执行器。通过 app ports 发布保留的 feature owners；Shell 只挂载 supplied slots。

规范：[runtime composition](../spec/architecture/runtime-dependency-composition-contract.md)、
[activated preferences](../spec/workspace/client-preference-persistence-contract.md)。
验证：[Client/daemon tests](../../apps/octarium-daemon/README.md#tests-and-checks)、
[App tests](../../crates/ui-app/README.md#tests-and-checks)。

## 会话发送与观察

[Sessions panel/composer](../../crates/ui-sessions/README.md#panel-and-composer-branches) →
[controller authority](../../crates/ui-sessions/src/controller/authority.rs) →
[retained typed requests](../../crates/ui-sessions/src/controller/typed_client/commands.rs) →
[API commands](../../crates/api/src/commands.rs) →
[Backend prompt admission](../../crates/service/src/prompt.rs) →
[session runtime service](../../crates/sessions/src/service.rs) →
[Pi supervisor](../../crates/pi/src/process/supervisor.rs)。

回程从 Pi 解码与 [Domain projection](../../crates/domain/README.md#module-routes)
到 Backend retained snapshots，经 [typed client](../../crates/ui-sessions/src/controller/typed_client.rs)
采纳到 [client resource](../../crates/ui-sessions/src/resource/client.rs)，再由
[Message](../../crates/ui-message/README.md) / [Text](../../crates/ui-text/README.md)呈现。
Backend runtime resource 与 GPUI client resource 是不同 owner。
saved opening 走 [Backend opening](../../crates/service/src/opening.rs) 和
[Pi saved history](../../crates/pi/src/history/saved.rs)，不应从只读历史入口推断已启动进程。

规范：[会话操作契约](../spec/sessions/README.md)、[Pi boundary](../spec/architecture/pi-rpc-gui-contract.md)。
验证：[Sessions controller/panel](../../crates/ui-sessions/README.md#tests-and-scoped-verification)、
[Backend typed tests](../../crates/backend/README.md#tests-and-scoped-checks)、
[Pi projection](../../crates/pi/tests/domain_projection.rs)。

## 子代理观察与子会话

[Pi bridge](../../crates/pi/assets/subagents_bridge.mjs) →
[wire observation](../../crates/pi/src/protocol/subagents/observation.rs) →
[Domain observation](../../crates/domain/src/session/subagents/observation.rs) → Backend/Sessions 的 retained observation。
[App source assembly](../../crates/ui-app/src/hosting/subagents.rs) 组合来源供
[Subagents browser/surface](../../crates/ui-subagents/README.md#follow-the-cross-owner-seams)展示。

主动 inspection/child history 反向经过 [Sessions inspection](../../crates/ui-sessions/src/controller/inspection.rs)
和 authority，进入 [Backend inspection](../../crates/service/src/inspection.rs)、
[child history](../../crates/service/src/child_history.rs) 与
[watch invalidation](../../crates/service/src/child_history/watch.rs)。
结果由 [canonical child transcript](../../crates/ui-subagents/src/stream/canonical.rs) 交给共享 Message；
未 hydrate 时保留真实的 messages/literal/task/output fallback。child steering 也通过 typed authority，
观察或视图存在不赋予 runtime start/stop 权限。

规范：[subagent observation](../spec/sessions/subagent-observation-contract.md)。
验证：[Subagents tests](../../crates/ui-subagents/README.md#tests-and-scoped-verification)、
[Backend inspection tests](../../crates/service/src/tests/inspection.rs)、
[Pi bridge tests](../../crates/pi/tests/node/subagents_bridge.test.mjs)。

## 工作区选择与显式关闭

普通选择：[workspace navigation intents](../../crates/ui-workspace/src/navigation.rs) →
[App residents/foreground mounting](../../crates/ui-app/src/app/navigation.rs) ↔
[Client retained navigation](../../apps/octarium-client/src/app/startup/navigation.rs) →
[remote workspace observation](../../apps/octarium-client/src/ipc/workspace_client.rs) →
[daemon workspace owner](../../apps/octarium-daemon/src/backend/state.rs)。
当前普通选择保留 resident owners，不调用旧 stop-before-mount 路线替代前台选择。

显式关闭：framework 捕获 close intent →
[App close coordination](../../crates/ui-app/src/app/host_close.rs) →
[Sessions exact close](../../crates/ui-sessions/src/controller/authority/close.rs) →
[Backend release](../../crates/service/src/release.rs)；未提交准备的连接所有权与 EOF 清理由
[close custody](../../crates/service/src/close_ownership.rs) 持有，不依赖 UI controller 存活。原生窗口关闭由
[App native close](../../crates/ui-app/src/app/native.rs) 另行协调 feature 与 writer，
具体 adapter 在 [Client persistence](../../apps/octarium-client/src/app/persistence.rs)。
这些路线共享资源身份约束，但普通选择、tab close、window close、headless rebind 不是同一个动作。

规范：[workspace 索引](../spec/workspace/README.md)、[retained owner](../spec/sessions/retained-runtime-owner-contract.md)。
状态：[当前 B3](../plans/current-status.md#后端当前完成到哪里)。
验证：[App navigation controls](../../crates/ui-app/src/app/tests/selected_controls/navigation_controls.rs)、
[Client/daemon navigation controls](../../crates/client-daemon-tests/tests/client_startup.rs)、
[Backend host tests](../../crates/host/src/backend_host/tests.rs)。

## Dock 页面接入与恢复

[Framework registry](../../crates/ui-framework/src/registry.rs) / [close protocol](../../crates/ui-framework/src/close.rs) →
[Workspace registration](../../crates/ui-workspace/src/registration.rs) →
[App feature hosting](../../crates/ui-app/src/hosting.rs) → 各 feature 的 host/codec。
持久化由 [Store neutral dock](../../crates/store/src/workspaces/dock.rs) 定义数据，
[Framework snapshot](../../crates/ui-framework/src/snapshot.rs) 负责 UI 转换，
[Client capture](../../apps/octarium-client/src/loader/capture.rs) 连接实际保存/恢复。
host key 不是 Backend 操作权限。

规范：[Dock snapshot](../spec/workspace/workspace-dock-snapshot-contract.md)；
接入步骤：[adding a page](../../crates/ui-framework/docs/adding-a-page.md)。
验证：[Framework tests](../../crates/ui-framework/README.md#tests-and-scoped-checks)、
[Workspace tests](../../crates/ui-workspace/README.md)。

## 文件编辑与预览

[App file host](../../crates/ui-app/src/app/host_files.rs) →
[Files surface/editor](../../crates/ui-files/README.md#module-groups) → injected policy/job ports →
[Client editor adapter](../../apps/octarium-client/src/files/access.rs) →
[file IPC](../../apps/octarium-client/src/ipc/files.rs) →
[Daemon file service](../../apps/octarium-daemon/src/backend/files.rs) →
[Store file mechanics](../../crates/store/src/files/service.rs)。
路径验证、冲突检测、图像分块和 native watch 资源由 daemon 负责；client 保留 buffer、draft 和呈现。
保存、draft delivery 和 close 保留原请求与 canonical buffer 的身份。
设置变更由 [App syntax binding](../../crates/ui-app/src/app/syntax.rs) 连接
[Settings](../../crates/ui-settings/README.md)、[Syntax service](../../crates/ui-syntax/README.md)
和已有 Files buffer；Markdown/Mermaid preview 由 Files 请求并交给
[Text renderer](../../crates/ui-text/README.md)。

规范：[syntax binding](../spec/ui/syntax-resource-binding-contract.md)、
[Markdown/file links](../spec/ui/markdown-rendering-contract.md)、
[file admission](../spec/architecture/pi-rpc-gui-contract.md)。
验证：[Files controls](../../crates/ui-files/README.md#tests-and-scoped-checks)、
[Daemon file integration](../../crates/client-daemon-tests/tests/files.rs) / [production client controls](../../crates/client-daemon-tests/tests/client_startup.rs)、
[App file controls](../../crates/ui-app/src/app/tests/selected_controls/file_controls.rs)。
