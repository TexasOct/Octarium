# Octarium 文档导航

从任务出发：先读相关契约，再定位 crate owner，最后选择对应验证。
只修改一个 crate 时，直接从其 `Cargo.toml` 旁的 README 开始；跨 crate 改动再读调用链。

| 我现在要做什么 | 先读规范 / 指南 | 再找代码 owner | 验证入口 |
| --- | --- | --- | --- |
| 理解架构、调整依赖或公共 API | [架构契约](spec/architecture/README.md) | [Core](code-index/core/README.md)、[完整 crate 地图](code-index/README.md) | [依赖与架构](code-index/verification.md#依赖与架构) |
| 修改 prompt、队列、扩展回复、模型或 session close | [会话契约](spec/sessions/README.md) | [会话调用链](code-index/flows.md#会话发送与观察)、[Conversation](code-index/conversation/README.md) | [会话与子代理](code-index/verification.md#会话与子代理) |
| 修改子代理观察、浏览器或子会话 | [Subagent observation](spec/sessions/subagent-observation-contract.md) | [子代理调用链](code-index/flows.md#子代理观察与子会话)、[Subagents](../crates/ui-subagents/README.md) | [会话与子代理](code-index/verification.md#会话与子代理) |
| 修改启动、工作区切换、Dock 恢复或持久化关闭 | [工作区契约](spec/workspace/README.md)、[依赖组合](spec/architecture/runtime-dependency-composition-contract.md) | [Client / daemon](code-index/desktop/README.md)、[选择/关闭调用链](code-index/flows.md#工作区选择与显式关闭) | [启动与工作区](code-index/verification.md#启动与工作区) |
| 修改文件、编辑器、预览、语法资源或终端 | [UI/内容契约](spec/ui/README.md)、[Dock/PTY](spec/workspace/workspace-dock-snapshot-contract.md) | [Surfaces](code-index/surfaces/README.md)、[文件调用链](code-index/flows.md#文件编辑与预览) | [文件与内容](code-index/verification.md#文件与内容) |
| 修改共享外观、组件、窗口或本地化 | [项目设计](../DESIGN.md)、[UI 契约](spec/ui/README.md) | [Surfaces](code-index/surfaces/README.md) | [共享 UI 与本地化](code-index/verification.md#共享-ui-与本地化) |
| 新增测试、迁移模块或跨层复用 | [工程规范与方法](spec/engineering/README.md) | [Test support](../crates/test-support/README.md)、对应 owner 的 README | [验证选择](code-index/verification.md) |
| 新增 framework 页面 | [Page development](../crates/ui-framework/docs/adding-a-page.md) | [Framework](../crates/ui-framework/README.md)、[Dock 调用链](code-index/flows.md#dock-页面接入与恢复) | [启动与工作区](code-index/verification.md#启动与工作区) |
| 打包或发布应用 | [Packaging runbook](plans/desktop-distribution/packaging.md)、[macOS release](plans/desktop-distribution/macos-release.md) | [Client](../apps/octarium-client/README.md)、[Daemon](../apps/octarium-daemon/README.md) | 对应 runbook 的平台验收 |

## 文档各自负责什么

| 入口 | 回答的问题 |
| --- | --- |
| [spec](spec/README.md) | 行为、身份、资源和错误边界应当怎样；区分当前、历史和未采用内容 |
| [code-index](code-index/README.md) | 哪个 crate 负责、跨层从哪里追踪、到哪里验证 |
| crate README | 该 owner 的 facade、详细模块路线、适用契约和测试目标 |
| [plans](plans/README.md) / [current status](plans/current-status.md) | 哪些需求尚未完成、哪些验收已关闭、哪些只是历史检查点 |
| [previews](previews/README.md) / [workspace preview](previews/index.html) | 原生 UI 的浏览参考；不替代行为契约或实际验收 |

## 阅读与维护约定

人和 AI 都按「任务 → 契约 → owner → 测试」按需展开；不要一次加载所有规范。
规范正文保留英文，导航可以使用中文。代码索引不复制每个 crate 的符号列表；
发生移动、依赖或入口变化时，同步更新 owner README 和必要的跨层路线。

历史测试数量、PASS、失败和开放项只适用于当时的源码与范围；当前本地 Backend
任务结论见 current status。远程规划和原生 OS 验收有各自范围。
部分历史研究归档不可用，引用只表示来源，不代表本轮复核日志或需要恢复档案。
文档导航检查不等于 Cargo、Node、provider 或桌面交互测试通过。
