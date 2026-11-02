# 终端 Agent 适配与工作状态观察

状态：规划提案，尚未实施。本文中的类型名称、模块位置和验收指标均为拟议内容。

## 目标与首期范围

在 MiniPi 中启动和操作 agent 的原生终端界面，同时在终端之外准确知道：
它是否正在工作、是否需要用户输入或授权、本轮是否结束、进程是否退出，
以及这些判断是否仍有可靠的观察来源。

首期按「MiniPi 显式启动的本地终端 agent」设计：MiniPi 捕获启动配置、
拥有 PTY 和进程生命周期，并为这次运行安装只观察状态的集成。
用户通过原生 TUI 输入、授权、中断及操作命令。建议先验证 Claude Code，
因为其公开 hooks 可以提供工作开始、工具调用、权限请求及响应结束的候选信号；
是否足以完整捕捉工作循环，必须经过 P0 的版本实测。

用户在普通 shell 中任意启动的 agent、附着应用外已有进程、远程主机、
跨应用重启恢复进程，列为后续范围。普通终端继续是普通终端，
不因检测到可执行文件名或某段输出就自动获得 agent 身份。

现有 Pi RPC、Codex App Server 会话是另一种交互模式。终端模式复用其
中立身份、观察和能力设计经验，不要求把 TUI 操作伪装成结构化命令回执。
首期也不承诺聊天消息重建、模型切换、队列控制或子代理精确控制。

## 当前基础与缺口

| 现有能力 | 当前入口 | 对本次工作的含义 |
| --- | --- | --- |
| 原生 agent 注册与调度 | [agent-protocol](../../../crates/agent-protocol/README.md)、[Desktop 注册](../../../apps/minipi-desktop/src/agent.rs) | Pi、Codex 已有结构化接入；终端接入应显式区分交互模式与能力 |
| 终端绘制、输入、工作区保留 | [ui-terminal](../../../crates/ui-terminal/README.md) | 可复用终端体验及迟到启动、关闭 settlement |
| PTY、登录环境、进程组清理 | [Backend terminal](../../../crates/backend/src/terminal.rs) | 当前启动 login shell；需要增加明确的受管理命令启动路径 |
| agent 产品状态 | [RuntimeState](../../../crates/domain/src/session/catalog.rs)、[状态投影](../../../crates/backend/src/sessions/resource/routing.rs) | 现有会话能表达 Running、WaitingForInput 等；没有终端运行的语义观察模型 |
| typed snapshot 与订阅 | [Backend](../../../crates/backend/README.md)、[API snapshot](../../../crates/api/src/snapshots.rs) | 复用快照、事件、代次隔离的模式；终端运行需要自己的 typed 入口 |

当前 `TerminalRuntime` 提供输出变化、标题、错误、退出和清理事实，
没有工作状态来源。`AgentRuntimeHost` 则要求原生身份确认和结构化
`SessionIntent`/receipt，不能直接当作只有 PTY 输入的通用包装。
`WorkspaceTerminalId` 与 `SessionId` 已有明确区别，不能互换。

适用合同：

- [Agent-neutral flow](../10-29-agent-adapter/design.md)：具体协议归 adapter，Backend/UI 不解码原生字段。
- [Terminal tabs and retained PTYs](../../spec/workspace/workspace-dock-snapshot-contract.md#terminal-tabs-and-retained-ptys)：工作区切换、身份、关闭、reap 与恢复。
- [Runtime composition](../../spec/architecture/runtime-dependency-composition-contract.md)：Desktop 组合和注入。
- [Hook observations](../10-29-agent-adapter/hook-observations.md)：已有 hook 执行记录不等于 agent 工作状态或审批权限。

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
| Pi TUI | 第二个候选；优先调查其公开 extension 事件 | 已有 RPC/子代理观察经验不证明 TUI 具备相同能力；验证后才承诺 |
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
登录环境解析与用户 PATH 可用性需做真实启动验收。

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

P3 的具体布局和交互遵守 [GPUI Kit](../../../.agents/skills/gpui-kit/SKILL.md)
及 [Design Guides](../../../.agents/skills/gpui-kit-design-guides/SKILL.md)，实施时读取；
本提案不规定新的页面结构、颜色或交互控件。

建议先交付 P0–P2 的纵向闭环，再做 P3；P0 未验证前不承诺全部 CLI 或交付日期。
首期平台以本机 macOS 为验证起点，Linux、Windows 各自保留真实 PTY 与原生验收。

## 验收清单

- [ ] 固定版本从显式入口启动真实 TUI，Unicode、resize、快捷键、粘贴和登录环境正常。
- [ ] 普通提交、连续两轮、无输出的长工具执行及流式重绘，状态均不依赖终端文本。
- [ ] 权限允许、拒绝、取消及多个并行请求，等待状态准确进入并退出。
- [ ] 需要用户回答与本轮正常结束分开；提交被 hook 阻止、Stop hook 要求继续时不误报 Ready。
- [ ] 工具失败、API 失败、Ctrl+C、正常退出、强杀、观察通道失败分别得到正确状态。
- [ ] 子代理/后台任务存在时，不用单一工具或子代理结束结算父轮或全部活动。
- [ ] 多工作区、多实例、原生会话切换、重复/乱序/迟到事件和 PID 复用不会串状态。
- [ ] 队列溢出、helper 失败、hooks 被禁用及未知 CLI 版本都能拒绝完整支持或显式降级。
- [ ] 用户 hooks、权限策略与原生输出保持有效；集成不会回答权限或修改 agent 决策。
- [ ] 工作区隐藏后持续收集；关闭中有事件、关闭前启动未完成时，最终无子进程和观察资源泄漏。
- [ ] 订阅重同步正确；应用重启后不把保存的 Working 当作仍在执行，也不自动重跑 agent 任务。
- [ ] 在隔离配置的真实本地控制中，事件被接收端接纳到 snapshot 发布的延迟目标为 p95 ≤ 500 ms；
  原生 hook 触发延迟单独测量，不把约 6 秒/60 秒的通知机制包装成即时状态。

验证分层：纯 reducer 的状态/因果测试、adapter 固定事件样本、真实 PTY + helper
的集成测试、安装版 CLI 的可重复控制、原生桌面交互。fixture 通过不能替代真实
CLI 或原生验收。实现时按 [README](../../../README.md) 和所属 crate 的检查命令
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
