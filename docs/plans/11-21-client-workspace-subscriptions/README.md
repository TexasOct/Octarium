# Client Store、Workspace 控制与按需订阅

**状态：提案，待评审；不是已实现的架构。** 本轮只交付设计。client/daemon 成对切换到同一协议；不交付运行时兼容、双写、降级或旧展示数据自动导入。核心验收场景：在 A 会话的一条命令迟迟不返回时，A 的输出仍可见，B 仍可收发；切到别的 workspace 后，侧栏仍能反映 A 的活动，而不必订阅 A 的完整正文或文件树。

- [设计：权威、数据流、失败语义和取舍](design.md)
- [对象行为归属与当前接入状态](operations.md)
- [分期落地与验收门禁](implement.md)
- [计划总览](../README.md)

设计结合会话 `01a1f87b-90d7-7376-bf10-9de8e84db0c9` 的每 session 异步收发讨论，以及 `01a1faa5-1bb6-7063-baaa-dbb4939acc44` 的协议审视。新协议从源头区分成员摘要与单 session 详情：每个详情订阅独立提交基线及补丁，无 workspace 正文中转。共用订阅接口，不强行共用物理承载或命令回执语义。

与既有计划的分工：[通信抽象](../11-17-single-daemon-connection/README.md)管承载；[会话历史与增量](../11-19-session-history-stream/README.md)管历史窗口及正文补丁；[Workspace / Session / Files](../11-15-workspace-session-files/design.md)管成员、命名、首次发送和任务结果语义。本案提议调整后者 §6 的**聚合位置**和 **By project 的显示排序**，不改变任务结果的证据要求，也不以修改旧计划的方式宣告其已获批。
