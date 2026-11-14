# Herdr 的 Terminal Agent 监测机制

状态：**历史**。外部实现调研快照，不是 Octarium 当前行为契约，也不是变更提案的验收记录。

本次对照 Herdr `master` 提交 `ee5bfb5041bb3e4a49d591c72308aae3c81ecdde` 的源码、官方 TUI 文档及版本化 0.8.2 文档。未运行 Herdr、真实 Agent 或本仓库测试；以下区分源码事实与设计建议。

## 结论

Herdr 使用“前台进程识别 + 单一生命周期权威 + 屏幕规则回退 + 注意力状态聚合”。它不是纯 Hook 方案，也不是通过 OCR/模型阅读截图。对没有完整事件接口的 Agent，它从自身终端模拟器的实时底部文本及 OSC 标题/进度中提取状态；有完整生命周期集成且正在上报时，改用集成事件，不同时让屏幕回退争夺同一状态。（来源 1、2、3）

Octarium 当前方案则是托管启动 + 原生 Hook/插件 + 统一状态归约，明确不把 ANSI 输出或静默时长当作工作证据。两者目标分别偏向“广泛发现并提示注意力”与“语义证据和不确定性分离”。（来源 10）

## 1. 身份识别不等于工作状态识别

Herdr 从 pane 的前台进程组识别 Agent，而非必须通过专用 Agent 启动按钮。`identify_agent_process_in_job` 优先检查组长，再遍历同组进程按优先级选择；进程名会结合路径/argv 归一化，兼容部分 Node/Python 启动器。此处不能概括为扫描任意后代进程。（来源 3）

主检测循环一般间隔 300 ms，但不是每次都扫描进程或解析屏幕：内容序号缓存跳过部分未变化的空闲画面；已识别 Agent 的常规进程重查间隔为 5 秒，首次获取阶段更快。完整生命周期权威可进一步跳过稳定前台组的进程探测。（来源 4、5）

限制：Herdr pane 内再启动 tmux 时，不能直接透视其内部 Agent；宿主 wrapper 可以用 `HERDR_AGENT` 提示一个已支持的 Agent，不能据此凭空增加新产品支持。（来源 1）

## 2. 屏幕检测是结构化、可维护的规则引擎

输入为 `DetectionInput { screen, osc_title, osc_progress }`。文本来自终端的实时底部，不随用户向上滚动的 viewport 改变。TOML manifest 描述匹配区域、字符串/正则条件、组合条件、优先级以及可见证据标记；匹配规则取最高优先级，同优先级保留先匹配项。（来源 1、6）

Claude manifest 的实际例子（来源 7）：

- OSC 标题的特定动态符号识别为工作中；标题规则可能比正文规则更高优先级。
- 底部 12 个非空行中的 `esc to interrupt` 等实时提示识别为工作中。
- 当前权限区域内同时匹配 `do you want to proceed?`、`esc to cancel` 和 Yes/No 选项，识别为阻塞。
- 详细 transcript 浏览界面设置 `skip_state_update = true`，不拿历史显示内容覆盖当前状态。

已知 Agent 没有匹配规则时，回退为 `Idle`，explain 原因为 `default_known_agent_idle_fallback`；未知 Agent 为 `Unknown`。官方文档明确提示：未识别的权限/问题 UI 可能被误判为空闲。这是 Herdr 的实用性取舍，不是精确生命周期保证。（来源 1、6）

## 3. Hook 不是“能接就全部设为权威”

源码 `full_lifecycle_hook_authority` 的内置权威名单为 Pi、OMP、MastraCode、OpenCode、Kilo、Kimi。完整集成有效且不与进程身份冲突时，`should_ignore_detected_state_under_full_lifecycle_hook` 忽略常规屏幕状态更新；进程退出仍有独立处理。（来源 3、8）

官方 0.8.2 文档把 Claude Code、Codex 列为屏幕状态权威，集成补充会话等信息；其原因是部分 Hook 无法覆盖授权结果、Escape 中断或其他转换。不要误以为安装 Claude/Codex 集成就消除了屏幕启发式。（来源 1、2）

Pi 扩展通过 `HERDR_ENV`、`HERDR_SOCKET_PATH`、`HERDR_PANE_ID` 找到宿主和 pane，使用 socket JSON RPC 上报 `pane.report_agent`/`pane.report_agent_session`，携带 source、seq 和原生会话身份。`agent_start` 置工作中；`agent_settled` 且 `ctx.isIdle() === true` 才清除活动标记；自定义 `herdr:blocked` 计数优先于工作状态。待发送状态采用 latest-value 槽位，避免排队堆积过期状态。（来源 9）

## 4. 防抖和注意力层构成“监控效果”

对于没有明确可见空闲证据的 `Working → Idle`，Herdr 先暂缓转换：100 ms 重查，达到 3 次后续确认或 700 ms 上限后放行；明确可见空闲、身份变化、退出等情况不走这条等待路径。稳定可见 blocker 另有 800 ms 刷新机制。（来源 5）

底层 `AgentState` 只有 `Idle / Working / Blocked / Unknown`。`done` 属于查看/注意力语义：空闲但尚未被标记已查看。显式 focus 会确认查看，读取内容不会；各 TUI 客户端的查看记录可与 CLI/server 不同。状态向 pane、tab、workspace 聚合，用户据此找到需要处理的位置。（来源 1、3、11）

`agent prompt --wait` 在非工作状态提交后，要求最多 5 秒内先观察到 `working` 或 `blocked`，再等待目标状态，避免旧 idle 直接完成等待。但官方明确说不关联单独 turn；如果提交前已工作，原有一轮结束也可能满足等待。（来源 11）

## 5. 规则运维

manifest 可以热加载并接收兼容的远程更新；本地 override 优先。远程规则只能更新已知 Agent 的检测，增加新 Agent 身份仍需二进制支持。`herdr agent explain` 能展示规则来源、匹配区域、命中规则、可见证据和空闲回退原因。（来源 1、6）

这使易变的 CLI UI 兼容性从部分 Rust 发布周期中分离出来，但没有消除启发式维护成本。

## 与 Octarium 对照

| 方面 | Herdr | Octarium 当前 |
| --- | --- | --- |
| 识别入口 | 前台进程组识别；也支持集成自报 | 显式托管启动 Agent |
| 生命周期状态 | 完整集成有效时由其负责，否则屏幕/OSC 规则 | 原生 Hook/插件适配后的语义观察 |
| 没有充分证据 | 已知 Agent 未匹配时可默认 idle | 工作状态保留/降为 Unknown，覆盖情况独立记录 |
| 模型 | 四种活动状态，另有 seen/done 注意力层 | lifecycle、work、coverage、last_turn 四轴 |
| 展示 | pane/tab/workspace 聚合、未查看完成状态 | 旧 GPUI 徽标已移 reference，NSH 尚未消费语义快照显示徽标 |
| 自动化边界 | pane 当前状态等待，不是逐 turn 完成协议 | 监测状态本身也不能代替任务结果验收 |

以上 Octarium 对照来自当前源码（来源 10、12）。

## 设计启示（建议，未实施）

- 可借鉴状态来源/命中解释、未查看完成标记和 workspace 注意力聚合。
- 若增加普通 shell 中的自动发现，应先增加前台进程身份层，不应把“有某个子进程”直接当作 pane 当前 Agent。
- 若增加屏幕回退，需要先修改当前“ANSI 不是语义证据”的契约；不要无声混入现有 reducer。
- 建议把屏幕结果保留为明确标注来源的辅助提示，原生权威状态优先。没有命中不应直接冒充原生 Ready。
- 如需可靠自动编排，应建立 turn/request 关联和结果验收，不能将 `done` 徽标当作任务成功证明。

## 来源

1. [官方 Agents 文档](https://herdr.dev/tui/docs/agents/)；[0.8.2 版本化 Agents 文档](https://github.com/herdrdev/herdr/blob/ee5bfb5041bb3e4a49d591c72308aae3c81ecdde/docs/versions/0.8.2/website/src/content/docs/agents.mdx)。
2. [官方 Integrations 文档](https://herdr.dev/tui/docs/integrations/)。
3. [Herdr src/detect/mod.rs](https://github.com/herdrdev/herdr/blob/ee5bfb5041bb3e4a49d591c72308aae3c81ecdde/src/detect/mod.rs)：AgentState、identify_agent_process_in_job、full_lifecycle_hook_authority。
4. [Herdr src/pane.rs](https://github.com/herdrdev/herdr/blob/ee5bfb5041bb3e4a49d591c72308aae3c81ecdde/src/pane.rs)：进程探测调度与 spawn_basic_detection_task。
5. [Herdr src/pane/agent_detection.rs](https://github.com/herdrdev/herdr/blob/ee5bfb5041bb3e4a49d591c72308aae3c81ecdde/src/pane/agent_detection.rs)：PendingIdleConfirmation 与内容序号门禁。
6. [Herdr src/detect/manifest.rs](https://github.com/herdrdev/herdr/blob/ee5bfb5041bb3e4a49d591c72308aae3c81ecdde/src/detect/manifest.rs)：DetectionInput、规则求值、fallback_explain。
7. [Herdr Claude manifest](https://github.com/herdrdev/herdr/blob/ee5bfb5041bb3e4a49d591c72308aae3c81ecdde/src/detect/manifests/claude.toml)。
8. [Herdr src/terminal/state.rs](https://github.com/herdrdev/herdr/blob/ee5bfb5041bb3e4a49d591c72308aae3c81ecdde/src/terminal/state.rs)：should_ignore_detected_state_under_full_lifecycle_hook、recompute_effective_state。
9. [Herdr Pi extension](https://github.com/herdrdev/herdr/blob/ee5bfb5041bb3e4a49d591c72308aae3c81ecdde/src/integration/assets/pi/herdr-agent-state.ts)。
10. Octarium：[terminal-agents README](../../../crates/terminal-agents/README.md)、[语义状态定义](../../../crates/api/src/terminal_agents.rs)、[状态归约](../../../crates/service/src/terminal_agents.rs)。
11. [官方 Agent automation 文档](https://herdr.dev/tui/docs/agent-automation/)。
12. Octarium：[终端当前编译边界](../../../crates/ui-terminal/src/lib.rs)、[旧状态徽标](../../../crates/ui-terminal/reference/panel/activity.rs)、[NSH runtime](../../../apps/octarium-client/src/nsh/controller/terminal/runtime.rs)。
