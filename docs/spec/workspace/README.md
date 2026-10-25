# 工作区、Dock 与持久化契约

[规范总览](../README.md) · [Desktop owners](../../code-index/desktop/README.md) · [调用链](../../code-index/flows.md#工作区选择与显式关闭)

普通前台选择与显式 close/release/rebind 有不同调用链。当前应用保留 workspace residents；
不要将早期 stop-before-mount 的检查点误套到普通选择。

| 契约 | 使用时机 | 状态与边界 |
| --- | --- | --- |
| [Workspace switching and retained resources](workspace-switch-contract.md) | capture/preflight、显式释放、exact stop/drain、host replacement/recovery | 当前 release/host 参考；开头 pending-selection 设计是历史，当前选择路线见下方 |
| [Workspace dock snapshot](workspace-dock-snapshot-contract.md) | 中立布局数据、UI adapter、wire compatibility、observer snapshots、Terminal/Subagents 恢复 | 当前契约；各阶段的 backend/typed UI 验证范围保留原意 |
| [Activated client preferences](client-preference-persistence-contract.md) | split generation、偏好/Dock writer、恢复、注册/移除和最终 close deadline | 当前契约；旧 UI 模块名通过现行 owner README 定位 |

## 当前代码入口

- 前台选择：[App navigation](../../../crates/ui-app/src/app/navigation.rs) 与
  [Desktop retained navigation](../../../apps/minipi-desktop/src/composition/startup/navigation.rs)。
- 应用关闭与资源协调：[ui-app](../../../crates/ui-app/README.md)；具体 adapter 和 writer：
  [Desktop](../../../apps/minipi-desktop/README.md)；中立持久化和本地 owner：[Backend](../../../crates/backend/README.md)。
- Dock 中立呈现：[ui-workspace](../../../crates/ui-workspace/README.md)；通用 page identity、restore、close：
  [ui-framework](../../../crates/ui-framework/README.md)。

本地 B3 的任务结论见[当前状态](../../plans/current-status.md#后端当前完成到哪里)。
远程能力仍在[计划目录](../../plans/README.md)，缺失 retention research 是历史引用，
不是本轮补写或实现的规范。相应测试与命令见[验证入口](../../code-index/verification.md)。
