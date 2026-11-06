# 10-29 Subagent attempt stream 归档说明

用户本轮要求归档 subagent-stream 相关任务，据此把这份 attempt-stream 修复与集成
记录从活动计划移入本目录，文件名改为 `fix.md`。这是行政归档，不补充新的验证。

本轮没有新的复现、产品测试或原生／real-model 验收，也没有修改业务代码。归档仅移动
文档、重命名文件并调整指向目录外的相对链接；正文记录的复现证据、变更清单、聚焦验证
回执、full-workspace 限制、采用要求和与中性 agent 接口的集成结论均保持原文。

交付状态：修复已随
`32903ba1adc8c73e5a0b2643a2bb1ef528868cfe`（`fix(subagents): isolate attempt history
and recover stream diagnostics`）进入主工作区，并适配了 `b160edd1` 的中性 agent
接口。原文记录的 Node 39、Backend 43、UI Subagents 98、`subagent_stream` 5、
Domain/Pi/i18n 229/3 ignored 等回执属于当时分支；本轮没有重跑。

仍开放：真实运行时采用（重建 Octarium 并从全新 Pi runtime 启动，旧 capture 无法追溯
获得 final-leaf／loss 身份证据）、real-model 与原生 compositor 验收，以及原文保留的
full-workspace 失败与 harness 超时限制。归档不改变这些状态，也不补勾父计划
[Agent 通用流程与适配器抽象](../10-29-agent-adapter/prd.md) 的验收项。

归档时 HEAD：`cc0944c15b2e49ae2b1b6e6dbc030a798bc5ce60`。本轮只做文档移动、链接
核查与 `git diff --check`，不执行 Cargo 或 GUI。
