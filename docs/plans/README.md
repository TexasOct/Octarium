# 未完成的规划任务

这里保留清理时尚未完成的 17 项任务：14 项处于规划中，3 项处于进行中。
状态来自迁移前的任务记录，不代表重新检查后的完成情况。

各目录保留原始需求（`prd.md`）、已有设计（`design.md`）、实施计划
（`implement.md`）以及直接的研究文档。验收清单和未完成项保留在原文中。
旧文档里的工作流命令、历史路径和执行记录仅作历史背景；继续任务时按当前
源码核实适用性，直接维护这些普通文档即可。

| 任务 | 迁移时状态 | 所属规划 | 需求 |
| --- | --- | --- | --- |
| Cargo workspace 与远程 Pi host 重构 | 规划中 | — | [需求](10-04-workspace-remote-refactor/prd.md) |
| 后端服务与 UI 能力拆分 | 进行中 | Workspace 与远程 host | [需求](10-04-extract-backend-capabilities/prd.md) |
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
| Panel 与 Window 统一接入框架 | 规划中 | — | [需求](10-18-ui-host-framework/prd.md) |
| 原生 Window 与 Root 宿主 | 规划中 | UI 宿主框架 | [需求](10-18-ui-host-window/prd.md) |
| Panel 与 Dock 宿主核心 | 进行中 | UI 宿主框架 | [需求](10-18-ui-host-panel-core/prd.md) |
| 现有 Dock 页面统一接入 | 规划中 | UI 宿主框架 | [需求](10-18-ui-host-feature-adoption/prd.md) |
| UI 宿主框架整体验收与接入文档 | 规划中 | UI 宿主框架 | [需求](10-18-ui-host-acceptance/prd.md) |

主会话 aborted 问题在迁移时只有需求文档，其余任务的文档完整度以各目录为准。
