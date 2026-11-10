# 工作区、Dock 与持久化契约

[规范总览](../README.md) · [Desktop owners](../../code-index/desktop/README.md) · [调用链](../../code-index/flows.md#工作区选择与显式关闭)

普通前台选择与显式 close/release/rebind 有不同调用链。当前应用保留 workspace residents；
早期 stop-before-mount 的检查点不适用于普通选择。

| 契约 | 使用时机 | 状态 |
| --- | --- | --- |
| [Workspace switching and retained resources](workspace-switch-contract.md) | capture/preflight、显式释放、exact stop/drain、host replacement/recovery | 当前；开头的 pending-selection 设计是历史 |
| [Workspace dock snapshot](workspace-dock-snapshot-contract.md) | 中立布局数据、UI adapter、wire compatibility、observer snapshots、Terminal/Subagents 恢复 | 当前 |
| [Activated client preferences](client-preference-persistence-contract.md) | split generation、偏好/Dock writer、恢复、注册/移除和最终 close deadline | 当前 |

## 当前代码入口

- 前台选择与 retained navigation：[Client](../../../apps/octarium-client/README.md)；
  迁移前的 GPUI 实现在 `apps/octarium-client/reference/app/startup/`。
- 应用关闭与资源协调：[ui-app](../../../crates/ui-app/README.md)。
- 中立持久化与写入：[Store](../../../crates/store/README.md)、[API](../../../crates/api/README.md)。
- Dock 中立呈现：[ui-workspace](../../../crates/ui-workspace/README.md)；page identity、restore、close：
  [ui-framework](../../../crates/ui-framework/README.md)。

本地 B3 结论见[当前状态](../../plans/current-status.md#后端当前完成到哪里)。
远程能力仍在[计划目录](../../plans/README.md)。相应测试与命令见[验证入口](../../code-index/verification.md)。
