# 任务归档

已完成并验收的任务，以及用户明确要求归档的任务，放在项目根目录的
`.archive/<task-id>/`。各任务的验收结果和未完成项以归档记录为准。
活动计划保留在 [docs/plans](../docs/plans/README.md)，索引链接指向归档后的实际位置。

| 任务 | 当前状态 | 文档 |
| --- | --- | --- |
| Session message stream | 按用户决定归档；已替代，未整体验收。B5 与 P2 未关闭 | [归档说明](11-17-session-message-window/README.md) · [原验收记录](11-17-session-message-window/records.md) · [后续计划](../docs/plans/11-19-session-history-stream/README.md) |
| 后端服务与 UI 能力拆分 | 用户验收通过，AC-B1–AC-B5 完成 | [PRD](10-04-extract-backend-capabilities/prd.md)、[实施记录](10-04-extract-backend-capabilities/implement.md) |
| 文件语言高亮、效果预览与 Git 追踪 | 2026-11-06 按用户要求归档；原 AC1–AC17、部分交付及缺失证据保留，不代表整组验收通过 | [归档说明](10-12-file-preview-git/archive-note.md)、[PRD](10-12-file-preview-git/prd.md)、[实施计划](10-12-file-preview-git/implement.md) |
| 共享草稿的 Markdown 与 Mermaid 文件预览 | 本轮 Mermaid 渲染与样式测试后按用户要求归档；P1–P5 未勾选，本地图片/相对链接/模式持久化/native 验收仍开放 | [PRD](10-12-file-preview-rendering/prd.md)、[交付与验证记录](10-12-file-preview-rendering/implementation.md) |
| Git 只读追踪与修改范围展示 | 2026-11-06 随父计划归档；控制器历史交付与 G1–G7 及原生验收分别保留，不影响独立 Git 文件 UI 计划 | [归档说明](10-12-git-readonly-tracking/archive-note.md)、[PRD](10-12-git-readonly-tracking/prd.md)、[实施计划](10-12-git-readonly-tracking/implement.md) |
| 主会话停滞、连续 aborted 与运行中消息可见性 | 用户本轮明确要求行政归档；无新复现、测试或修复验收，原 P1 / open 与五项未勾选保留 | [归档说明](10-17-session-abort-message-visibility/archive-note.md)、[PRD](10-17-session-abort-message-visibility/prd.md)、[诊断](10-17-session-abort-message-visibility/research/diagnosis.md) |
| 可扩展信息正文与 Pi 协议适配 | 按用户要求归档；阅读／coverage、entry adaptation、Thinking 与独立 compact 已交付，AC1–AC9 及其余适配、通用 command/skill 排队与原生验收保持开放 | [归档说明](10-15-extensible-information-bodies/archive-note.md)、[PRD](10-15-extensible-information-bodies/prd.md)、[compact / Thinking 记录](10-15-extensible-information-bodies/research/compaction-visual-design.md) |
| Session UI 拆分 | stream crate 提取完成，按用户要求归档；保留三个既有测试失败及原生交互验收限制 | [实施记录](session-ui-split/implementation.md) |
| 内存优化 | 按用户要求归档；局部热点、共享／图片及回收优化已有范围内证据，原生性能与整项验收仍开放 | [归档说明](memory-optimization/archive-note.md)、[原计划](memory-optimization/plan.md)、[共享与图片记录](memory-optimization/shared-snapshots-and-images.md) |
| 统一客户端日志 | 按用户要求归档；约定的日志相关测试范围已通过，整产品／发布／原生及原 index 门禁不在该验收内 | [归档说明](unified-client-logging/archive-note.md)、[日志专项验收](unified-client-logging/daily-output.md#logging-only-acceptance)、[历史交付](unified-client-logging/delivery.md) |
| 简化子代理详情并打开子 Stream | 按用户要求归档；Open conversation、child Dock 身份复用、canonical 回放与独立 steer 已交付，real-model／原生 compositor 验收与 runtime 采用仍开放 | [归档说明](10-16-subagent-stream-window/archive-note.md)、[PRD](10-16-subagent-stream-window/prd.md)、[验证记录](10-16-subagent-stream-window/research/verification.md) |
| Subagent attempt 历史隔离与 stream 诊断恢复 | 按用户要求归档；修复已随 `32903ba` 进入主工作区并适配中性 agent 接口，真实运行时采用与原生验收仍开放 | [归档说明](10-29-subagent-attempt-stream-fix/archive-note.md)、[修复与集成记录](10-29-subagent-attempt-stream-fix/fix.md) |
| 终端 Agent 适配与工作状态观察 | 2026-11-06 按用户要求归档；中立 API／PTY／四个 CLI adapter 与状态展示有交付记录，原生及完整权限／并行验收保持开放 | [归档说明](11-02-terminal-agent-adaptation/archive-note.md)、[原计划](11-02-terminal-agent-adaptation/README.md)、[时延调查](11-02-terminal-agent-adaptation/scroll-latency.md) |
| 测试简化 | 2026-11-06 按用户要求归档；机械整理、审计与 GPUI／fixture 试点记录保留，剩余阶段和历史验证限制不改写 | [归档说明](11-04-test-simplification/archive-note.md)、[原计划](11-04-test-simplification/README.md)、[Phase 3](11-04-test-simplification/phase3.md) |
| 已替代 NSH 界面 reference 清理 | 按文件退休旧状态点、Thinking、工具栏、Subagents 行/空态；其余迁移输入保留，不代表完整 UI 验收 | [清理范围与追溯](nsh-reference-cleanup/README.md) |
| Client／UI 边界收敛（第 1、3 步） | 删除 ui-app/shell/workspace/framework 与 ui-sessions legacy／host 泛型，`native_` 前缀合并为一个 `SessionHandle`；未挂载行为记入账本，不代表 native／会话验收 | [退休范围与行为账本](nsh-client-ui-boundary/README.md) |
| GPUI 控件包退役 | 2026-11-09 随 GPUI 渲染器移除删除 `octarium-component`；控件使用点清单仅作追溯 | [归档说明](gpui-widget-kit/archive-note.md) |

本次 Backend 计划的研究过程资料按用户要求排除，不纳入归档或提交。
计划原文的研究引用和旧 `archive-note.md` 保留历史含义，不代表附件仍随归档提供。
