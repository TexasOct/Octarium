# 规范与契约

[文档入口](../README.md) · [代码与调用链](../code-index/README.md) · [任务状态](../plans/current-status.md)

这里回答「行为和边界应当怎样」；代码索引回答「修改哪个 owner、入口和测试」。
按任务选择一个主题，再读涉及的契约，不必顺序加载整个目录。规范正文保留英文，
导航使用中文；路径分组不新增 Cargo 依赖规则。

| 主题 | 关注范围 | 当前代码 owner 路线 |
| --- | --- | --- |
| [架构与进程边界](architecture/README.md) | Cargo 所有权、Pi RPC/JSONL、运行依赖组合 | [Core](../code-index/core/README.md) · [Desktop](../code-index/desktop/README.md) |
| [会话与子代理](sessions/README.md) | 历史打开、首次发送、队列、扩展回复、模型、消息与子会话 | [Conversation](../code-index/conversation/README.md) · [端到端调用链](../code-index/flows.md) |
| [工作区与持久化](workspace/README.md) | 普通切换与显式关闭、Dock 快照、偏好写入 | [Desktop](../code-index/desktop/README.md) · [Backend](../../crates/backend/README.md) |
| [UI 与内容呈现](ui/README.md) | UI 模块、共享组件、样式、窗口、Markdown、语法、i18n | [Surfaces](../code-index/surfaces/README.md) |
| [工程规范与方法](engineering/README.md) | 测试位置、质量证据、复用、跨层分析 | [验证入口](../code-index/verification.md) · [Test support](../../crates/test-support/README.md) |

## 如何读状态

- **当前契约 / 已采用约定**：用于相应行为的维护；不表示本轮重新运行测试或所有平台均已验收。
- **有限验证 / 历史凭据**：正文中的 PASS、用例数量、旧模块名及开放门限有各自的源码和任务范围。
  用当前 crate README 与源码定位 owner，用[任务状态](../plans/current-status.md)判断任务是否完成。
- **历史 / 已替代**：[旧 continuation 协议](sessions/legacy-session-continuation-contract.md)
  不再定义 typed Backend 的续接、草稿恢复、过期或关闭语义。
- **规划 / 未采用**：未完成需求进入[计划目录](../plans/README.md)；
  [未填模板](engineering/README.md#未填模板)不构成项目规则。

本地 Backend B1–B5 的当前任务验收见任务状态，不能用早期中间检查点重新判定未完成；
也不能将本地验收扩大到远程传输、provider 或原生 OS 验收。

## 历史资料与缺失证据

[原 backend 索引快照](history/backend-contract-index.md)保留原始状态表、reader/composition
凭据及研究文档引用，仅供追溯。部分 `.archive/.../research/`、旧 `docs/evidence/` 引用
在当前 checkout 不可用；保留引用不等于本次复核了日志，也不要求恢复这些档案。
当前入口不会把只存在于缺失档案中的说明提升为现行保证。

## 更新规范

新增契约放在相关主题，链接主题索引、实际 owner 和验证入口；只有跨主题问题才提升到本页。
移动文件时同步迁移仓库内引用和相对锚点。保留英文正文的契约、历史失败及限定条件，
避免复制模块清单、滚动维护测试数量或混入尚未实施的设计。
