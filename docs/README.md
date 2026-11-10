# Octarium 文档导航

从任务出发：先读相关契约，再定位 crate owner，最后选择对应验证。
只改一个 crate 时，直接从其 `Cargo.toml` 旁的 README 开始；跨 crate 改动再读调用链。

| 我现在要做什么 | 先读规范 / 指南 | 再找代码 owner | 验证入口 |
| --- | --- | --- | --- |
| 理解架构、调整依赖或公共 API | [架构契约](spec/architecture/README.md) | [Core](code-index/core/README.md)、[完整 crate 地图](code-index/README.md) | [依赖与架构](code-index/verification.md#依赖与架构) |
| 修改 prompt、队列、扩展回复、模型或 session close | [会话契约](spec/sessions/README.md) | [会话调用链](code-index/flows.md#会话发送与观察)、[Conversation](code-index/conversation/README.md) | [会话与子代理](code-index/verification.md#会话与子代理) |
| 修改子代理观察、浏览器或子会话 | [Subagent observation](spec/sessions/subagent-observation-contract.md) | [子代理调用链](code-index/flows.md#子代理观察与子会话)、[Subagents](../crates/ui-subagents/README.md) | [会话与子代理](code-index/verification.md#会话与子代理) |
| 修改启动、工作区切换、Dock 恢复或持久化关闭 | [工作区契约](spec/workspace/README.md)、[依赖组合](spec/architecture/runtime-dependency-composition-contract.md) | [Client / daemon](code-index/desktop/README.md)、[选择/关闭调用链](code-index/flows.md#工作区选择与显式关闭) | [启动与工作区](code-index/verification.md#启动与工作区) |
| 修改文件、编辑器、预览、语法资源或终端 | [UI/内容契约](spec/ui/README.md)、[Dock/PTY](spec/workspace/workspace-dock-snapshot-contract.md) | [Surfaces](code-index/surfaces/README.md)、[文件调用链](code-index/flows.md#文件编辑与预览) | [文件与内容](code-index/verification.md#文件与内容) |
| 修改共享外观、组件、窗口或本地化 | [项目设计](../DESIGN.md)、[UI 契约](spec/ui/README.md) | [Surfaces](code-index/surfaces/README.md) | [共享 UI 与本地化](code-index/verification.md#共享-ui-与本地化) |
| 新增测试、迁移模块或跨层复用 | [工程规范与方法](spec/engineering/README.md) | [Test support](../crates/test-support/README.md)、对应 owner 的 README | [验证选择](code-index/verification.md) |
| 新增界面页面 | [Page development](../crates/ui-framework/docs/adding-a-page.md) | [Framework](../crates/ui-framework/README.md)、[Dock 调用链](code-index/flows.md#dock-页面接入与恢复) | [启动与工作区](code-index/verification.md#启动与工作区) |
| 打包或发布应用 | [macOS release](../packaging/macos-release.md) | [Client](../apps/octarium-client/README.md)、[Daemon](../apps/octarium-daemon/README.md) | 该 runbook 的平台验收 |

## 各目录负责什么

| 入口 | 回答的问题 |
| --- | --- |
| [spec](spec/README.md) | 行为、身份、资源和错误边界应当怎样 |
| [code-index](code-index/README.md) | 哪个 crate 负责、跨层从哪里追踪、到哪里验证 |
| crate README | 该 owner 的 facade、模块路线、适用契约和测试目标 |
| [plans](plans/README.md) | 哪些计划还在活动，各自的门禁是什么 |
| [.archive](../.archive/README.md) | 已验收或已归档任务的记录与开放项 |
| [previews](previews/README.md) | 原生 UI 的浏览参考；不替代行为契约 |

## 阅读与维护约定

人和 AI 都按「任务 → 契约 → owner → 测试」按需展开，不要一次加载所有规范。
规范正文保留英文，导航可以使用中文。代码索引不复制 crate 符号列表；
移动模块、改变依赖或入口时，同步更新 owner README 和必要的跨层路线。

**状态标记**（全库唯一出处，其他页面只用这三个词）：

- **当前**：与现有源码一致的约定，可用于维护；不表示本轮重跑过测试或全平台已验收。
- **历史**：当时的记录，含旧路径、旧模块名、PASS 和用例数量；只按当时范围成立。
- **提案**：尚未实施的设计，不构成规则。

导航检查、文档编辑和源码存在都不等于 Cargo、Node、provider 或原生交互验收通过；
验证以[根 README](../README.md)的命令和实际执行为准。
