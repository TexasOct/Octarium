# Subagent 事件驱动实时监控调研

本文保留实现前的源码调研与方案建议。后续事件驱动实现已合回主工作区，实际变更、验证与运行时采用要求见[实现与验证记录](event-driven-implementation.md)。下文对轮询和缺失能力的描述是调研时的输入状态，不代表实现后的当前源码；真实会话的运行时采用与原生桌面验收仍需单独核实。

## 结论

可以取消固定间隔的主动轮询。建议目标是：**producer 转发子会话增量事件，backend 订阅并投影，UI 订阅既有 resource；持久化内容用提交通知或原生文件监听同步。** 首次打开、重连、发现序号缺口与人工刷新才读取完整快照。

短期收益最高的步骤是原生文件变更监听：替换后台对完整会话文件的周期读取，保留现有验证和会话重放。它能及时展示已提交消息，但不能单独实现完整的逐字正文流。完整方案还需要 producer 对后台 child 的消息增量提供明确的监控契约。

不建议只删除 UI 的两秒 timer，也不建议直接增加 WebSocket 服务：前者会遗留其他轮询和更新缺口，后者不能解决 producer 尚未转发所需事件的问题。

## 当前链路：有三处定时读取

| 位置 | 当前行为 | 去掉后的缺口 |
| --- | --- | --- |
| [UI set_agent_active](../../../crates/ui-subagents/src/subagents/control.rs#L85) | 激活时订阅 resource；同时每两秒调用 refresh_agent/inspect | resource 通知本身不保证产生新的 inspection，task/output/wire tail 可能停留在旧回复 |
| [Pi bridge](../../../crates/pi/src/process/subagents_bridge.ts#L128) | changed hint 合并后 observe；session_start 另建每秒 sampler，执行 observe/fullStatus/discover | 现有 producer 能力差异、正文变化和恢复语义不能靠直接删 sampler 解决 |
| [Backend child_history](../../../crates/backend/src/backend/child_history.rs#L95) | 每个 retained inspection 读取可信 sessionFile；读取结束约一秒后再次读取完整文件 | canonical 会话追加消息不会仅因停止 UI inspect 而停止读取，底层依旧有轮询 |

UI 的 sync 更新已有树快照与请求匹配的 inspection，见 [subagents.rs](../../../crates/ui-subagents/src/subagents.rs#L269)。桥接层 inspect 依然通过显式命令请求 producer，再发布 detail widget，见 [subagents_bridge.ts](../../../crates/pi/src/process/subagents_bridge.ts#L180)。

已有贯通通道为 producer → Pi bridge/widget → Rust decoder → backend resource → service snapshot/event cursor → UI resource；没有必要为了 UI 更新单独建立一个窗口级网络服务。身份、epoch、lease 和晚到结果隔离必须沿用[当前 observation 契约](../../../docs/spec/sessions/subagent-observation-contract.md#owners-and-data-flow)。

## 运行时事件与文件分别能提供什么

### Pi 会话本身有事件订阅

本地 Pi 1.4.0 的 SDK 文档展示 `session.subscribe()` 与文本增量；订阅针对具体 session。父 session 的 RPC 不会自动汇总另一个 child session 的原始事件。

- [本地 SDK 文档](../../../../../.pi/agent/install/releases/1.4.0/node_modules/@earendil-works/pi-coding-agent/docs/sdk.md:74)
- [AgentSession 自身事件转发与监听](../../../../../.pi/agent/install/releases/1.4.0/node_modules/@earendil-works/pi-coding-agent/dist/core/agent-session.js:649)
- [RPC 对当前 session 的订阅](../../../../../.pi/agent/install/releases/1.4.0/node_modules/@earendil-works/pi-coding-agent/dist/modes/rpc/rpc-mode.js:265)

pi-subagents 前台 child 在父进程内，后台 child 则由 detached runner 拥有。后台已有 `created.subscribe(processEvent)`，所以事件产生端存在；但其 `onChildEvent` 当前用于 runner 内部状态投影，不能当作已经向父 Pi 发布完整事件流。

- [后台 child 订阅](../../../../../.pi/agent/npm/node_modules/pi-subagents/src/runs/background/run-child-session.js:591)
- [runner 内部 onChildEvent](../../../../../.pi/agent/npm/node_modules/pi-subagents/src/runs/background/subagent-runner.js:3601)
- [detached runner 的 stdio 路由](../../../../../.pi/agent/npm/node_modules/pi-subagents/src/runs/background/async-execution.js:518)：日志文件或 ignore，而非现成的父子原始事件管道。

### Session JSONL 不是 token 流

Pi 在 `message_end` 持久化普通消息，调用 `appendMessage`。监听该文件可及时获得完整消息与 toolResult，无法保证看到生成中的文本增量。

源码还显示公开事件先发出，随后才执行会话持久化。因此不能假设收到 `message_end` 时文件必然已包含新消息；持久化内容需要“提交完成后的失效通知”或文件变更事件来触发同步。

- [持久化时序](../../../../../.pi/agent/install/releases/1.4.0/node_modules/@earendil-works/pi-coding-agent/dist/core/agent-session.js:751)
- [消息类型与 pending 文档](../../../../../.pi/agent/install/releases/1.4.0/node_modules/@earendil-works/pi-coding-agent/docs/message-types.md:145)

### 现有诊断日志也不等于稳定的监控协议

前台 `processEvent` 将投影后的事件写入 JSONL，包括收到的 message_update 和工具更新；但日志受 artifact 配置、大小预算和 best-effort writer 影响。

后台明确通过 `shouldPersistChildEvent` 排除 `message_update`。所以监听现有后台 events.jsonl 能提供部分活动/工具信息，不能直接得到完整文本流。

- [前台事件镜像](../../../../../.pi/agent/npm/node_modules/pi-subagents/src/runs/foreground/execution.js:914)
- [后台过滤器](../../../../../.pi/agent/npm/node_modules/pi-subagents/src/runs/background/run-child-session.js:17)
- [后台事件附加身份字段](../../../../../.pi/agent/npm/node_modules/pi-subagents/src/runs/background/run-child-session.js:149)：runId、stepIndex、agent；尚不足以直接替代完整 attempt/epoch 身份。
- [前台 best-effort JSONL writer](../../../../../.pi/agent/npm/node_modules/pi-subagents/src/shared/jsonl-writer.js:2)：默认 50 MiB 预算，超限可不再写入，异步流存在背压与关闭语义。

本机 pi-subagents 安装包版本为 0.81.0。对该包 JS/TS/JSON 的精确 `rg` 搜索未命中 `subagents:observer:v1:changed` 或 `runObservation`。仓库 contract 描述的 maintained observer fork 能力，不能直接归为当前磁盘安装包的现成功能；也不能据此判断已运行进程加载了什么。

## 方案比较

| 方案 | 是否取消固定间隔查询 | 能看到的内容 | 判断 |
| --- | --- | --- | --- |
| 只订阅现有树 resource | 可以移除一部分 | 已发布树状态、摘要和既有 inspection | 正文失效覆盖不足，不宜独立采用 |
| 原生监听可信 session/status/output 文件 | 可以 | 文件已提交的消息、状态和输出 | 最小可用改造；不是逐字正文流 |
| 监听现有诊断 events.jsonl | 可以 | 前台投影事件；后台部分活动和工具事件 | 可辅助，受过滤/预算/配置影响，不能充当唯一事实源 |
| producer 正式增量事件 + 快照恢复 | 可以 | 正文增量、工具进度、状态与完成事件 | 完整实时监控的推荐目标，需要补充后台 runner 到父进程的传输契约 |

## 建议实施边界

### 1. 文件同步先事件化

在 backend 现有 child history 所有者内管理原生 watcher，监听经 producer 授权且验证过的会话路径及必要父目录。不要从 agent 名字猜文件，也不要扫描整个 sessions 目录。

保留现有 `read_child` 的路径包含性、regular-file、header、lease/target 校验及成功批次比较。初版可在变化时继续做完整验证读取；是否需要增量 replay 应另行测量，不必把 reader 重写和 watcher 替换捆在一起。

采用“先注册监听、再初始读取”，并保留 dirty 标记：读取中再来事件，完成后继续读取一次。事件突发做有界合并，不能把正在读取时收到的变化丢弃。监听撤销与原有 inspection 生命周期一致；多个窗口/请求可共享路径观察，但 adoption 仍分别验证。

需要支持文件替换、暂时不存在、半写末行和监听错误；监听回调只是重新验证的信号，不是文件可信证据。无原生监听支持时明确报告能力状态，保留人工刷新，不悄悄退回定时轮询。

Cargo.lock 中已有传递依赖 `notify 7.0.0`，但 workspace 未发现可直接复用的后端 watcher 抽象。若采用 notify，应由负责监听的 crate 显式声明依赖，并核对选定版本的原生后端；不要用 PollWatcher 或 Node `fs.watchFile` 伪装事件驱动。

### 2. Producer 提供正式监控事件

对前台和 detached 后台 child 的既有订阅增加只读监控投影：完整运行身份、epoch、attempt、单调序号，以及消息开始/增量/结束、工具开始/进度/结束、执行终态、持久化提交 revision。

前台可由所属扩展转发；后台需要在 runner 与父 Pi 之间新增明确的事件桥。传输可评估受控本地 IPC，或正式注册、可恢复的增量 journal 加原生监听。当前源码没有足够证据支持直接复用现成后台原始事件 IPC，不应在实施前假设已经存在。

复用现有 Pi → backend → resource 的通道。按 UI 帧/短时间窗合并 token 和工具输出，消息有大小上限与背压，避免每个 token 都请求整份 inspect。合并 timer 仅由事件启动，不是周期轮询。

已提交消息继续以 canonical history 重放为准；生成中的内容单独投影。以消息/工具调用身份对账，完成后替换对应临时内容，不能制造重复消息，也不能将诊断流直接当作最终原文。

### 3. 删除 timer 前补齐恢复语义

先完成初始快照、订阅 ready、序号缺口/溢出后的快照重建、重连、终态最后一批内容同步和错误反馈，再分别移除 UI 两秒循环、bridge 一秒 sampler、backend history 一秒重读。

若使用 invalidation → inspect，dirty 状态须在请求进行中保留；inspection 自己引发的 resource 通知不得再次触发无穷 inspect。不能仅靠通用 resource.observe 实现“每次通知都查询”。

连接中断仅改变可观测状态，不代表子代理完成或失败；不得借本次监控改造改变 runner、retirement、控制请求及工作执行所有权。

## 验证要求（尚未执行）

- 空闲且无文件/producer 事件时，不发生周期 observe/inspect/全文件读取。
- 前台与 detached 后台分别验证文本增量、工具进度和最终输出。
- 突发事件、请求中再次变化、初始读取竞态、文件替换、半写、通知溢出及重连后无重复/遗漏。
- 同名不同 run/attempt、epoch 更换、关闭窗口与迟到事件保持隔离。
- canonical commit 与临时流对账；终态后保留末条正文与工具结果。
- 实际 native watcher/真实 child 验证独立于虚拟窗口测试，不以编译或文档替代验收。

## 外部一级来源

[Node 官方 fs.watch 文档](https://nodejs.org/api/fs.html#caveats)明确指出：不同平台行为不同；网络/虚拟化文件系统可能不可靠；filename 可能缺失；Linux/macOS 路径删除重建后 inode 改变，旧文件 watcher 不会自动跟随新文件。文件系统通知不能免除重新验证和恢复处理。

[fs.watchFile](https://nodejs.org/api/fs.html#availability) 使用 stat polling，不符合本次取消主动轮询的目标。上述 Node 限制用于说明监听语义；实施 Rust watcher 时仍须核对所选库与原生后端的具体契约。
