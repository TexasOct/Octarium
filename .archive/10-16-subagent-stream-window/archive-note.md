# 10-16 归档说明

用户本轮要求归档 subagent-stream 相关任务，据此把 child Stream 计划从活动计划移入
本目录。这是行政归档，不等于补充了新的原生验收。

本轮没有新的复现、产品测试或原生／real-model 验收，也没有修改业务代码。归档仅移动
文档并调整指向任务目录外的相对链接（`docs/plans/10-16-…` → `.archive/10-16-…`），
原 [PRD](prd.md) 的 Goal、Requirements 与 Acceptance 文本、[设计](design.md)、
[实施记录](implement.md) 和 [研究记录](research/event-driven-monitoring.md)、
[事件驱动实现记录](research/event-driven-implementation.md)、
[验证记录](research/verification.md) 保持不变。

已交付能力（此前提交，不在本轮验证范围）：简化后的下方面板任务视图与
Open conversation、child Dock 身份复用、canonical 子会话回放、独立 steer 输入。
原始记录中的 runtime 采用要求（重建 Octarium 并从全新 Pi runtime 启动）与
real-model／native compositor 验收仍开放；虚拟窗口测试不能替代它们。

本轮之后单独提交的一项修复让已结束子代理在 `FINISHED_LINGER` 后释放其列表行和
保留面板（见
[finished presentation release](../../docs/spec/sessions/subagent-observation-contract.md#finished-presentation-release)）。
该修复不在本计划需求内，也不把本计划的验收项补勾或改判。

归档时 HEAD：`cc0944c15b2e49ae2b1b6e6dbc030a798bc5ce60`。本轮只做文档移动、
链接核查与 `git diff --check`，不执行 Cargo 或 GUI。
