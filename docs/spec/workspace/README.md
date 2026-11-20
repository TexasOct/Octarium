# 工作区、Dock 与持久化契约

[规范总览](../README.md) · [Desktop owners](../../code-index/desktop/README.md) · [调用链](../../code-index/flows.md#工作区选择与显式关闭)

普通前台选择与显式 close/release/rebind 有不同调用链。当前应用保留 workspace residents；
早期 stop-before-mount 的检查点不适用于普通选择。

| 契约 | 使用时机 | 状态 |
| --- | --- | --- |
| [Workspace switching and retained resources](workspace-switch-contract.md) | capture/preflight、显式释放、exact stop/drain、host replacement/recovery | 当前；开头的 pending-selection 设计是历史 |
| [Workspace dock snapshot](workspace-dock-snapshot-contract.md) | 中立布局数据、UI adapter、wire compatibility、observer snapshots、Terminal/Subagents 恢复 | 当前 |
| [Activated client preferences](client-preference-persistence-contract.md) | split generation、偏好/Dock writer、恢复、注册/移除和最终 close deadline | 当前 |

## 工作区归档

在侧栏右键归档单个工作区；在侧栏底部的「Daemon 归档」中恢复当前连接的 daemon 上的工作区。归档保留原工作区 ID、项目和会话历史。Daemon 在归档成功前确认会话释放和资源退出，之后拒绝重新打开该工作区。正在执行任务、有运行中的终端或还有其他连接在观察时，不强制归档。恢复只让工作区重新可选，不主动启动会话。

文件树订阅、打开的文件、草稿和操作权限按工作区 ID 隔离。规范化绝对根路径相同且仍指向同一目录的工作区可以共享底层原生监听；各自保留目录订阅和变更队列。归档只撤销目标工作区，其他订阅继续接收变更。不同绝对路径（例如不同 worktree）不共享监听。

## 当前代码入口

- 前台选择与 retained navigation：[Client](../../../apps/octarium-client/README.md)；
  迁移前的 GPUI 实现仅保留在 Git 历史中。
- 应用关闭与资源协调：[NSH App](../../../apps/octarium-client/src/nsh/README.md)；尚未挂载。
- 中立持久化与写入：[Store](../../../crates/store/README.md)、[API](../../../crates/api/README.md)。
- Dock 呈现与 page identity、restore、close：尚未挂载；原 `ui-workspace`／`ui-framework` 已删除，
  旧 GPUI 参考源码也已删除，历史边界见[账本](../../../.archive/nsh-client-ui-boundary/README.md)。

本地 B3 结论见[当前状态](../../plans/current-status.md#后端当前完成到哪里)。
远程能力仍在[计划目录](../../plans/README.md)。相应测试与命令见[验证入口](../../code-index/verification.md)。
