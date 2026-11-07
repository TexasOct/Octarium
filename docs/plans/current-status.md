# 当前任务拆分与后端进度

## 2026-11-06 指定任务归档

用户要求归档 10-12、终端 Agent 适配与 11-04 测试简化任务。本轮移出活动实施队列的目录：

- [10-12 文件高亮、预览与 Git 父计划](../../.archive/10-12-file-preview-git/archive-note.md)。
- [10-12 Git 只读追踪子任务](../../.archive/10-12-git-readonly-tracking/archive-note.md)。
- [11-02 终端 Agent 适配](../../.archive/11-02-terminal-agent-adaptation/archive-note.md)。
- [11-04 测试简化](../../.archive/11-04-test-simplification/archive-note.md)。

此前已归档的文件预览子任务保持原位。原始需求、研究、交付与未勾选验收保留；
本轮仅迁移文档、修正状态与链接，不修改源码、不重跑产品测试，也不将归档等同于验收通过。
NSH 响应式界面、ACP、Agent 通用适配、Git 文件 UI 与远程计划不在此次归档范围。

## 2026-11-06 界面计划合并（未实施）

[NSH 界面迁移与 Rex 响应式设计](11-06-nsh-ui-migration/README.md) 已合并旧样式迁移与 NSH 分析，
覆盖组件／交互逻辑复用、统一样式、手机／平板／桌面布局与分端发布门禁；旧样式计划已删除。
本轮只更新文档，不切换生产 UI、不认证新平台或重跑产品测试。

静态核对发现当前工作树已存在 `apps/octarium-client/src/backend.rs` 的 `RemoteBackend` 与操作适配；
下方历史检查点中“仅 backend.info、RemoteBackend 未实现”不代表此次工作树状态。
仍未据此确认 TCP TLS／QUIC／浏览器传输及手机安全联网已交付；以远程计划和实际回执为准。
本地 B1–B5 的既有用户验收不变，不把界面迁移变成重开后端验收的重复任务。

## 当前结论：本地后端任务已验收通过

用户在主工作区集成、业务契约对齐和最后两项 Backend 测试修复后确认 B5 通过，
要求将其父任务「后端服务与 UI 能力拆分」标记通过。该任务现为 **已验收／已完成**，
[PRD AC-B1–AC-B5](../../.archive/10-04-extract-backend-capabilities/prd.md) 均已勾选。
主工作区 Backend 完整库测试 **747 通过、0 失败、0 忽略**，严格 Clippy 和只读复核通过。
当前验收结论见 [已归档 PRD](../../.archive/10-04-extract-backend-capabilities/prd.md#acceptance-criteria)。
研究过程资料按用户要求排除，不恢复到归档或提交中；下方引用仅保留历史上下文。
远程总规划和四个远程子任务仍处于规划阶段；本次不启动后续实现。

`crates/backend` 已删除：后端能力按状态机、组合、持久化、保留会话、代理目录和
事件规格分属 [service](../../crates/service/README.md)、[host](../../crates/host/README.md)、
[store](../../crates/store/README.md)、[sessions](../../crates/sessions/README.md)、
[agents](../../crates/agents/README.md)、[telemetry](../../crates/telemetry/README.md)，
守护进程以 host + service 组合本地后端。

10-17 主会话停滞与消息可见性任务已按用户本轮明确决定行政归档，见
[归档说明](../../.archive/10-17-session-abort-message-visibility/archive-note.md)。
本轮没有新复现、测试或修复验收；原始 P1 / open、PRD 勾选和历史限制保留，
归档不代表问题已修复或验收通过。

subagent-stream 相关两项随后也按用户要求归档：简化子代理详情并打开子 Stream 见
[child Stream 归档说明](../../.archive/10-16-subagent-stream-window/archive-note.md)，
subagent attempt 历史隔离与 stream 诊断恢复见
[attempt stream 归档说明](../../.archive/10-29-subagent-attempt-stream-fix/archive-note.md)。
已交付能力以两份说明为准；real-model／原生 compositor 验收和全新 runtime 采用要求
仍开放，归档不补勾验收项。

## 10-15 信息正文与 Pi 适配：按用户要求归档

在 Thinking 去重复及独立 compact Stream item 交付后，用户要求归档相关任务。
10-15 整目录已移入 [归档](../../.archive/10-15-extensible-information-bodies/archive-note.md)，
不再列为活动实施任务。原 PRD AC1–AC9 保持未勾选；其余 source-owned 语义迁移、
结构化适配、通用 command/skill 排队和原生／selected-producer 验收仍开放，不因归档关闭。

[compact / Thinking 交付记录](../../.archive/10-15-extensible-information-bodies/research/compaction-visual-design.md)
保留前一实施轮的 Backend 862、Sessions 551（28 ignored）、子会话 90＋1＋4 及
workspace check／Clippy／fmt 通过回执。归档轮只核对文档、文件保留和链接，
未重跑产品测试；这些计数不认证之后并行变化的工作树。
本轮不变更其他活动计划，也不新建已归档任务的重复实施队列。

## 内存优化与统一日志：按用户要求归档

两项任务已整目录移入 `.archive/`，移出活动实施队列，不新建重复计划。

- [内存优化归档说明](../../.archive/memory-optimization/archive-note.md)：保留 W1 基线、局部 UI 热点、
  快照／载荷共享、图片约束及后续回收优化的实施和范围内验证记录；原生内存／CPU／时延、
  完整 P0–P3 与 W0／W2–W4 验收仍开放，原待办不补勾。
- [统一日志归档说明](../../.archive/unified-client-logging/archive-note.md)：按最新约定的
  [日志相关测试全部通过](../../.archive/unified-client-logging/daily-output.md#logging-only-acceptance)
  范围验收并归档。历史整产品失败、安装后原生／跨平台验收和原 index 门禁保留，
  不阻塞已约定的日志专项验收，也不据专项通过宣称整产品可合并或发布。

本次只做归档、状态与链接核查，不重跑产品测试，不把历史回执作为当前工作树的新验证。

## 历史验证检查点

以下「未通过」「开放」为各轮当时结论，已由上方当前任务状态取代；原始失败和凭据不改写。

此前 [B5 ignored 等价覆盖续修](../../.archive/10-04-extract-backend-capabilities/research/b5-ignored-equivalence-2026-10-20.md)：
入口 43 项已逐项审计；恢复 6 个执行项（3 项等价性质、3 项现契约），另加一个草稿保留控制。
Sessions 完整 all-target/all-feature 为 **422/0/34**，Pi 为 **150/0/3**；
工作区 check、两包严格 Clippy、fmt 通过。当前仍有 **37 项 ignored**。
UI 待发替换三项强制执行均以 Busy 失败，其他时钟/生命周期/真实不确定态及原生凭据缺口见逐项表。
未重跑完整工作区 libtest，**B5 仍未通过**。

此前 [B5 locale 边界与回执修复](../../.archive/10-04-extract-backend-capabilities/research/b5-locale-boundary-2026-10-20.md)：
App 正常依赖闭包已排除具体 Backend；原有格式差异已整理，工作区 check、严格 Clippy、
doctest、应用 build、fmt 均通过。两项关闭 fixture 和 Desktop 后台 Busy 等待已修复。
两次全量 all-target/all-feature 执行各为 1790/2/43；第二次仅 Desktop 两项失败，
随后 Desktop 完整复跑 38/0/0，其他输入保持相同。这是分包组合验证，不是一次全量命令通过。
43 项 ignored 等价覆盖和原生验收仍开放，**B5 仍未通过**。

此前 [B5 具体失败修复](../../.archive/10-04-extract-backend-capabilities/research/b5-concrete-fixes-2026-10-20.md)：
saved history/catalog 诊断自失效和首次 Starting 身份发布已修复，相关测试驱动已按现有契约迁移。
最终 Backend 完整库 **703/0/0**，Sessions 完整库 **412/0/40**；工作区严格 Clippy 通过。
格式检查仍有 14 个文件差异，App 具体 Backend 依赖、ignored 等价覆盖和原生验收仍开放。
未重新执行修改后的完整工作区 libtest，**B5 仍未通过**；原始失败与源码范围见报告。

此前 [B5 修复后复验](../../.archive/10-04-extract-backend-capabilities/research/b5-revalidation-2026-10-20.md)：
完整 all-features libtest 为 **1781 通过、5 失败、43 忽略**；Backend 为 701/1/0，
Sessions 为 408/4/40。构建 check 在记录的输入上通过，严格 Clippy 因两个未使用测试辅助函数失败，
格式检查仍失败。生产图无环、headless 闭包无 GPUI、support 仅 dev 消费已重新核对；
App 具体 Backend 依赖、ignored 等价覆盖、原生验收仍开放，**B5 未通过**。
执行中保留了外部源码与 Cargo 活动，不能将本轮表述为全工作区冻结验收。
这 5 项实际失败已在上述具体修复中处理；下文 69 项失败及执行顺序保留为前轮梳理背景。

## 前轮任务梳理

本次核对基于 `fb87c83` 工作区源码和现存计划记录。核对开始时 Git 工作区干净。
本文汇总当前任务，不替代各任务 PRD，也不关闭历史失败或验收项。

前一轮 [B5 实际验证](../../.archive/10-04-extract-backend-capabilities/research/b5-validation-2026-10-20.md)
已完成完整自动化检查：构建/严格 Clippy 通过，但全量 libtest 为 1706 通过、69 失败、
43 忽略；全部失败位于 Sessions。App 具体 Backend 依赖和格式差异也仍待处理，B5 未通过。
运行中出现的三处外部源码变更已保留并做了有限范围补验，详情和原始凭据见报告。
下文的“三个失败”属于先前局部抽取记录，不能代表当前完整失败范围。

## 后端当前完成到哪里

**本地后端 B1–B5 已由用户验收，「后端服务与 UI 能力拆分」已完成。
远程后端仍处于规划阶段。** 本地任务完成不等于远程总规划或原生 OS 整体验收完成。

| 范围 | 当前状态 | 依据和限制 |
| --- | --- | --- |
| B1 无界面服务能力 | 用户已验收，保留回归 | [PRD AC-B1](../../.archive/10-04-extract-backend-capabilities/prd.md) 已勾选；当前存在独立 API 和 LocalBackend 实现 |
| B2 后端生命周期独立于面板 | 用户已验收，保留回归 | [PRD AC-B2](../../.archive/10-04-extract-backend-capabilities/prd.md) 已勾选；切换工作区、后台任务和显式关闭行为须在后续改动中保持 |
| B3 工作区保留、切换与关闭 | 用户已验收，保留回归 | [PRD AC-B3](../../.archive/10-04-extract-backend-capabilities/prd.md) 已勾选；新宿主接入仍需验证这些行为未回退 |
| B4 存储迁移与持久化 | 用户已验收，保留回归 | [PRD AC-B4](../../.archive/10-04-extract-backend-capabilities/prd.md) 已勾选；继续保留原始数据、失败写入和重复启动约束 |
| B5 UI 能力包与后端解耦 | 用户已验收，任务完成 | AC-B5 已勾选；主工作区集成、现行业务契约和最终 Backend 回归见验收记录 |
| 共享测试支撑库 | 已纳入 B5 用户验收 | [抽取报告](../../.archive/10-04-extract-backend-capabilities/research/test-support-extraction-report.md) 的原始 3 个失败保留为历史，不改写执行结果；当前关闭依据见 B5 验收记录 |
| 远程协议、TCP TLS、QUIC、SSH | 远程协议 v1 envelope 已实现（[protocol](../../crates/protocol/README.md)、[transport](../../crates/transport/README.md)）；单连接客户端握手与受限收发已实现（[client](../../apps/octarium-client/README.md)）；本机 daemon 已是 backend 的持有进程：打开 store、组合内置 agent、持有 `LocalBackendOwner`、以 `backend.info` 公布身份与上限、SIGTERM 时先 drain 再退出（[daemon](../../apps/octarium-daemon/README.md)）；除 `backend.info` 外的操作按名拒绝；操作 DTO、mapping、RemoteBackend、完整服务端分发与全部网络传输仍未实现 | [决策](10-04-define-remote-protocol/decisions.md) 冻结了编码、边界、cursor/replay、文件与认证规则；[父计划](10-04-workspace-remote-refactor/implement.md) 保留各子任务依赖；本机 Pi JSONL 子进程 RPC 不构成远程后端 |

当前源码入口：

- [Desktop 原生组合](../../apps/octarium-desktop/src/windows/native.rs) 使用 `SessionsHandle::from_backend`，并构造 Files、Navigator、SelectedFeatures。
- [Application 宿主](../../crates/ui-app/src/hosting.rs) 组合功能页面和框架 DockHost。
- [后端 API](../../crates/api/src/backend.rs) 定义 Backend 服务接口；[LocalBackend](../../crates/service/src/lib.rs) 提供本地实现。
- [Desktop 文件适配器](../../apps/octarium-desktop/src/files.rs) 和 [终端适配器](../../apps/octarium-desktop/src/workspaces/terminal/) 注入本地实现；PTY 与终端代理生命周期随终端视图留在该目录。设计允许 Desktop 组合具体适配器；不能仅凭它们没有统一经过 BackendHandle 判定 B5 失败。
- 后端 host rebind 与修复后 recovery 有实现，但本次未找到窗口侧调用链；应先对照当前验收范围确认归属，不能直接追加成 B5 必做功能。

## 早期建议执行顺序与可验收任务（历史）

下表保留验收前的工作安排。P0/P1 不再表示已完成 B5 仍需重新开启；后续改动保留回归，
远程协议可在其自身计划获批后推进，本次不额外授权远程实现。

| 优先级 / 工作包 | 具体任务 | 完成条件 | 依赖 |
| --- | --- | --- | --- |
| P0-1 验证基线 | 保存当前源码版本、测试清单、原有失败和 ignored 用例；核查报告引用的原始凭据是否可取回 | 形成能区分旧记录与当前执行的基线；缺失凭据明确标注 | 当前源码 |
| P0-2 完整失败清单的归因与修复 | 按最新验证的 69 个 Sessions 失败分组处理共享 setup/pump 和具体行为；包含此前两项 projection 和一项 performance 失败 | 用原始断言验证修复；记录原因和对应回归，不弱化断言 | P0-1 |
| P0-3 B5 接口与职责核对 | 核对各 UI 包使用服务/运行时接口，Desktop 只做组合；检查正常依赖无环、后端不引入 GPUI、test-support 仅供测试 | 对 AC-B5 每条约束给出当前源码证据；实际缺口才进入改动清单 | P0-1；可与 P0-2 独立调查 |
| P1-1 UI 宿主框架收尾 | 对照现有框架任务核查 Window、Dock、Session、Terminal、Files、Subagents/子 Stream 的实际接入 | 保存实际关闭、恢复、焦点、分屏激活、重复打开和工作区切换的验证；按源码更新旧计划 | 当前框架实现及 P0-3 |
| P1-2 整体回归与后端任务验收 | 串行执行 README 检查；核查 Sessions 全部用例和 ignored 迁移项；补原生 GUI 与物理关闭验收 | 全部必需检查有当前源码对应结果；失败/未执行项关闭后再标记 B5 完成 | P0-2、P0-3、P1-1 |
| P2 远程协议定稿 | 定义认证、请求身份、订阅/快照、重连、取消、未知执行结果和文件冲突语义 | 协议及恢复契约、编码与兼容性用例获验收 | 本地后端边界稳定、后端任务验收 |
| P3 TCP TLS 远程 host | 实现服务端、RemoteBackend、TLS/认证、分发与 readiness；连接 Desktop | 实际端到端连接、拒绝路径、断连恢复和本地行为一致性通过 | P2 |
| P4 QUIC 与 SSH | 在稳定身份/readiness 契约后分别实现 QUIC 恢复和 SSH 启动/安装 | 两分支各自验收后，完成跨传输和安装后直连验收 | P3；两分支可按父计划并行 |

这些是现有任务内的工作包，不新建重复后端任务。修复时沿用各 owner 的原始生命周期、
请求身份、数据格式和断言；所有 Cargo 检查串行执行。

## 其他任务如何安排

现有 [17 项规划索引](README.md) 是迁移时状态，不是 17 项均未开始。
建议按交付目标组织，避免同时把多个结构改造当成独立主线：

| 交付组 | 包含现有任务 | 建议安排 |
| --- | --- | --- |
| 本地架构与回归 | 后端 B5、UI 宿主框架及其 Window / Panel / 页面接入 / 验收子任务 | B5 已验收完成；框架任务保留独立状态与检查结果，后续改动保持本地行为回归 |
| 会话与子代理体验 | 简化子代理详情并打开子 Stream 与主会话 aborted/消息可见性均已按用户要求归档 | 两项移出活动实施队列；child Stream 保留 real-model／原生验收与 runtime 采用要求，aborted 问题保留原始缺陷与验收限制 |
| 文件能力扩展 | 10-12 文件高亮／预览／Git 父计划及两个子任务均已按用户要求归档 | 移出活动实施队列；共享草稿、编辑器所有权与开放验收随档保留，重新启动前需另行明确范围 |
| 内容模型扩展 | 可扩展信息正文与 Pi 协议适配已按用户要求归档 | 移出活动实施队列；已交付切片、AC1–AC9 与其余开放范围见 [归档说明](../../.archive/10-15-extensible-information-bodies/archive-note.md)，重新启动前需另行明确范围 |
| 远程能力 | 远程协议、TCP TLS、QUIC、SSH；父级 roadmap | 按 P2 → P3 → P4 的依赖推进 |

## 早期梳理的验证范围与证据缺口（历史）

- 已执行 `cargo metadata --no-deps --format-version 1 --locked --offline`，成功识别 19 个成员。该命令不编译，也不执行测试。
- 已静态核对 API / Domain / Pi / Backend 的 manifest：其本地正常依赖闭包不包含 UI/GPUI；尚未把此核对扩大表述为当前编译通过。
- 本次没有执行 Cargo check、Clippy、测试、原生 GUI 或关闭验收。
- 历史抽取报告记录 89 个唯一用例执行结果为 86 通过、3 失败；后续 36 个通过用例与之重叠，不能相加，也没有消除这 3 个失败。450 个 Sessions 名称是当时的发现结果，不是完整执行通过数。
- 抽取报告引用的 `test-support-extraction-receipts/` 当前不可用。历史通过记录只能按报告转述，不能声称本次已复核原始日志或源码哈希。
- 旧执行计划中“Desktop 接线尚未交付”等描述属于原先检查点；当前源码已有实际接线。实现存在、编译通过、交互通过、整项验收须分别记录。
