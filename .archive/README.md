# 任务归档

已完成并验收的任务，以及用户明确要求归档的任务，放在项目根目录的
`.archive/<task-id>/`。各任务的验收结果和未完成项以归档记录为准。
活动计划保留在 [docs/plans](../docs/plans/README.md)，索引链接指向归档后的实际位置。

| 任务 | 当前状态 | 文档 |
| --- | --- | --- |
| 后端服务与 UI 能力拆分 | 用户验收通过，AC-B1–AC-B5 完成 | [PRD](10-04-extract-backend-capabilities/prd.md)、[实施记录](10-04-extract-backend-capabilities/implement.md) |
| 共享草稿的 Markdown 与 Mermaid 文件预览 | 本轮 Mermaid 渲染与样式测试后按用户要求归档；P1–P5 未勾选，本地图片/相对链接/模式持久化/native 验收仍开放 | [PRD](10-12-file-preview-rendering/prd.md)、[交付与验证记录](10-12-file-preview-rendering/implementation.md) |
| 主会话停滞、连续 aborted 与运行中消息可见性 | 用户本轮明确要求行政归档；无新复现、测试或修复验收，原 P1 / open 与五项未勾选保留 | [归档说明](10-17-session-abort-message-visibility/archive-note.md)、[PRD](10-17-session-abort-message-visibility/prd.md)、[诊断](10-17-session-abort-message-visibility/research/diagnosis.md) |
| Session UI 拆分 | stream crate 提取完成，按用户要求归档；保留三个既有测试失败及原生交互验收限制 | [实施记录](session-ui-split/implementation.md) |

本次 Backend 计划的研究过程资料按用户要求排除，不纳入归档或提交。
计划原文的研究引用和旧 `archive-note.md` 保留历史含义，不代表附件仍随归档提供。
