# 规划任务索引

清理时曾记录 17 项未完成任务（14 项规划中、3 项进行中）；该数字是历史统计，
不是当前活动任务数，其中子 Stream 与 attempt stream 两项已随后归档。下表保留迁移时状态，已归档任务以当前归档说明为准。

按目录日期整理的 [10-12 起需求总览](requirements-since-10-12.md) 汇总四项活动需求与两项按用户要求归档的需求的关系、
文档进度、待验收项与建议顺序，并单列缺失证据；不代表源码完成度审计。

当前源码核对、后端完成情况和建议执行顺序见
[当前任务拆分与后端进度](current-status.md)。**「后端服务与 UI 能力拆分」现已验收完成，
AC-B1–AC-B5 均通过**，见 [已归档 PRD](../../.archive/10-04-extract-backend-capabilities/prd.md#acceptance-criteria)。
远程阶段仍在规划中；下表继续保留迁移时状态，后端行的「进行中」属于历史记录。

已完成并验收或用户明确要求归档的任务统一放入项目根目录的
[`.archive/`](../../.archive/README.md)，具体验收状态以归档记录为准。
活动计划仍保留在本目录。研究资料按用户指定的排除范围处理，不自动恢复。

内存优化已按用户要求归档，见 [归档说明](../../.archive/memory-optimization/archive-note.md)及
[原计划](../../.archive/memory-optimization/plan.md)。局部 UI 热点、快照／载荷共享、图片约束及后续回收优化已有实施记录；
原生内存／CPU／时延与完整性能验收仍开放，不因归档补勾原待办。

新增发行规划：[桌面三平台打包与发行方案](desktop-distribution/design.md)（提案，尚未实施）。

新增管理提案：[统一本机／远程 daemon 管理](11-07-unified-daemon-management/design.md)
（设计待评审，未实施）。统一受控启动、外部接入／授权托管、持久化归属、崩溃恢复与安全更新；
独立 host supervisor、平台服务和远程权限／更新策略仍需确认，不表示现有连接失败已修复。

界面合并提案：[NSH 界面迁移与 Rex 响应式设计](11-06-nsh-ui-migration/README.md)（提案，尚未实施）。
合并旧样式迁移与 NSH 分析，包含 C01–C70 复用矩阵、交互所有权、统一样式、
桌面／平板／手机响应式和分端发布门禁。功能跟随现行契约，Git 保留注册门禁；旧计划已删除。

终端 Agent 适配已按用户要求归档，见
[归档说明](../../.archive/11-02-terminal-agent-adaptation/archive-note.md)及
[原计划](../../.archive/11-02-terminal-agent-adaptation/README.md)。中立状态模型、受管理 PTY、
四个 CLI adapter 与终端状态展示的交付记录保留；原生交互与完整权限／并行验收仍开放。

测试简化已按用户要求归档，见
[归档说明](../../.archive/11-04-test-simplification/archive-note.md)及
[原计划](../../.archive/11-04-test-simplification/README.md)。基线、拆分、重复性审计与 helper／fixture
试点的历史记录保留，包括 26 个 wrapper 合并为 11 个 case loop、3,224 个可列出测试
加 4 个自定义 harness 的检查点；未完成阶段不补勾，本轮不重跑或认证测试基线。

统一日志已按用户要求归档，见 [归档说明](../../.archive/unified-client-logging/archive-note.md)。
独立 [octarium-logging 库](../../crates/logging/README.md)与客户端／业务埋点已接入；最新
[日志专项验收](../../.archive/unified-client-logging/daily-output.md#logging-only-acceptance)
记录约定范围内的测试全部通过。历史 [交付与开放门禁](../../.archive/unified-client-logging/delivery.md)
保留整产品测试、安装后原生验收与原 index 门禁限制，不据此宣称可以合并或发布。
旧 `octarium.runtime` 无分级输出保持移除，文本与 JSONL 同时保存；不引入自动上传或远端链路。

Session UI 拆分已按用户要求归档，见
[Session UI 拆分实施记录](../../.archive/session-ui-split/implementation.md)。
消息展示实现已迁入 `octarium-ui-message`，宿主通过单向依赖保留资源和
命令权限；完整回归的三个既有失败及原生交互验收限制随记录保留。
client/composer 独立 crate 仍等真实复用需求。

文件预览已在本轮 Mermaid 渲染与样式测试后按用户要求归档，见
[预览交付与验证记录](../../.archive/10-12-file-preview-rendering/implementation.md)。
P1–P5 仍未勾选；本地图片、相对链接、模式持久化及 native 验收继续开放。
10-12 父计划与 Git 子任务现也按用户要求归档，分别见
[父计划归档说明](../../.archive/10-12-file-preview-git/archive-note.md)和
[Git 归档说明](../../.archive/10-12-git-readonly-tracking/archive-note.md)。
整组移出活动实施队列；原验收清单、研究与交付记录保留，归档不表示整项验收通过。

10-17 主会话停滞与消息可见性任务已按用户本轮明确决定行政归档，见
[归档说明](../../.archive/10-17-session-abort-message-visibility/archive-note.md)。
本轮无新复现、测试或修复验收，原始 PRD 勾选、诊断及未完成项保留。

简化子代理详情并打开子 Stream 与 Subagent attempt 历史隔离修复均已按用户要求归档，
见 [child Stream 归档说明](../../.archive/10-16-subagent-stream-window/archive-note.md)
和 [attempt stream 归档说明](../../.archive/10-29-subagent-attempt-stream-fix/archive-note.md)。
两项任务移出活动实施队列；Open conversation、canonical 回放、独立 steer 和 final-leaf
历史隔离的交付记录随档保留，real-model／原生 compositor 验收与全新 runtime 采用仍开放。
父计划 [Agent 通用流程与适配器抽象](10-29-agent-adapter/prd.md) 保持活动。

10-15 可扩展信息正文与 Pi 协议适配已在 Thinking 去重复和独立 compact Stream item
交付后，按用户要求整组归档，见
[归档说明](../../.archive/10-15-extensible-information-bodies/archive-note.md)。
阅读／coverage、entry adaptation 与 compact 各切片的验证记录随档保留；
AC1–AC9、其余语义适配、通用 command/skill 排队及 OS／selected-producer 验收仍开放。
该任务移出活动实施队列，归档不等于整项验收通过。

各目录保留原始需求（`prd.md`）、已有设计（`design.md`）、实施计划
（`implement.md`）以及直接的研究文档。验收清单和未完成项保留在原文中。
旧文档里的工作流命令、历史路径和执行记录仅作历史背景；继续任务时按当前
源码核实适用性，直接维护这些普通文档即可。

| 任务 | 迁移时状态 | 所属规划 | 需求 |
| --- | --- | --- | --- |
| Cargo workspace 与远程 Pi host 重构 | 进行中；本机 daemon 已持有 backend，服务拆分顺序已定 | — | [需求](10-04-workspace-remote-refactor/prd.md) · [服务拆分](10-04-workspace-remote-refactor/backend-services.md) |
| 后端服务与 UI 能力拆分 | 进行中 | Workspace 与远程 host | [需求](../../.archive/10-04-extract-backend-capabilities/prd.md) |
| 远程应用协议 | 进行中；v1 envelope、codec、握手、单连接客户端与本机 daemon 握手已实现，操作 DTO 与 mapping 待做 | Workspace 与远程 host | [需求](10-04-define-remote-protocol/prd.md) · [决策](10-04-define-remote-protocol/decisions.md) |
| TCP TLS 远程 Pi host | 规划中 | Workspace 与远程 host | [需求](10-04-implement-remote-tcp-host/prd.md) |
| SSH 远程 host 启动 | 规划中 | Workspace 与远程 host | [需求](10-04-ssh-host-bootstrap/prd.md) |
| QUIC 与远程恢复 | 规划中 | Workspace 与远程 host | [需求](10-04-add-quic-recovery/prd.md) |
| 文件语言高亮、效果预览与 Git 追踪 | 规划中；现按用户要求归档，原验收清单保留 | — | [归档说明](../../.archive/10-12-file-preview-git/archive-note.md) · [需求](../../.archive/10-12-file-preview-git/prd.md) |
| 共享草稿的 Markdown 与 Mermaid 文件预览 | 规划中；现按用户要求归档，剩余验收开放 | 文件预览与 Git | [归档需求](../../.archive/10-12-file-preview-rendering/prd.md) |
| Git 只读追踪与修改范围展示 | 规划中；现按用户要求归档，历史交付与剩余验收保留 | 文件预览与 Git | [归档说明](../../.archive/10-12-git-readonly-tracking/archive-note.md) · [需求](../../.archive/10-12-git-readonly-tracking/prd.md) |
| 可扩展信息正文与 Pi 协议适配 | 进行中；现按用户要求归档，已交付切片与未完成验收分别保留 | — | [归档说明](../../.archive/10-15-extensible-information-bodies/archive-note.md) · [需求](../../.archive/10-15-extensible-information-bodies/prd.md) · [实施记录](../../.archive/10-15-extensible-information-bodies/native-implementation.md) |
| 主会话停滞、连续 aborted 与运行中消息可见性 | 规划中；现按用户要求行政归档，未判定修复或验收通过 | — | [归档需求](../../.archive/10-17-session-abort-message-visibility/prd.md) |
| Agent 通用流程与适配器抽象 | 已实现并通过完整工作区验证；真实 provider/native 验收独立保留 | — | [需求](10-29-agent-adapter/prd.md) · [设计](10-29-agent-adapter/design.md) · [实施](10-29-agent-adapter/implement.md) · [验证](10-29-agent-adapter/verification.md) |
| NSH 界面迁移与 Rex 响应式设计 | 合并提案；未实施、未验收 | — | [计划](11-06-nsh-ui-migration/README.md) · [组件复用](11-06-nsh-ui-migration/component-reuse.md) · [实施门禁](11-06-nsh-ui-migration/implement.md) |
| 终端 Agent 适配与工作状态观察 | 实施中；现按用户要求归档，原生及完整权限／并行验收仍开放 | Agent 适配 | [归档说明](../../.archive/11-02-terminal-agent-adaptation/archive-note.md) · [计划](../../.archive/11-02-terminal-agent-adaptation/README.md) |
| 测试简化 | 部分阶段与试点有交付；现按用户要求归档，剩余阶段保留 | — | [归档说明](../../.archive/11-04-test-simplification/archive-note.md) · [计划](../../.archive/11-04-test-simplification/README.md) |
| ACP 输入区功能就绪 | 设计提案；未实施、未验收 | ACP 会话配置、输入与权限闭环 | [计划](11-02-acp-composer-readiness/README.md) · [设计](11-02-acp-composer-readiness/design.md) · [实施与验收](11-02-acp-composer-readiness/implement.md) |

主会话 aborted 问题在迁移时只有需求文档，其余任务的文档完整度以各目录为准。
