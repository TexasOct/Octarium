# 终端 Agent 适配与工作状态观察

> 2026-11-06 按用户要求归档，移出活动实施队列。下文交付记录、版本和开放验收
> 保留当时范围；“实施中”是归档前状态，不代表本轮继续执行。见[归档说明](archive-note.md)。

状态：实施中。中立 API、Backend reducer、四个 CLI adapter（Claude Code、OpenCode、Codex、Pi）、终端面板状态与 Dock 入口已落地；原生 TUI、完整权限/并行与桌面注入验收尚未完成。下文保留原提案，实际类型与模块以当前源码为准。

## 目标与首期范围

在 Octarium 中启动和操作 agent 的原生终端界面，同时在终端之外准确知道：
它是否正在工作、是否需要用户输入或授权、本轮是否结束、进程是否退出，
以及这些判断是否仍有可靠的观察来源。

首期按「Octarium 显式启动的本地终端 agent」设计：Octarium 捕获启动配置、
拥有 PTY 和进程生命周期，并为这次运行安装只观察状态的集成。
用户通过原生 TUI 输入、授权、中断及操作命令。建议先验证 Claude Code，
因为其公开 hooks 可以提供工作开始、工具调用、权限请求及响应结束的候选信号；
是否足以完整捕捉工作循环，必须经过 P0 的版本实测。

用户在普通 shell 中任意启动的 agent、附着应用外已有进程、远程主机、
恢复旧进程、自动重跑上次任务，仍不在范围内。受管理终端现可随保存的 Dock 恢复精确原生会话历史：只使用 adapter 发布的 opaque locator，不使用 `Last`、标题或重放提示词。普通终端继续是普通终端，
不因检测到可执行文件名或某段输出就自动获得 agent 身份。

现有 Pi RPC、Codex App Server 会话是另一种交互模式。终端模式复用其
中立身份、观察和能力设计经验，不要求把 TUI 操作伪装成结构化命令回执。
首期也不承诺聊天消息重建、模型切换、队列控制或子代理精确控制。

## 当前基础与缺口

| 现有能力 | 当前入口 | 对本次工作的含义 |
| --- | --- | --- |
| 原生 agent 注册与调度 | [agent-protocol](../../crates/agent-protocol/README.md)、[Desktop 注册](../../apps/octarium-desktop/src/agents/registration.rs) | Pi、Codex 已有结构化接入；终端接入应显式区分交互模式与能力 |
| 终端绘制、输入、工作区保留 | [ui-terminal](../../crates/ui-terminal/README.md) | 可复用终端体验及迟到启动、关闭 settlement |
| PTY、登录环境、进程组清理 | [Backend terminal](../../crates/backend/src/terminal.rs) | 当前启动 login shell；需要增加明确的受管理命令启动路径 |
| agent 产品状态 | [RuntimeState](../../crates/domain/src/session/catalog.rs)、[状态投影](../../crates/backend/src/sessions/resource/routing.rs) | 现有会话能表达 Running、WaitingForInput 等；没有终端运行的语义观察模型 |
| typed snapshot 与订阅 | [Backend](../../crates/backend/README.md)、[API snapshot](../../crates/api/src/snapshots.rs) | 复用快照、事件、代次隔离的模式；终端运行需要自己的 typed 入口 |

支持矩阵（本次盘点，不把模型/供应商当成 agent）：

| 产品 / 入口 | 原生结构化观察 | 终端观察 | 当前结论 |
| --- | --- | --- | --- |
| Pi / 原生 RPC | 已有 `RuntimeState`（含 settled） | — | 已具备 |
| Pi / TUI | — | ≥ 0.84.4 extension：`ctx.isIdle()`、`agent_settled`、`ui_prompt_*` | 已接入，权限无专用事件，Partial |
| Codex / App Server | turn、approval、settled 事件 | — | 已具备 |
| Codex / ACP | ACP 流事件 | — | 已具备（实验） |
| Codex / TUI | — | ≥ 0.150.0 hooks | 已接入，启动可确认空闲；Stop 不证明最终空闲 |
| Claude Code / TUI | — | ≥ 2.1.89 hooks | 已接入，启动与原生 idle 通知可确认空闲；Stop 不证明 ready |
| OpenCode / TUI | — | ≥ 2.0.0 TUI plugin / Data API | 已接入，读取当前根会话、权限/表单与执行结果 |
| 其他 CLI | — | 无已验证来源 | 普通终端，明确 Unsupported |

当前 `TerminalRuntime` 提供输出变化、标题、错误、退出和清理事实，
没有工作状态来源。`AgentRuntimeHost` 则要求原生身份确认和结构化
`SessionIntent`/receipt，不能直接当作只有 PTY 输入的通用包装。
`WorkspaceTerminalId` 与 `SessionId` 已有明确区别，不能互换。

适用合同：

- [Agent-neutral flow](../../docs/plans/10-29-agent-adapter/design.md)：具体协议归 adapter，Backend/UI 不解码原生字段。
- [Terminal tabs and retained PTYs](../../docs/spec/workspace/workspace-dock-snapshot-contract.md#terminal-tabs-and-retained-ptys)：工作区切换、身份、关闭、reap 与恢复。
- [Runtime composition](../../docs/spec/architecture/runtime-dependency-composition-contract.md)：Desktop 组合和注入。
- [Hook observations](../../docs/plans/10-29-agent-adapter/hook-observations.md)：已有 hook 执行记录不等于 agent 工作状态或审批权限。

## 状态设计

分别保存进程生命周期、工作状态、观察有效性和本轮结果，避免用一个枚举承担所有含义。

| 维度 | 拟议值 | 含义 |
| --- | --- | --- |
| 生命周期 | Starting / Alive / Stopping / Exited / StartFailed | 来自物理启动、退出及清理事实；Alive 不说明正在工作 |
| 工作状态 | Unknown / Ready / Working / WaitingForInput / WaitingForPermission | 来自已验证的 agent 语义事件；Ready 表示已确认可以接收下一轮输入 |
| 观察有效性 | Healthy / Partial / Disconnected / Unsupported | 表示当前证据覆盖范围及通道情况，与 agent 本身失败分开 |
| 最近一轮结果 | Unknown / InProgress / Ended / Failed / Interrupted | Ended 只表示本轮响应结束，不声称用户的任务已成功完成 |

可选细节包括当前工具、重试、压缩及后台活动；只有对应来源明确提供时才显示。
不强求所有 agent 区分 Thinking 与 Generating，也不从文字输出猜出细分阶段。

状态规则：

1. 进程启动成功后工作状态仍为 Unknown；收到已验证的 ready/工作事件后再更新。
2. prompt 被 agent 接受、或原生工作开始事实使其进入 Working。
   PTY 中出现回车、用户正在打字、ANSI 重绘都不是工作开始证据。
3. 明确的权限请求进入 WaitingForPermission；明确的提问请求进入 WaitingForInput。
   工具执行、消息流、通知不能替代请求的解决事实。
4. 并行工具或多个等待请求按来源身份分别记录。某一个结束不能清空其他等待；
   子代理结束不能结算父 agent，父轮结束也不能虚构后台工作已经结束。
5. 已验证的本轮最终结束事实更新最近一轮结果，并投影 Ready。
   一个工具结束、某条消息结束、一个可阻止的 Stop hook 都不能无条件充当最终结束。
6. 发送 Ctrl+C 只记录中断请求；收到原生中断事实或物理退出后才确认 Interrupted。
   工具失败、单轮 API 失败与整个进程崩溃分别处理。
7. 缺失必需信号、队列溢出或无法确认事件顺序时，标记 Partial，
   当前状态必要时退回 Unknown；保留带时间的最后观察事实供诊断。
   没有新事件并不证明通道断开：按需运行的 hook 连接短暂关闭也不是 Disconnected。
8. 物理退出优先于旧工作事件。进程退出、PTY EOF、清理完成分别记录；
   超时、安静或停止请求均不能替代实际 reap。

工作时长按已确认的 Working 区间累计，等待输入、等待授权与 Unknown 区间单列。
状态变化采用 Backend 的单调时钟；来源时间戳只作附加证据，不跨进程比较墙钟排序。

## 状态来源与首个适配对象

优先采用 agent 公开的结构化事件、扩展或 hook；本地 side channel 独立于
PTY 字节流。终端标题、spinner、输出关键字、CPU 使用率、PID 存活及无输出
时长只适合作诊断，不能成为首期已确认状态的依据。

| 对象 / 模式 | 首期处理 | 证据限制 |
| --- | --- | --- |
| Claude Code TUI | 建议首个真实验证对象；会话级注入只读 hooks | 当前公开文档可支持事件候选；具体版本、顺序、缺失事件及 hook 共存需要实测 |
| Pi TUI | 已接入；使用公开 extension 事件与 `ctx.isIdle()` | 原生状态初始化空闲，`agent_settled` 确认本轮结束；无权限专用事件，coverage 保持 Partial |
| Codex TUI | 独立盘点其公开观察入口 | 现有 App Server 的事件不能直接视为 TUI 可用；原生接入继续独立演进 |
| 其他 CLI | 可先作为普通终端运行 | 未验证观察集成时明确 Unsupported，不给出虚假的工作状态 |

Claude Code 的候选映射及必须解决的问题：

| 候选信号 | 可证明什么 | 不能直接推导什么 |
| --- | --- | --- |
| SessionStart / SessionEnd | agent 会话开始或结束 | 进程已 ready、实际物理退出及清理完成 |
| UserPromptSubmit | prompt 提交、即将处理 | 后续其他 hook 没有阻止提交；因此需要验证阻止后的结算路径 |
| PreToolUse / PostToolUse / PostToolUseFailure | 工具调用阶段及结果观察 | PreToolUse 之后必定执行、本轮已结束 |
| PermissionRequest | 需要权限决策 | 请求已经展示、用户已批准、工具已执行 |
| Notification.permission_prompt | 权限等待通知 | 即时权限请求；文档描述终端通知约延迟 6 秒 |
| Notification.idle_prompt | 延迟的闲置通知 | 即时轮次结束；文档描述约 60 秒后触发 |
| Stop / StopFailure | 响应结束候选 / API 错误导致轮次结束 | 用户任务成功；Stop 仍可被其他 hook 阻止并要求继续 |

因此，P0 必须测出「允许/拒绝权限、取消提问、阻止提交、Stop hook 继续工作、
Ctrl+C」各自的后继信号。若公开接口不能覆盖某项，就把该项列为 Partial，
不能用一个延时计时器补出确定结果。核心状态覆盖不足时，首个适配对象不能
通过首期验收；应评估额外公开来源或调整首个目标。

hooks 只提交观察事件，不返回 allow/deny、追加 prompt、阻止 Stop 或修改工具参数。
使用会话级配置，保留用户已有 hooks 与权限策略；合并、禁用 hooks 和受管配置的
行为必须在固定版本验证。集成不可用时保持 TUI 可操作，并显式报告观察能力不足。

## 模块与数据流

```mermaid
flowchart LR
    User[用户键盘输入] --> View[终端视图]
    View --> PTY[Backend PTY owner]
    PTY <--> CLI[原生 Agent TUI]
    CLI --> Hook[公开 hook 或 extension]
    Hook --> IPC[本地观察接收端]
    IPC --> Adapter[具体 agent 解码与语义归一化]
    Adapter --> Owner[Backend retained run 与状态 reducer]
    PTY -->|物理生命周期| Owner
    Owner --> API[Typed snapshot 与订阅]
    API --> Status[宿主状态展示]
```

| Owner | 拟议职责 |
| --- | --- |
| Domain | 观察状态、覆盖范围、结果及纯 reducer 的中立值；不解析 CLI schema |
| 具体 adapter | 可执行文件与版本策略、会话配置、原生事件解码、会话/轮次关联与归一化 |
| Backend terminal | PTY、命令启动、I/O、进程组、真实退出、reap；唯一物理进程 owner |
| Backend run owner | 绑定身份、启动 settlement、观察通道、事件接纳、状态和关闭协调 |
| API | 终端运行的 typed 查询、快照与订阅；带游标的重同步 |
| Desktop | 选择和注入具体 adapter 与启动配置 |
| ui-terminal / 宿主 | 原生终端交互与状态快照呈现；不解码 CLI，也不推断工作状态 |

首个实现先在现有 owner 内建立私有模块，候选为 Backend 的
`terminal/agent.rs`、`terminal/observation.rs` 及具体 adapter 中的 TUI 支持。
最终命名随 P0 的真实调用关系确定。第二个 adapter 验证后，再提取确实变化的
观察 Interface；不预先新建通用协议框架或强行扩展 `AgentRuntimeHost`。
公开类型由 Domain/API 或经验证的 agent-neutral port 持有，Backend/UI 的
production dependencies 继续排除具体 agent crate。

新增 `TerminalAgentRunId`，与 workspace、`WorkspaceTerminalId`、启动 generation
绑定；native session ID 在握手后绑定。一次进程中出现新原生会话或新轮次时，
使用 adapter 提供的明确身份或本地受控 epoch，不假定「一个进程永远只有一轮」。
不能为了复用 SessionChanged 而伪造 SessionId 或聊天消息。

同一个 PTY 仅保留一个物理 owner。UI registry 持有展示和关闭所需的句柄，
Backend run owner 协调其生命周期；具体 adapter 不额外启动第二份 CLI。
普通终端当前的 login-shell 行为保持独立，受管理 agent 通过明确的 executable、
argv、cwd、captured environment 启动，不向 shell 拼接用户命令字符串。
可执行文件只从显式 `OCTARIUM_*_BIN` 或启动环境的绝对 PATH 项定位，并检查可执行权限；不追加 home-relative、Homebrew 或系统目录兜底。图形应用的 PATH 与交互 shell 不同，应通过启动环境或显式配置解决，不能用本机安装布局冒充通用规则。安装位置与原生存储 authority 分离。

## 观察通道和一致性

- 首期本地通道优先验证 Unix domain socket + 短生命周期 helper。
  hook 通过 helper 发送有界帧，helper 用绝对路径启动，避免依赖 shell 或 Node。
  Windows named pipe 为后续平台适配项，不能用 macOS 测试替代其验收。
- 先建立接收端和本次运行凭据，再启动 CLI；全部启动步骤由 retained settlement
  持有。视图消失或工作区切换时，迟到的启动结果仍有 owner 接管并清理。
- 最小事件包含 schema version、run/generation、source、native session、
  event identity、事件种类及可用的轮次/工具/请求身份。缺失原生身份时不能凭
  到达顺序编造因果关系；只有来源保证顺序时才使用来源 sequence。
- Backend 单写者分配接纳序号。重复、错 workspace、旧 generation、已退休 run
  的事件不能推进当前状态。多个 hook 进程并发抵达的顺序不自动等于 agent 顺序。
- 采用有界队列、先入队后唤醒、一次非阻塞 drain。溢出显式标记观察缺口，
  不静默丢弃关键结束/等待事件。支持原生快照时请求重同步；否则只能保留 Partial。
- 订阅与初始 snapshot 原子建立；断订阅后按游标重同步，切换工作区不会停收事件。
  不用定时扫描终端屏幕或日志恢复语义状态。
- helper 有短连接/写入期限，观察失败不长期阻塞 agent，不产生终端输出。
  应能暴露 helper 失败或接收端故障；未发送成功且无法报告的 hook 属于必须验证的
  覆盖限制，不能声称具有可靠的丢事件检测。
- 本地通道按当前用户限制访问，并使用每次运行的关联凭据避免会话串扰；
  凭据不写日志。这不构成针对同一用户下恶意 agent 的安全隔离。
- 常规状态日志只含身份、事件种类、结果、时序和有限错误分类；prompt、工具参数、
  工具输出及凭据不进入常规日志。hook payload 只保留归一化所需字段。

观察与权限决策分离：即使捕捉到 WaitingForPermission，也只提示用户回原生 TUI
处理，不隐式批准。后续如增加原生授权控件，应另行实现请求身份、答复和过期合同。

## 实施顺序与交付条件

| 阶段 | 工作 | 交付及进入下一阶段的条件 |
| --- | --- | --- |
| P0：状态来源验证 | 盘点目标 CLI/安装版本；真实 TUI 验证核心工作循环、hooks 共存与事件因果关系 | 固定版本的事件样本、能力矩阵、完整/缺失路径、实际启动方式；确认首个目标有足够信号 |
| P1：受管理启动与归属 | 明确命令启动、run/generation、握手、单一 PTY owner、关闭与迟到启动处理 | 可交互 TUI；正确区分 agent 会话结束、进程退出、PTY EOF 和 cleanup；没有重复进程或泄漏 |
| P2：首个 agent 状态闭环 | hook/helper、本地通道、中立事件、reducer、Backend snapshot/subscription | Working、等待输入、等待授权、本轮结束/失败/中断可验证；不完整来源显式降级 |
| P3：宿主接入 | 接入既有终端与宿主状态展示，捕捉需关注事件并去重 | 隐藏工作区持续更新；回到终端状态一致；用户可定位需输入/授权的原终端 |
| P4：第二个 agent 与加固 | 选择 P0 验证通过的第二个 TUI adapter，提取真正共用 Interface | 两个具体实现复用同一状态合同；加入升级兼容性与故障注入验收 |

P3 的具体布局和交互遵守 [GPUI Kit](../../.agents/skills/gpui-kit/SKILL.md)
及 [Design Guides](../../.agents/skills/gpui-kit-design-guides/SKILL.md)，实施时读取；
本提案不规定新的页面结构、颜色或交互控件。

建议先交付 P0–P2 的纵向闭环，再做 P3；P0 未验证前不承诺全部 CLI 或交付日期。
首期平台以本机 macOS 为验证起点，Linux、Windows 各自保留真实 PTY 与原生验收。

## 实施进度（更新至 2026-11-05）

已落地：
- `octarium-api` 的中立运行身份、生命周期/工作/覆盖/轮次模型，以及 `Query::TerminalAgents`、`BackendEvent::TerminalAgentsChanged`、`BackendSnapshot.terminal_agents`。
- `octarium-terminal-agents` 的统一 adapter 接口（`adapter.rs` 共享 trait/context，`adapter/{claude_code,codex,opencode,pi}.rs` 每个产品一个模块；程序解析、版本门禁、观察注入、事件归一化、resume 参数）已实现；`PreparedAgent::prepare_in` / `restore` 已接入受管理 Dock leaf 的精确恢复与 metadata 保存，旧 `prepare_resume` 仅保留为显式低层入口。
- `octarium-backend` 的有界 ingress、单写者 reducer、按工作区查询、128 条已结算尾部保留；PTY 仍是唯一物理 owner。
- 新 crate `octarium-terminal-agents`：四个产品的直启、私有 Unix socket、helper、TUI/extension 与中立 codec。只保留实际所用公开 API 的版本下限，不设上限或 minor 相等门禁；下限与来源见 [crate README](../../crates/terminal-agents/README.md#required-public-apis)。JS 按产品归类为 `assets/opencode/{plugin,tui}.mjs`、`assets/pi/extension.mjs`；Claude Code 与 Codex 没有 JS。增量帧序号缺口标记 Lost，原生完整快照可重新同步；hook 没有统一 request id 时以 `turn_id + tool_name`（或 `tool_name`）作为等待身份。
- `ui-terminal` 的 Dock 图标右下角中立状态角标、官方产品标记（Claude/OpenAI/OpenCode/Pi，来源见 `crates/ui-terminal/resources/brand/README.md`）、受管理 agent 退出后保留标签；Dock 创建菜单和标签页都使用对应标记。已删除原状态 footer，完整状态移入悬停提示与可访问名称。桌面工厂注入由其他并行工作承担，本计划不把该部分计为已验证。

真实 CLI 证据（未截取提示词、工具内容或凭据）：
- Claude Code 2.1.312 以临时 `--settings` 运行 `-p`，实际收到 `SessionStart`、`UserPromptSubmit`、`SessionEnd`；该次 API 认证失败时没有 `Stop`，因此 `SessionEnd` 单独降级为「轮次不再进行中」而不是 Ready。2.1.316 只验证了版本门禁接受同一 minor 线，未重跑 hooks。
- OpenCode 2.2.0：旧服务端插件在交互 TUI 启动时只产生 connected，不能确认空闲。现改为 TUI 插件读取当前所选根会话与原生 Data API；隔离真实 PTY 启动 12 秒收到 5 个 `observer.state`，确认初始空闲与周期原生快照。旧 `run` 服务端事件控制不再替代 TUI 验收。
- Codex 0.166.0 仅完成源码与配置形状核对；未绕过 `/hooks` trust，也未运行原生 TUI。公开事件中没有 `PermissionDenied`，拒绝后的等待只能由后续 Working/Stop/SessionEnd 清除，因此 Codex 的权限拒绝状态尚未达到完整验收。
- Pi 1.4.0 的历史 print 控制已收到启动/工作/settled/结束事件。此次 Pi 1.5.0 以实际 extension 在隔离 offline PTY 启动 8 秒，收到 4 个原生 state 快照并确认初始空闲；新版本不再被 1.4.x 相等门禁阻止。不把 `agent_end` 当作最终结束。

此次回归包含：启动空闲不虚构已完成轮次、compact/Stop 不误报 Ready、全量状态在 Lost 后恢复、工作/空闲切换、并行权限与表单、拒绝/允许/取消、根会话切换、cache hydration、传输重试、周期 checkpoint 与 API 下限/无上限。Node 控制执行实际资产和 Unix socket，原生 API 以 double 注入；真实 PTY 目前只复测了 OpenCode/Pi 启动空闲。真实 provider 的权限/并行/中断、隐藏工作区、桌面交互与 p95 延迟仍未验收，不能以 fixture 通过替代。

本轮验证：adapter/API/ui-terminal 共 67 个 nextest 测试通过（adapter 内包含 7 个 Node 场景），Backend 终端状态 7 个测试通过；工作区全目标 `check` 与全 feature `clippy -D warnings` 通过。工作区串行测试中 Backend 971 个通过，随后停在 Desktop 的 `navigator_native_rename_preserves_new_session_tabs_before_and_after_snapshot_flush`（`apps/octarium-desktop/src/app/startup/navigation/tests.rs:114`）；工作区格式检查报告 ACP 文件差异。本轮未修改这两处并行工作，未宣称工作区全绿。

### 会话名称同步（2026-11-04）

四个 terminal adapter 现在通过统一的 `TerminalAgentSnapshot.session_name` 发布当前原生会话名称；标签保留产品图标，优先显示会话名称，未命名时回退产品名。名称只作展示，不改变工作状态、覆盖度或轮次，也不是 resume 身份。上游无需识别任何产品私有字段，Desktop 本轮未改动。

- OpenCode 读取当前所选根会话的 `title`，跟随空闲重命名与会话路由；子会话标题不覆盖根会话。
- Pi 在原生 checkpoint 读取 `sessionManager.getSessionName()`；读取不可用与明确清空分开处理。
- Claude Code 使用原生 hook 标题、hook 指定 transcript 中匹配 session 的 `custom-title`/`ai-title` 及其 title-only sidecar；显式重命名优先。Codex 私有名称源只读取显式指定的 `OCTARIUM_CODEX_SESSION_INDEX` / `OCTARIUM_CODEX_STATE_DB` 文件，不从 HOME、CODEX_HOME 或数据库版本号猜路径。两种文件源均为可选，observer 创建时捕获；未知位置保持不可用，不影响原生工作状态捕捉。私有存储格式不冒充公开标题 API。
- 私有元数据读者采用非阻塞打开、descriptor regular-file 校验、有界增量读取、完整 JSONL 记录与替换/截断防护；不写原生文件，不转发 transcript 路径、提示词或原始记录。名称去除控制字符并限制为 256 字符。切换会话会清除旧标题，迟到帧和已退役的 observer producer 不能覆盖新标题。

验证：adapter/API/ui-terminal 的 87 个 nextest 测试通过（42/13/32；adapter 内含 9 个实际资产 Node 场景），Backend 终端状态 8 个测试通过。覆盖空闲重命名、显式清空、不可用保持、根/子会话隔离、producer reload、延迟握手、分块/超大记录/文件重写及没有 PTY 输出的真实 GPUI 标签刷新。工作区 fmt、全目标 check、全 feature clippy 均通过。全量串行测试停在 Backend 的 `production_initial_candidate_and_rebound_keep_policy_roots_identities_and_release`（`crates/backend/src/app/backend_host/binding/tests/runtime_dependencies.rs:281`，`backend admission is busy`；976 个通过），该项隔离重跑通过；未宣称全工作区测试通过。名称同步尚未完成四个原生 TUI 的手工端到端验收。

### Codex / Claude 名称来源修复（2026-11-05）

修复名称来源覆盖不足，而非在 UI 推测标题；仍使用同一个 `session_name` 展示字段，不改 Desktop、工作状态或 resume 身份。

- Claude Code 的 helper 保留原生 `session_title`，启动时 transcript 尚未创建也能显示名称。hook 名称以接收时的文件 EOF 为 checkpoint，旧 transcript 历史不能覆盖新名称或复活已清除的名称；后续重命名仍可观察。同一 session 的 transcript 路径迁移会重新绑定读者。
- Codex 的默认 `threads.title` 不一定出现在 `session_index.jsonl`。新增 adapter 私有的只读 SQLite 查询，分别处理原生默认标题、显式 `name` 与 index fallback；当前原生清空优先于旧 index。数据库不可用时保留已知 metadata。非默认 VFS 限制数据库/WAL/SHM 的写入、创建与初始化；锁定、未知 schema 或低权限失败不影响 agent 会话。读取预算、显式可选 metadata 文件路径与无隐式回退规则见 [crate README](../../crates/terminal-agents/README.md#native-session-names)。

隔离真实 CLI 控制使用实际 `PreparedAgent`、helper、Unix receiver 与 codec：Claude Code 2.1.318 在启动时发布 `--name` 名称，之后 `/rename` 更新；Codex 0.166.0 在 index 尚不存在时发布原生数据库默认标题，之后 `/rename` 更新。使用临时 homes、合成输入与本地 fixture，不读取既有用户会话；不把此控制等同于生产 Dock 或 provider/桌面全链路验收。

验证：adapter 56 个 nextest 测试通过（包含 9 个实际资产 Node 场景），覆盖 hook 缺失/清空、名称优先级、checkpoint、路径迁移、独立进程 WAL 提交、原生文件集合/内容不变、数据库锁定/缺失/未知 schema、静态特殊文件/符号链接拒绝。10 个变更路径主动 LSP 检查无诊断；工作区 fmt、全目标 check、全 feature clippy 通过。工作区串行测试中 Backend 995 项通过，仍停在 Desktop 的 `navigator_native_rename_preserves_new_session_tabs_before_and_after_snapshot_flush`（`apps/octarium-desktop/src/app/startup/navigation/tests.rs:114`，27 项通过）；本轮未修改该并行工作，不宣称全工作区测试通过。最终日志 `/tmp/octarium-name-repair-final-{fmt,check,clippy,tests}.log`。

### 启动预算（2026-11-04）

版本探测的预算从 3 秒提高到 15 秒；原生 session 的外层启动预算从 10 秒提高到 60 秒，覆盖 admission 后的排队、文件系统/SDK 发现与 adapter 握手。adapter 自身的握手时限仍独立生效；未放宽 stop、PTY 清理或 hook 通信时限。到期仍终止并回收版本探测进程，晚到的启动 generation 不能附着，继续由原 owner 负责清理。Desktop 与 ACP 本轮未改动。

回归先复现旧预算下 4 秒 `--version` 超时和 20 秒未结束的启动被提前退休，再验证新预算成功、到期 kill/reap、公开 request 仍 Pending 以及晚到 generation 退休。adapter 44 个测试、Backend 启动相关 78 个测试和 UI startup-owner 7 个测试通过；没有把超时改成无限等待。

### 滚动性能（2026-11-04）

保留原生鼠标坐标、全部报告、Shift 本地交互与普通 scrollback；只合并同一个 wheel 事件中的 transport 提交。小于一格的输入和尚未产生 PTY 输出的原生输入不再触发空重绘，本地历史只在 offset 改变时刷新。渲染在终端锁内仅复制可见网格，样式、排版与绘制移到锁外；每个 panel 的 glyph cache 限制为 2,048 项，每项文本最多 1 KiB，并包含字体、字号与颜色键。逐格已排版 glyph 直接绘制，IME 仍走完整文本行路径。

固定自动化控制的诊断数据（debug 构建，不是原生窗口 FPS）：
- 241 个滚动事件仍产生全部 80 个鼠标报告，transport 提交由 80 降为 61，空通知由 241 降为 0；该次事件处理约 46 ms → 1 ms。
- 密集文本的 30 次重绘，热路径 shaping 调用由 95,040 降为 0；终端锁内累计约 110 ms → 4 ms，整体约 819 ms → 128 ms。时延只作诊断，回归断言行为与有界资源，不设机器速度阈值。
- 同一原生离屏窗口的新旧 cell 绘制路径 33,792 个像素完全一致，覆盖中文、字体回退、emoji、组合字符、斜体、重叠与边缘裁剪。此项不替代真实 agent 的交互帧率验收。

`ui-terminal` 的 36 个库测试、Backend 真实 PTY 的 9 个测试、adapter 的 44 个测试及原生离屏比较通过；UI 回归包含输出到达后的正常刷新、本地历史上下边界、cache 样式隔离/淘汰/大文本边界。受影响 UI crate 的全目标 clippy 与 10 个变更路径的主动 LSP 检查通过。工作区全目标 check 通过；fmt 报告并行 ACP/Backend history 文件差异，clippy 停在 `crates/acp/src/driver.rs:242` 的 `type_complexity`，全量串行测试停在 ACP 的两项旧 resume/history 断言（`crates/acp/tests/runtime/isolation.rs:172`、`crates/acp/tests/runtime.rs:51`）。本轮未改动这些并行代码，未宣称全工作区通过。最终日志为 `/tmp/octarium-scroll-workspace-{fmt,check,clippy,tests}.log`。真实 PTY 字节传输、离屏像素和虚拟窗口时序分别记录，不包装成四个 agent 的原生端到端性能验收。

### Codex / OpenCode 滚动迟滞原因分析（2026-11-04）

后续实测确认早先固定小网格的虚拟控制不足以代表大视口。完整 panel 的 debug 离屏控制在 1600×1000 下 scene p50 约 141 ms；仅临时绕过逐图元空间排序降至约 23 ms，实验已撤销以保留重叠正确性。公共 PTY 的即时子进程控制 p50/p95 为 16.93/19.82 ms；绕过 Octarium 的隔离 Codex 控制约 0.44/0.57 ms。另有缺失同步结束标记时超过 500 ms 不提交的已知缺陷，但尚未证明是本次原生滚动触发原因。以上不是发布版或可见窗口端到端时延，也未作为生产修复交付。复现、证据边界和修复优先级见[滚动迟滞诊断](scroll-latency.md)。

### 公共滚动链路修复（2026-11-04）

后续已替换 Unix PTY 的固定轮询为队列发布后的 wake 与 PTY readiness，保留有界处理、FIFO、背压和原 owner 的关闭/reap。补齐 VTE 同步更新的空闲/持续输出 deadline 与 EOF 最后帧；永久 poll 故障不再重复忙循环，shutdown 锁争用也计入期限。相同 80 次真实 PTY 控制的 p50/p95 从 16.93/19.82 ms 降至 0.41/0.46 ms，不含窗口呈现。

绘制使用逐 glyph 的保序 barrier，没有采用会重排重叠纹理的共享 layer。完整 panel debug 控制在 1600×1000 的 scene p50 从约 141 ms 降至 99 ms，2400×1400 从约 373 ms 降至 234 ms；大视口绘制仍是未完全解决的成本，不能宣称已经达到原生交互流畅性目标。Backend 的 21 个 terminal/等待测试、ui-terminal 的 36 个库测试、33,792 像素零差异比较及受影响包 check/clippy 通过。详细修复、基线、剩余限制与工作区检查记录见[滚动迟滞诊断](scroll-latency.md)。未修改 Desktop/ACP，实际 Codex/OpenCode 可见窗口 present/backlog 复测仍待完成。

### Dock 状态角标（2026-11-04）

删除 terminal agent 底部状态栏，将状态放在标签产品图标的右下角，不再占用终端高度。与 Session Dock 共享 `octarium_component::activity::dot` 的 7/16 rem 圆点、语义色与 1400 ms 同步呼吸动画；两种 feature 各自解释状态，shared Dock 不接入 agent 协议。启动/工作蓝色呼吸，停止警示色呼吸，等待为静态警示色，失败为静态错误色；正常空闲与干净退出不显示点。未知为低强调点，断线或不支持观测时为警示点。图标/角标的本地化 tooltip 和可访问名称保留生命周期/工作状态、覆盖度、轮次详情，不修改 Backend 状态或 PTY 输入。

回归包含无 PTY 输出的标签刷新、右下角几何关系、终端视口不减高、结束后停动画、四种产品、明暗主题、中英文、窄/宽窗口与 rem 缩放；共享圆点单测覆盖 reduced motion。测试挂载真实 panel title 或共享 helper，不冒充完整生产 Dock 与原生桌面验收。

验证：`ui-terminal` 41 个库测试与 `octarium-component` 24 个库测试全部通过，8 个变更路径主动 LSP 检查无诊断，工作区全目标 check 与全 feature clippy 通过。Session 套件 585/588 通过，仍有 3 项既有 transcript 断言失败；全量串行测试停在 Desktop 的 `navigator_native_rename_preserves_new_session_tabs_before_and_after_snapshot_flush`（`apps/octarium-desktop/src/app/startup/navigation/tests.rs:114`，27 项通过），fmt 报告并行文件 `crates/ui-sessions/src/panel/tests/settings/thinking_layout.rs` 的差异。本轮未改动这些失败路径，受影响文件格式与 `git diff --check` 通过；不宣称全工作区测试通过。最终日志 `/tmp/octarium-tab-status-final-{fmt,check,clippy,tests}.log`，Session 完整日志 `/tmp/octarium-tab-status-session-tests.log`。

### 重启恢复与 locator 冲突（2026-11-05）

`ReadFailed: Native locator changed during discovery` 来自原生 Session discovery 的身份保护：同一 agent/native id 已有持久绑定，但新 discovery 给出的完整 locator/authority 与绑定不一致。它不是 terminal 名称同步报错；一个冲突会使本次 catalog 读取失败。已用实际 Backend discovery 回归复现，确认不会覆盖原绑定或启动进程。ACP 环境指纹改变、路径拼写/别名或存储 authority 改变是待按现场 agent/config 区分的来源，截图本身不足以确定哪一种；本轮没有取消此保护。

terminal-agent 的恢复链路原先确实只到 adapter 参数，Dock 仅保存终端 id，重启会变成普通 shell。现已补齐：

- Domain 保留版本化 managed intent 与可选 opaque locator，API/Backend 发布精确选择元数据；UI/持久化不解读产品字段。普通旧 terminal leaf 不变，无法为旧记录追溯补出原生目标。
- `prepare_in` 捕获 workspace/executable/storage context，`restore` 检查原生目标。缺少 locator、未知 agent/version、authority 改变或目标丢失均保留 unavailable managed leaf，不回退 shell/Last/new，也不重放输入。
- OpenCode 通过公开 API 确认存在后，在 TUI 插件中 sync/get/navigate 既有 route，不使用可创建缺失会话的 `--session`。Pi/Claude/Codex 校验原 transcript/native id，首次观测加载 ID 必须吻合。Pi 的输入/tool 防护是额外检查，公开 extension 不能提供原子 strict-open 或阻止所有其他 extension 主动发起工作；config/profile-only 或 wrapper-local authority 也不作超范围保证。
- 待启动/失败时保留原 leaf；隐藏 retained 工作区也收集身份变更。仅在 capture 被 owner 接纳后 ack，拒绝时保留 dirty 并退避重试。正常关闭在保存 admission 与 PTY shutdown 前分别刷新 managed leaves，保留原 Session capture；不宣称新进程启动前已有同步磁盘确认。

隔离真实 CLI → facade/helper/receiver 控制：Pi 1.5.0、OpenCode 2.2.5、Claude Code 2.1.318 重启后观测到同一原生 ID。Codex 0.166.0 的 `/status` 先确认同一 ID，但该版本直到下一次合成本地输入才发布启动 hook，届时 observer 确认同一 ID；刚恢复不能据此宣称监听就绪。使用临时 homes、合成历史/本地 fixture，不读取既有用户会话，不把这些控制当作生产 Desktop 冷重启或真实 provider 验收。

回归覆盖 legacy/managed/future/invalid payload、pending/failed leaf 保留、身份遗漏/切换/迟到帧、loaded-ID mismatch、原生目标缺失、storage authority 改变、无创建 route、metadata ack/去重，以及真实 Dock restore 与关闭准备后的目标变化。验证：Domain/API/adapter/ui-terminal 的 190 个 nextest 测试全部通过，adapter 包含 11 个实际资产 Node 场景；Backend discovery/终端状态 9 项通过，ui-workspace 18 项通过。ui-app 119/120 通过，唯一失败为既有 `production_agent_keys_keep_provider_run_node_namespaces_and_reject_foreign_owner`（`crates/ui-app/src/app/tests/selected_controls/subagents.rs:115`）；新 Dock restore 与关闭 checkpoint 控制均通过。10 个变更路径主动 LSP 检查没有诊断，其中 8 个确认 clean、2 个未确认。工作区 fmt、全目标 check、全 feature clippy 均通过；串行全量测试停在 ACP 的 `explicit_connection_discovers_settings_without_prompt_and_fences_each_real_mutation`（`crates/acp/tests/backend_registration.rs:538`）和 `registered_fifo_keeps_queued_occurrences_out_of_history_and_resumes_only_the_paused_head`（`crates/acp/tests/backend_registration/queue.rs:160`），均返回 `BackendError { code: Busy, ... }`，该 integration target 11 项通过、2 项失败、1 项忽略。本轮未修改这些失败路径，不宣称全工作区测试通过。日志为 `/tmp/octarium-resume-final-{fmt,check,clippy,tests}.log`，scoped 日志为同前缀的 `core`、`ui-app`、`backend`、`ui-workspace`。各层证据不互相替代。

### Claude / Codex / Pi 名称来源补齐（2026-11-05）

本轮先验证真正的 Dock，而不是根据独立 title fixture 推断刷新缺陷。实际生产 Dock 的 active/inactive 标签，在不强制 root redraw、没有 PTY 输出的条件下，均能接收名称变化与清除；因此没有增加额外 Dock 订阅或全局重绘。

- Pi 除显式 `getSessionName()` 外，按原生会话选择器规则读取 `getEntries()` 的首个非空 user text；跳过 image-only/assistant。`session_info_changed`、`message_end` 立即刷新，周期原生 checkpoint 仍负责恢复丢帧。不是模型生成的摘要，也不用名称判断工作状态。
- Codex 精确恢复完成预检后，即用已验证的 saved ID 启动只读名称 reader，不再等待首次输入触发 hook；只发布名称，不伪造 Connected/Ready，首次加载 ID 的保护仍保留。
- Claude 补读 title-only `custom-title.json`，与 hook 名称、transcript 的显式/自动标题按来源优先级合并。没有标题时继续按原生 session-list 的 stored summary / last-prompt / 首个有意义 user text 回退，只发布有界标签，不生成摘要。过滤 foreign、tool result、meta/compaction/sidechain 与内部 markup；command/plugin 特殊标签转换仍为 best-effort。缺失、显式清除、文件替换、receipt checkpoint 与未扫描至 EOF 分开处理，避免历史标题复活或大文件扫描中闪现旧名。
- Backend 名称走每个 run 的有界 latest-value mailbox，由同一 worker 投影；即使活动队列已满，最新 rename/clear 也不会永久丢失。最终退出后的名称更新不改变生命周期、退出码或轮次结果。

真实 CLI → 当前 facade/helper/receiver 控制使用隔离临时 homes 与合成本地数据：Claude Code 2.1.318 的启动名、未命名会话默认标签与 `/rename`、Codex 0.166.0 的 default name / 无新输入的 resume name / `/rename`、Pi 1.5.0 的未命名会话列表标签与 `/name` 均发布正确的中性名称。没有读取现有用户历史，不把本地 provider fixture 当作 OS 网络沙箱或远程 provider 验收。实际 Dock 的前后台应用另有生产路径回归，两层控制不冒充一次完整原生 Desktop 端到端验收。

相关回归：adapter/ui-terminal **112/112**（adapter 69，包含 12 个实际资产 Node 场景），Backend terminal state **9/9**，实际 Dock title 与独立 retained-title owner 控制均通过。补充的两个先红后绿控制覆盖 hook checkpoint 保留 AI/summary/last-prompt/first-prompt 的回退来源，以及无名称的替换文件清除旧 hook 标题。10 个变更路径主动 LSP 均确认 clean。

ui-app **120/121**，唯一失败仍为既有 `production_agent_keys_keep_provider_run_node_namespaces_and_reject_foreign_owner`（`crates/ui-app/src/app/tests/selected_controls/subagents.rs:115`）。最终工作区 fmt、全目标 check、全 feature clippy 均通过；全量串行测试在 Backend lib 停止，1017 项通过、2 项失败、1 项忽略：`production_initial_candidate_and_rebound_keep_policy_roots_identities_and_release`（`crates/backend/src/app/backend_host/binding/tests/runtime_dependencies.rs:243`，`backend admission is busy`）和 `ordinary_file_replacement_does_not_invalidate_unrelated_expanded_branches`（`crates/backend/src/files/watch/tests.rs:17`，`native structure event not delivered`）。两个失败项随后各自隔离重跑均通过；本轮未改动这些失败路径，不宣称全工作区测试通过。

最终工作区日志为 `/tmp/octarium-name-followup-verified-{fmt,check,clippy,tests}.log`，ui-app 日志为 `/tmp/octarium-name-followup-verified-ui-app.log`；112 项 scoped 与 Backend/Dock 控制日志为 `/tmp/octarium-name-followup-{core,backend,dock,owner}-final3.log`。三种原生 CLI 最终控制见 `/tmp/octarium-name-followup-native-final3.jsonl`，未命名 Claude 补充控制见 `/tmp/octarium-name-followup-native-claude-unnamed-final3.jsonl`。

### 安装位置与存储 authority 去假设（2026-11-05）

移除四个 adapter 的 `ProgramSpec.home_dirs` 和 resolver 内置安装目录。只认绝对 `OCTARIUM_*_BIN` 或启动进程 PATH 中的绝对项，并验证文件可执行；错误的显式配置不再落到另一份安装。图形应用 PATH 不包含 CLI 时，必须配置启动环境或可执行文件，而不是拼接本机的 `.local/bin`、Homebrew 等目录。

Codex 私有名称 reader 不再推导 `$HOME/.codex`、`session_index.jsonl` 或 `state_5.sqlite`。改用可选的精确文件配置 `OCTARIUM_CODEX_SESSION_INDEX` / `OCTARIUM_CODEX_STATE_DB`，创建 observer 时捕获，纳入恢复上下文校验。两个来源互不依赖；未配置或不能确认的来源保持不可用，不影响 CLI 自身的存储规则、启动、工作状态与原生会话身份。Claude/Pi 保留原生给出的 session 文件，OpenCode 保留原生 API 查询；不从可执行文件所在目录推导数据目录。

验证：adapter 的 72 项 nextest 测试通过（含实际资产 Node 场景）。新增纯 resolver 输入控制覆盖任意安装路径、PATH 顺序、显式 override 优先、无隐式回退、不可执行文件与非法 override；metadata 控制覆盖只配置数据库、只配置 index、两者缺失/非法时不可用，以及自定义数据库文件名且不创建猜测路径。实际用户安装、私有配置与历史均未读取；ACP 并行改动不在本轮范围。

最终验证使用仅含本轮暂存内容的独立快照，排除 ACP / 消息分组的并行修改：全 workspace 格式、all-targets check 与 all-features Clippy 通过；adapter 72 项测试通过，7 个修改路径主动 LSP 检查无诊断。全量测试在 Backend 文件监听用例 `ordinary_file_replacement_does_not_invalidate_unrelated_expanded_branches` 失败（`native structure event not delivered`，1018 passed / 1 failed / 1 ignored）；该用例单独复测通过，不能据此宣称全量测试通过。日志见 `/tmp/octarium-portable-index-final-{fmt,check,clippy,tests,adapter,watch-retry}.log`。

## 验收清单

- [ ] 固定版本从显式入口启动真实 TUI，Unicode、resize、快捷键、粘贴和登录环境正常。
- [ ] 普通提交、连续两轮、无输出的长工具执行及流式重绘，状态均不依赖终端文本。
- [ ] 权限允许、拒绝、取消及多个并行请求，等待状态准确进入并退出；hook 载荷缺少 request id 时，同一轮同一工具的并行请求会合并为同一身份。
- [ ] 需要用户回答与本轮正常结束分开；提交被 hook 阻止、Stop hook 要求继续时不误报 Ready。
- [ ] 工具失败、API 失败、Ctrl+C、正常退出、强杀、观察通道失败分别得到正确状态。
- [ ] 子代理/后台任务存在时，不用单一工具或子代理结束结算父轮或全部活动。
- [ ] 多工作区、多实例、原生会话切换、重复/乱序/迟到事件和 PID 复用不会串状态。
- [ ] 队列溢出、helper 失败、hooks 被禁用及未知 CLI 版本都能拒绝完整支持或显式降级。
- [ ] 用户 hooks、权限策略与原生输出保持有效；集成不会回答权限或修改 agent 决策。
- [ ] 工作区隐藏后持续收集；关闭中有事件、关闭前启动未完成时，最终无子进程和观察资源泄漏。
- [ ] 订阅重同步正确；应用重启后不把保存的 Working 当作仍在执行，也不自动重跑 agent 任务。
- [ ] 普通终端仍恢复新 shell；受管理终端按保存的精确 opaque locator 恢复历史，不用 `Last`/标题/提示词猜测。缺少目标或恢复失败保留受管理记录，不伪装成新任务；不把此前 Working 当作仍在执行。
- [ ] 在隔离配置的真实本地控制中，事件被接收端接纳到 snapshot 发布的延迟目标为 p95 ≤ 500 ms；
  原生 hook 触发延迟单独测量，不把约 6 秒/60 秒的通知机制包装成即时状态。

验证分层：纯 reducer 的状态/因果测试、adapter 固定事件样本、真实 PTY + helper
的集成测试、安装版 CLI 的可重复控制、原生桌面交互。fixture 通过不能替代真实
CLI 或原生验收。实现时按 [README](../../README.md) 和所属 crate 的检查命令
运行 scoped checks，交付前完成适用的工作区检查，并单列未执行的平台/provider 门禁。

## 外部依据与待确认项

以下页面用于确认候选接入方向，不构成任何安装版本的兼容性承诺：

- [Claude Code hooks reference](https://code.claude.com/docs/en/hooks)：公开事件与 hook 生命周期。
- [Hooks guide](https://code.claude.com/docs/en/hooks-guide)：权限/闲置通知延迟、Stop hook 阻止继续的语义。
- [CLI reference](https://code.claude.com/docs/en/cli-reference)：`--settings` 会话级注入及会话标识参数。
- [Settings](https://code.claude.com/docs/en/settings)：配置优先级；hook 嵌套合并和策略限制仍须版本实测。

P0 的决定性问题是：首个目标能否通过公开来源覆盖所有核心状态，尤其是
等待解除、中断和最终结束。如果不能，必须把缺口解决或显式缩减兼容范围后，
才能宣称「能够捕捉其工作状态」。
