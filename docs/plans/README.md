# 规划任务索引

这里保留清理时尚未完成的 17 项任务：14 项处于规划中，3 项处于进行中。
状态来自迁移前的任务记录，不代表重新检查后的完成情况。

当前源码核对、后端完成情况和建议执行顺序见
[当前任务拆分与后端进度](current-status.md)。**「后端服务与 UI 能力拆分」现已验收完成，
AC-B1–AC-B5 均通过**，见 [已归档 PRD](../../.archive/10-04-extract-backend-capabilities/prd.md#acceptance-criteria)。
远程阶段仍在规划中；下表继续保留迁移时状态，后端行的「进行中」属于历史记录。

已完成并验收的任务统一放入项目根目录的 [`.archive/`](../../.archive/README.md)，
活动计划仍保留在本目录。研究资料按用户指定的排除范围处理，不自动恢复。

新增发行规划：[桌面三平台打包与发行方案](desktop-distribution/design.md)（提案，尚未实施）。

Session UI 拆分的当前源码进度与后续边界见
[Session UI 拆分实施记录](session-ui-split/implementation.md)。状态归属已整理，
借用输入与事件边界已建立，stream 展示依赖及测试归属已收口，宿主适配独立；
完整回归仍有三项失败，crate 提取按当前要求放到最后。

各目录保留原始需求（`prd.md`）、已有设计（`design.md`）、实施计划
（`implement.md`）以及直接的研究文档。验收清单和未完成项保留在原文中。
旧文档里的工作流命令、历史路径和执行记录仅作历史背景；继续任务时按当前
源码核实适用性，直接维护这些普通文档即可。

| 任务 | 迁移时状态 | 所属规划 | 需求 |
| --- | --- | --- | --- |
| Cargo workspace 与远程 Pi host 重构 | 规划中 | — | [需求](10-04-workspace-remote-refactor/prd.md) |
| 后端服务与 UI 能力拆分 | 进行中 | Workspace 与远程 host | [需求](../../.archive/10-04-extract-backend-capabilities/prd.md) |
| 远程应用协议 | 规划中 | Workspace 与远程 host | [需求](10-04-define-remote-protocol/prd.md) |
| TCP TLS 远程 Pi host | 规划中 | Workspace 与远程 host | [需求](10-04-implement-remote-tcp-host/prd.md) |
| SSH 远程 host 启动 | 规划中 | Workspace 与远程 host | [需求](10-04-ssh-host-bootstrap/prd.md) |
| QUIC 与远程恢复 | 规划中 | Workspace 与远程 host | [需求](10-04-add-quic-recovery/prd.md) |
| 文件语言高亮、效果预览与 Git 追踪 | 规划中 | — | [需求](10-12-file-preview-git/prd.md) |
| 共享草稿的 Markdown 与 Mermaid 文件预览 | 规划中 | 文件预览与 Git | [需求](10-12-file-preview-rendering/prd.md) |
| Git 只读追踪与修改范围展示 | 规划中 | 文件预览与 Git | [需求](10-12-git-readonly-tracking/prd.md) |
| 可扩展信息正文与 Pi 协议适配 | 规划中 | — | [需求](10-15-extensible-information-bodies/prd.md) |
| 简化子代理详情并打开子 Stream | 进行中 | — | [需求](10-16-subagent-stream-window/prd.md) |
| 主会话停滞、连续 aborted 与运行中消息可见性 | 规划中 | — | [需求](10-17-session-abort-message-visibility/prd.md) |

主会话 aborted 问题在迁移时只有需求文档，其余任务的文档完整度以各目录为准。
