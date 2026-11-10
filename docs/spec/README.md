# 规范与契约

[文档入口](../README.md) · [代码与调用链](../code-index/README.md) · [任务状态](../plans/current-status.md)

这里回答「行为和边界应当怎样」；代码索引回答「改哪个 owner、入口和测试」。
按任务选一个主题，再读涉及的契约，不必顺序加载整个目录。
每份契约的状态用[状态标记](../README.md#阅读与维护约定)（当前 / 历史 / 提案）标注，
各自保留原有的验收范围；路径分组不新增 Cargo 依赖规则。

| 主题 | 关注范围 | 当前代码 owner 路线 |
| --- | --- | --- |
| [架构与进程边界](architecture/README.md) | Cargo 所有权、Pi RPC/JSONL、运行依赖组合 | [Core](../code-index/core/README.md) · [Desktop](../code-index/desktop/README.md) |
| [会话与子代理](sessions/README.md) | 历史打开、首次发送、队列、扩展回复、模型、消息与子会话 | [Conversation](../code-index/conversation/README.md) · [端到端调用链](../code-index/flows.md) |
| [工作区与持久化](workspace/README.md) | 普通切换与显式关闭、Dock 快照、偏好写入 | [Desktop](../code-index/desktop/README.md) |
| [UI 与内容呈现](ui/README.md) | Modern 取值／布局／控件、UI 模块、Markdown、语法、i18n | [Surfaces](../code-index/surfaces/README.md) |
| [工程规范与方法](engineering/README.md) | 测试位置、质量证据、复用、跨层分析 | [验证入口](../code-index/verification.md) · [Test support](../../crates/test-support/README.md) |

## 更新规范

新增契约放在相关主题，链接主题索引、实际 owner 和验证入口；只有跨主题问题才提升到本页。
移动文件时同步迁移仓库内引用和相对锚点。
契约写当前 owner 的行为与边界，不复制模块清单，不滚动维护测试数量，
也不把未实施的提案写进现行保证；未完成的计划进[计划目录](../plans/README.md)。
