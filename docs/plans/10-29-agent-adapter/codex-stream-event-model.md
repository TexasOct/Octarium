# Codex App Server 信息流：事件语义、顺序与适配缺口

状态：**调研已完成，第一批信息流适配已实施。** §7.2 的缺口表及 §10 是实施前的调查记录；当前改动、验证和未覆盖范围见 §§11–15。没有修改用户 hooks 或凭据，也没有取得截图对应构建的 wire trace，不能用当前源码反推旧二进制的行为。

## 1. 结论

Codex 的助手消息不是执行日志。要呈现实际工作，需要同时消费 **item 生命周期、增量通知、hook、server request，以及 thread/turn 状态**，再以原生身份更新既有记录。把通知都追加成聊天消息，或者只从 assistant message 提取工具，都不正确。

最重要的边界：

1. **模型工具调用、执行活动、hook run、审批请求不是一一对应。** 一次命令可以有多个 hook；后续多次 `write_stdin` 可以操作同一个命令。
2. **`preToolUse` 不证明进程已经启动。** 原生执行器会先等待前置 hooks；明确阻止调用时，执行器不会进入工具 handler。普通 hook 失败/超时又不必然阻止工具。
3. **turn 完成不等于后台命令完成。** 已实际验证先 `turn/completed`、后命令输出和 `item/completed` 的情况；要更新原来的命令，不能重开旧 turn。
4. **公开 hook payload 没有结构化 tool/item 关联键。** `run.id` 的实现后缀不能当成稳定协议。没有关联字段时应明确“未关联”，不能按邻近位置猜。
5. **公开增量没有全局 sequence、独立 delta ID 或事件重放游标。** 可以保证本地接收顺序下的确定性投影；不能承诺断线后逐 delta exactly-once 重放。历史用于状态对账，不是完整通知回放。
6. 调研时的代码快照已经支持多项适配，但仍存在后台命令计时/断线状态、终端交互、单 streaming slot 切换和 live→final 思考结构等缺口。不是把几个 Unknown 隐藏掉就能解决。

## 2. 证据与适用版本

### 2.1 本次直接核对

- 本机 `/Users/texas/.local/bin/codex`：`codex-cli 0.165.0`。
- 本机生成默认 schema：`codex app-server generate-json-schema --out /tmp/octarium-codex-stream-schema-0.165.0`。
- 本机生成实验 schema：`codex app-server generate-json-schema --experimental --out /tmp/octarium-codex-stream-schema-0.165.0-experimental`。
- 上游源码固定到 [`rust-v0.165.0`](https://github.com/openai/codex/tree/rust-v0.165.0)，而不是随时变化的 main。
- 当前 Octarium transport → Codex Projection → Domain → Backend → transcript presentation 源码和现有测试。
- 隔离 `CODEX_HOME`、本地 scripted Responses provider 的 installed-native hook/后台命令测试；没有发送真实付费 prompt，也没有执行用户 home 下的 hook 配置。

默认 schema 有 **19 种 ThreadItem、85 种 server notification、10 种 server request**。这不表示有 19 或 85 种工具。实验 schema 的 notification 仍是 85，server request 为 11，新增 `currentTime/read`；后台 terminal 管理属于实验性 **client→server request**，不在这两个计数里。

部分带 experimental 标记的 notification 仍出现在默认导出中；因此不能仅凭导出文件存在就宣称所有服务端能力已协商可用。Octarium 当前启动会声明 experimental API capability，但没有实现后台 terminal 查询/管理。

### 2.2 一手入口

- [官方 App Server 文档](https://developers.openai.com/codex/app-server/)
- [固定版本 App Server README](https://github.com/openai/codex/blob/rust-v0.165.0/codex-rs/app-server/README.md)
- [方法注册 common.rs](https://github.com/openai/codex/blob/rust-v0.165.0/codex-rs/app-server-protocol/src/protocol/common.rs)
- [ThreadItem 定义](https://github.com/openai/codex/blob/rust-v0.165.0/codex-rs/app-server-protocol/src/protocol/v2/item.rs)
- [Hook 定义](https://github.com/openai/codex/blob/rust-v0.165.0/codex-rs/app-server-protocol/src/protocol/v2/hook.rs)
- [原生事件转换](https://github.com/openai/codex/blob/rust-v0.165.0/codex-rs/app-server/src/bespoke_event_handling.rs)
- [工具 dispatch](https://github.com/openai/codex/blob/rust-v0.165.0/codex-rs/core/src/tools/registry.rs)
- [PreToolUse 执行与失败策略](https://github.com/openai/codex/blob/rust-v0.165.0/codex-rs/hooks/src/events/pre_tool_use.rs)
- [unified-exec 进程管理](https://github.com/openai/codex/blob/rust-v0.165.0/codex-rs/core/src/unified_exec/process_manager.rs)

本次没有取得截图对应的脱敏 wire trace，也没有在真实桌面窗口复现。因此下文区分“代码事实/原生测试已验证”与“截图根因待确认”。

## 3. 到底有多少种“不在 message 里的操作”

### 3.1 应盘点公开协议形状，而不是固定工具名字总数

当前版本的 19 种 item 可按产品职责分成下列三组。分组是适配视角，不是 Codex 官方工具分类。

| 分组 | 原生 item | 应如何更新 |
| --- | --- | --- |
| 执行/动作记录，9 种 | `commandExecution` | 同一命令活动；命令、cwd、commandActions、processId、输出、状态、时长各自更新 |
| | `fileChange` | 同一编辑活动；执行日志追加，patch 快照替换，终态以完成 item 为准 |
| | `mcpToolCall` | 按 server + tool 展示；progress 不等于结果，结果/错误在完成 item |
| | `dynamicToolCall` | 按 namespace + tool 展示；观察活动不等于客户端已实现动态工具执行 |
| | `collabAgentToolCall` | 子代理操作/接收方状态；不伪造成 Octarium 自己启动的 subagent |
| | `webSearch` | 搜索活动；不得仅靠 assistant 文本判定搜索开始/完成 |
| | `imageView` | 看图活动；原生路径不是授权客户端任意读取文件 |
| | `sleep` | 等待活动；只有 id/durationMs，没有 status，不能虚构剩余时间或完成结果 |
| | `imageGeneration` | 图像生成活动；status 是 string，不是封闭 enum，未知值保留而不猜成功 |
| 内容/结果，6 种 | `userMessage`, `hookPrompt`, `agentMessage`, `functionCallOutput`, `plan`, `reasoning` | 保留各自身份；`functionCallOutput` 是输出，不因同名而补造调用；hookPrompt 是注入内容，不是 hook 运行回执 |
| 生命周期/协作观察，4 种 | `subAgentActivity`, `enteredReviewMode`, `exitedReviewMode`, `contextCompaction` | 更新对应协作/模式/压缩事实；不全部包装成 shell 或助手文本 |

MCP、动态工具、插件、模型工具配置和 feature flags 都能改变实际工具名/可用集合，所以**不存在可对所有会话承诺的固定“非 message 工具数”**。这里能够完整枚举的是该版本的协议 item 和消息类别，不是所有配置下的模型工具 catalog。

还有一些调用主要通过结构化通知或 server request 表现，例如 `update_plan` → `turn/plan/updated`、用户输入/权限请求 → server request、命令轮询 → 原命令的 terminalInteraction。这些不能通过数 message 或数 item 简单计算调用次数。

### 3.2 Hook 是另一套生命周期

公开 hook eventName 有 14 种：

`preModelRequest`, `postModelRequest`, `preToolUse`, `permissionRequest`, `postToolUse`, `preCompact`, `postCompact`, `sessionStart`, `sessionEnd`, `userPromptSubmit`, `subagentStart`, `subagentStop`, `stop`, `interrupt`。

它们不是 14 种工具。handler 可以是 command / mcpTool / prompt / agent；一个事件还可以匹配多个用户配置的 handler。

## 4. preToolUse 与命令的真实关系

### 4.1 原生执行顺序

固定版本 `core/src/tools/registry.rs:801-845` 的顺序是：

```text
解析/校验调用与环境
→ 构造适用的 PreToolUse payload
→ 发 hook/started，等待匹配 handlers，发 hook/completed
→ 若明确 block/deny：直接返回，不进入实际工具 handler
→ 若有合法参数改写：使用改写后的参数
→ 进入工具执行路径
```

`hooks/src/events/pre_tool_use.rs:193-309` 区分普通执行错误与明确阻止：超时、一般运行错误等可以是 failed 且 `should_block=false`；明确 deny/block 等路径会阻止调用。因此：

- hook Running：只能说正在执行钩子，不能说命令进程已经 Running。
- hook Failed：显示钩子失败及诊断；不能顺带把工具/turn 判失败。
- hook Blocked：阻止的是其原生策略所控制的调用；没有公开 tool join 时不把某个相邻工具强行结算为 blocked。
- `hook timed out after 10s` 是原生 hook 错误，不是 Octarium 的请求超时。用户这个 10s 的具体配置来源尚未调查，不应改 Octarium RPC timeout 冒充修复。

公开 `HookRunSummary` 有 run id、eventName、状态、来源、displayOrder、时间、entries，但没有 itemId/toolCallId/toolName。固定版本内部运行 ID 会包含 tool-use 字符串，并不构成稳定的公开关联契约。

### 4.2 exec_command 与 write_stdin 并非相同生命周期

- `exec_command` 的 hook payload 使用 Bash 身份和 `{command: ...}`；不是把模型参数 JSON 原封不动交给 hooks。源码：`core/src/tools/handlers/unified_exec/exec_command.rs:507-538`。
- `write_stdin` 的空轮询和非空输入都**不执行 PreToolUse**。源码：`core/src/tools/handlers/unified_exec/write_stdin.rs:141-146`。
- 原始 exec call ID 保存在进程记录里；后续 stdin 调用虽然有自己的模型调用 ID，但 terminalInteraction 关联的是原始 exec。源码：`core/src/unified_exec/process_manager.rs:1008-1013,1094-1144,1262-1269`。
- terminalInteraction 携带 `itemId/processId/stdin`；原生在收集输出、刷新状态后发出。空字符串可能是仍存活命令的轮询；非空是输入。**它不是“当前正在等待用户输入”的证明**。
- `write_stdin` 可以在观察到原命令最终结束时触发原命令的 PostToolUse；不是每轮 poll 都触发。终端输出的 posthook gate 在 `core/src/tools/context.rs:482-490`：有 live processId 或没有 hook_command 时，不提供 posthook response。
- 一个工具可以触发多个 hook handler。`hooks/src/events/common.rs:106-116` 的 handler-run ID 与工具调用身份不是同一层。

因此，一条 shell 的多次交互应更新原活动；hook 数、terminalInteraction 数、模型调用数和 shell 活动数不应强行相等。

## 5. 四种“顺序”必须分开

| 顺序 | 依据 | 正确用途 |
| --- | --- | --- |
| 本连接接收顺序 | stdio JSONL 被读取的次序；本地 observation/接收序号 | 确定性 reducer、诊断和回归；同一运行中不能被异步任务重新排序 |
| 活动展示顺序 | 首次观察该活动时分配的稳定位置 | start 占位，progress/completed 原位更新；不能按完成时间或当前 HashMap 顺序跳动 |
| 关联/因果关系 | thread/turn/item、原始 request ID、hook run ID、明确父子字段 | 并行、后台、新旧 turn 交错时精确更新；不是按文本/邻接猜对应关系 |
| 历史分页顺序 | 原生 turns/items API 的排序和 opaque cursor | 读取持久化状态、对账；不是恢复遗漏通知的 replay offset |

item 生命周期时间使用 `startedAtMs/completedAtMs`（毫秒），thread/turn 的部分时间字段使用秒；hook `displayOrder` 也不是全局事件序号。时间可以帮助展示和诊断，但不能代替身份或把同时间事件排成可靠因果链。

### 5.1 应明确维护的身份

- 运行所有权：本地 session + generation + native authority/thread。
- item：`(threadId, turnId, itemId)`。processId 是关联属性，不是 item 主键。
- hook：`(threadId, optional turnId, run.id)`。turnId 缺失时不借当前 turn 填充。
- server request：运行 generation + 原始 JSON request ID，保留 string/number 类型；`99 != "99"`。
- canonical entry：item 身份加投影索引。一个工具的 call/result 可以是两条 entry，但仍是一次执行活动。

### 5.2 保证范围

能保证：在已接收事件、明确身份和保留容量范围内，不串工具、不因 interleave 丢更新、不用旧事件影响新 generation、可重复运行得到相同投影。

不能宣称：未收到的事件也完整、hook 与工具总能精确关联、断线后逐 delta 无缝重放、parent turn 完成就代表进程结束。

公开 delta 没有独立 ID/offset；**不能按相同文本去重**，否则两次合法的相同 chunk 会丢失。生命周期快照可按明确身份和状态幂等处理；增量只在确认本地 batch/observation 重投时去重，不能为未知网络重放造规则。

## 6. 处理器收到消息时应怎样更新

以下是整体处理契约；第一批已实施的子集见 §11，不表示当前代码已全部做到。

| 收到的消息 | 更新目标与规则 |
| --- | --- |
| `turn/started` | 建立/确认 turn；不清除以前 turn 的后台命令 |
| `item/started` | exact item 建立占位/记录首次观察位置；同一身份相同快照幂等，冲突保留诊断；不能无条件重置终态 |
| agentMessage/reasoning/plan delta | 按 exact item 更新自己的 buffer；reasoning summaryIndex/contentIndex 分开；不要把当前可见 slot 当身份 |
| command outputDelta | 只追加该命令输出；保留累计量与截断标记；不要把最终 aggregatedOutput 再追加一遍 |
| terminalInteraction | 关联原命令，记录 processId 与输入/轮询事实；不新建 shell、不伪造输出、不据此宣称等待用户 |
| file outputDelta / patchUpdated | 执行文本追加、changes 快照替换；不能用旧 patch 冒充完成版本 |
| MCP progress | 更新该 MCP 活动的进展描述；不是完成结果，也不是 MCP server startup 状态 |
| `item/completed` | 最终 item 是内容/结果的权威快照；结算同一活动，保留首现位置；缺 start 可以接受可信终态但不能补造本地起始时间 |
| `turn/completed` | 结算 turn，不清空 item 账本；成功 turn 的未完成 command 继续观察；失败/中断不得补造 ToolEnd/成功结果 |
| `turn/plan/updated` | 更新结构化 checklist；不是 item Plan 文本，不自动把未完成步骤改 completed |
| `turn/diff/updated` | 更新 turn 汇总 diff；与单个 fileChange 的 patch 分开 |
| hook started/completed | exact run 原位更新；诊断与工具结果分离；不明关联保持独立行 |
| approval/input/elicitation request | 建立独立 pending request，并在协议明确时关联 item；回答、撤回、超时分别处理，不能当普通 notification |
| `serverRequest/resolved` | 撤销 exact request 的本地回答资格/对话框；不回第二个“拒绝”，不结算 turn |
| thread/status activeFlags | 独立显示等待审批/用户输入等工作状态；不直接把某个 shell 改成 waiting，除非已有明确关联 |
| `error` + willRetry | 记录错误；可重试错误不是终态；最终结果仍由所属生命周期决定 |
| worker exit/disconnect | 未完成活动变为失联/状态待确认等明确非成功状态；不能在 parent 已 settled 时永久保留“现场运行中” |
| unknown/future | 保留 bounded source 和简短诊断，不猜工具语义，不把大段 JSON 作为默认主叙事 |

审批还有一个例外：上游会为了审批/Guardian 先发 command item start，同一 start 与后面的真实执行路径去重。因此 `item/started(commandExecution)` 本身也不能证明 OS 进程已运行。能识别审批时优先呈现“等待批准”；否则不要把本地观察计时声称为原生 CPU/进程执行时长。

### 6.1 后台命令的必测序列

```text
turn A started
item X commandExecution started
turn A completed(completed)       # A 结算，X 未结算
turn B started
item X outputDelta               # 更新 A/X，不改 B 的 streaming owner
item X completed                 # 结算原活动，不重开 A、不清 B 的审批
turn B completed
```

既不能在 A 完成时把 X 判成功，也不能为了“看着还在工作”让整个 A 一直 Running。应能同时表达“本轮回答结束”与“后台命令仍未收到终态”。

### 6.2 断线与历史恢复

- `thread/read(includeTurns)` / `thread/turns/list` / `thread/items/list` 返回持久化历史；`itemsView: summary/notLoaded` 不能当完整 item 列表。
- 原生 `turn/completed` 可以只带最后一条 assistant message，itemsView 为 summary；不能拿它替换此前收集的全部 turn items。源码：`app-server/src/bespoke_event_handling.rs:1378-1405`。
- full 也只指可用的 persisted items，不是 notification log。notification-only hook 运行、进展、瞬时状态不一定能恢复。
- 当前 Octarium 明确拒绝 active-turn live rejoin；不能宣传无缝恢复正在执行的 turn。
- 实验 `thread/backgroundTerminals/list` 的行有 itemId/processId/command/cwd 和可选 OS 资源指标，但**没有 turnId、stdout、exitCode 或完成状态**。可用于明确匹配后的存活快照；不存在于列表不等于成功，也不能补造丢失回执。clean/terminate 是有副作用操作，不能作为普通自动探测。

## 7. 当前实现：已有能力与具体缺口

实际链路：`runtime/worker.rs::frame` → `Projection::notification` → `SessionEvent` → Domain reducer → Backend retained snapshot → client adoption → shared transcript presentation。Codex 原生语义应留在 adapter；Domain/Backend 维护中立不变量；UI 不应重新解析 raw JSON 猜状态。

### 7.1 已有能力，不应推倒重写

- 工具 start/progress/end 与 exact item 身份；commandActions 的 Read/Search/Execute 描述。
- hook 独立 observation、同 run 更新、容量限制、坏形状保留 Unknown。
- structured plan、usage、compaction 的部分中立投影。
- 成功 turn 后保留后台 command，并接受其晚到 output/completion。
- 审批 request 的原始 ID 类型、resolved 撤回和 generation fences。
- 工具终态验证，不把 unknown/missing status 偷换成成功。

### 7.2 实施前代码已确认的缺口（历史锚点）

| 优先级 | 当前行为与影响 | 当前源码锚点 |
| --- | --- | --- |
| P0 | `AgentSettled` 清除全部 running 本地工具计时，即使 Codex 仍保留后台 command；后续完成可能只剩原生 reported duration，没有连续本地观察计时 | `crates/backend/src/sessions/resource/routing.rs:557` |
| P0 | exit 只有在 parent 未 settled 时才中断 Running activities；已 settled 的后台 command 可能在连接退出后仍显示 Running | `crates/backend/src/sessions/resource/routing.rs:464-499` |
| P0 | 适配器 start 先发事件再查重复；重复未提交 start 报错。Domain ToolStart 替换记录，finish 没有统一 terminal guard；需要明确快照幂等与终态单调规则 | `crates/codex/src/protocol.rs:374-395`；`crates/domain/src/session/projection.rs:783,1081` |
| P1 | command `processId/source` 留 raw，没有 typed process/terminalInteraction；terminalInteraction 落 Unknown。不能准确表达交互/后台观察 | `crates/codex/src/tools.rs:34-42,327-393`；`crates/codex/src/protocol.rs:637-640` |
| P1 | 只将 9 种执行形状中的 7 种识别为工具；sleep/imageGeneration、subAgentActivity 和 review-mode items 没有专用适配，完成后走 opaque normalization | `crates/codex/src/tools.rs:34-42`；`crates/codex/src/protocol.rs:646-681` |
| P1 | thread/status、MCP startup、turn diff 只保留私有 control，不进入中立工作状态反馈；“不污染聊天”不等于“已有状态展示” | `crates/codex/src/protocol/notifications.rs:14-130` |
| P1 | 一个 streaming slot 在多个 native items 间切换；恢复候选在没有其他当前 owner 时用 tuple `.min()`，是字符串字典序，不是首次接收顺序 | `crates/codex/src/protocol.rs:433-454`；`crates/codex/src/protocol/streaming.rs:31-37` |
| P1 | live reasoning 合并成一块 Thinking，final 又按 summary/content 元素分多块；切换 MessageStart 建新 epoch；live→final correspondence 可能在同批 publication 中被清除，需端到端验证 row key/展开/滚动稳定 | `crates/codex/src/protocol/streaming.rs:11-28,132-151`；`crates/codex/src/protocol.rs:664-674`；`crates/backend/src/sessions/resource/routing.rs:194,280`；`crates/ui-message/src/presentation.rs:1256,1369` |
| P1 | 合法 hook 的 Source 默认关闭；Unknown Raw/Detail 却直接展开，坏形状/未来事件可能用大 JSON 占据主信息流 | `crates/ui-message/src/presentation.rs:107,1030-1057`；`crates/ui-message/src/information.rs:644`；`crates/ui-message/src/information/sections.rs:364` |
| P1 | warning 分支拼作 `guardian/warning`，实际 schema 是 `guardianWarning`，后者落 Unknown | `crates/codex/src/protocol.rs:313` |
| P1 | 无匹配 start 的工具进展会返回 Err 并结束 transport；文本 delta 同类情况却保留 Unknown。需区分 authority 冲突与可诊断缺口，避免用宽松猜测掩盖串线 | `crates/codex/src/protocol/notifications.rs:181-207`；`crates/codex/src/protocol/streaming.rs:54-69` |

Canonical live entries 当前按完成/commit 顺序 append，不是 start 顺序：`crates/codex/src/protocol.rs:154-173,432,494-495`。不能简单排序改掉 canonical history；应把执行活动的稳定展示位置与原生历史/entry 对应关系分别维护。

这些是源码行为，不等于截图每个症状的已证根因。截图里的 Running 也可能是真实后台进程、旧构建、缺回执或断线最后观察，需要对应 trace 区分。

## 8. server request 必须独立处理

默认 schema 的 10 种 server→client request：

| 类型 | 方法 | 当前 Octarium 行为 |
| --- | --- | --- |
| 审批 | `item/commandExecution/requestApproval`, `item/fileChange/requestApproval` | workspace-write 下的窄 Confirm；单 pending dialog，第二个不排队而取消；没有完整 itemId/process 关联/丰富审批能力 |
| 权限 | `item/permissions/requestApproval` | 返回空 permissions，不授予额外权限 |
| 用户输入 | `item/tool/requestUserInput` | 不支持，明确 JSON error；不能假称已展示问题 |
| MCP elicitation | `mcpServer/elicitation/request` | 明确 cancel |
| 动态工具执行 | `item/tool/call` | 明确 success:false；显示 dynamicToolCall 不代表已经执行该请求 |
| 认证/attestation | `account/chatgptAuthTokens/refresh`, `attestation/generate` | 不支持，明确 error；不能为适配信息流自行读取/刷新用户凭据 |
| 旧审批 | `applyPatchApproval`, `execCommandApproval` | 未走现代审批分支，明确 unsupported error |

代码：`crates/codex/src/runtime/worker.rs:711-803`。response 是我方向服务端发请求的回包，不能按 server request 处理。`turn/start` response 只表示接受，不表示工具或回答完成。

`serverRequest/resolved` 是 notification，不是新 request；exact ID 撤回已实现。任何输入/审批后续扩展都应保留其独立 ledger，不让旧 turn 完成清掉新 turn 的对话框。

## 9. 建议落地顺序与验收

### 第一批：先修身份、状态与计时，不做视觉掩盖

1. 给现有 activity/stream correspondence 补稳定 producer identity 与首次观察位置；复用已有 observation/generation 机制，必要时在 transport 入口补接收序号，不另造一套 raw 解析到 UI。
2. 明确 start 幂等、terminal 单调、进展不能 reopen、final 绝对替换；保留冲突诊断。稳定展示位置不能依赖 HashMap、itemId 字典序或完成顺序。
3. 修后台 command 的本地观察计时与断线状态；区分 reported execution duration / local observed elapsed / unknown，不能混入 hook 等待或 assistant response duration。
4. typed terminalInteraction + processId/source；审批 pending 与真实完成分开；修正 guardianWarning 名称。
5. 为每个问题先补能失败的最小回归，再改代码；保留目前已通过的 late command/approval/ownership 测试。

### 第二批：补公开协议覆盖与中立工作状态

- 逐项补 sleep、imageGeneration、subAgentActivity/review、thread activeFlags、turn diff；未知状态保持 unknown。
- requestUserInput/MCP elicitation 等是独立交互能力，不能只增加一张卡片而不处理 reply/resolution/deadline。
- 只有协商并验证实验后台 terminal 查询后才引入对账；查询结果不能替代完成证据。

### 第三批：改善信息密度与连续感

- 正常视图显示任务名称、目标、进展与结果；hook 诊断不挤占所有主叙事，Source/Unknown JSON 默认可折叠并可精确复制。
- 思考保留原生 item/part 身份，展示连续阶段；live→final 的 row key、展开状态和滚动锚点不随块拓扑变化丢失。
- 不为了“看起来工作”制造无事实依据的动画状态、调用成功或等待用户提示。
- 在真实 GPUI 窗口验收并行、后台、错误、长输出、窄宽度、折叠与键盘路径；协议测试不能替代视觉验收。

### 必须包含的回归矩阵

| 层次 | 最小场景 |
| --- | --- |
| Adapter | 多 item 交错；两种完成顺序；重复 start/completed；wrong owner；缺 start；未知 status；相同合法 delta 连续两次不被误去重 |
| Hooks | 单 run start/end/replay；多个 handlers；两个不同 run 同文案；timeout但工具继续；blocked但无工具 start；坏形状/未来字段 |
| 命令 | 空 poll/非空 stdin 不新增 shell；turn完成后的输出/成功/失败；新turn期间旧command完成；exit后不显示现场Running |
| Domain | exact invocation 参数不被不同调用覆盖；terminal不回退Running；ToolResult未知不画成功；parent settlement不结算后台 |
| Backend/client | MessageEnd→EntryAppended同批发布；stream owner切换不丢对应；generation fence；本地/原生/缺失/零时长；settled后的disconnect |
| History | summary/notLoaded不当full；full不是delta log；cursor重叠对账；通知型hook不可补造；active rejoin明确拒绝/能力门禁 |
| UI | 首现位置稳定；live/final disclosure、行数、滚动；Unknown Raw默认密度；折叠错误可见；Copy保留原文；后台状态/计时准确 |

建议以脱敏 wire 元数据做截图对照：方向、method、接收序号、ID类型/对应关系、status、字段名、长度、当前 build/native version。命令、prompt、路径、output、用户 home 和 credentials 默认不采集；确需正文时单独授权、脱敏。不要把原始用户对话直接写入长期仓库 fixture。

## 10. 调研阶段验证结果（实施前）

由主调研会话直接运行：

```sh
cargo nextest run -p octarium-codex --lib --locked --offline
# 58 passed, 0 skipped

cargo nextest run -p octarium-codex --test app_server --test backend_registration --locked --offline
# 29 passed, 5 skipped（默认忽略的 installed controls）

OCTARIUM_CODEX_PATH=/Users/texas/.local/bin/codex \
  cargo nextest run -p octarium-codex --test app_server --locked --offline \
  --run-ignored only \
  -E 'test(=installed_tools::installed_codex_hook_updates_and_late_command_receipts_reach_the_same_activity)'
# 1 passed, 31 skipped（本次 filter 没选中的测试）
```

共验证 **88 个不同测试通过**；其余 4 个默认 ignored installed controls 本次未执行。库和 fixture integration 测试没有调用真实模型；选中的 native control 使用本机 Codex、隔离 home、本地 provider，验证 hook Running→Failed 仍为同一 observation，command 在 turn settle 后仍能输出并完成到同一 activity。

调研阶段未做：真实 provider/用户 hook 的现场复现、桌面视觉验收、新生产代码修复、workspace 完整验证。以下另记实施批次，不能将调研阶段的 88 个测试当作改动后的结果。

## 11. 第一批适配实施

### 11.1 已实施范围

- **原生 item 身份与 start 幂等。** Codex adapter 保存有界的原始 start 快照及首现顺序；完全相同的 start 重投不会重新分配调用、清掉输出或重开已结束的 parent turn。冲突 start 明确拒绝；已提交 item 不被后续进度重新打开。原始快照与可变预览共同占用 active byte budget，完成与 turn 清理同步回收。没有按文本去重 delta。
- **稳定的 live→final 身份。** adapter 为每个投影输出提供中立、不透明的 `producer_message_id`。Backend 在同 generation、producer、role 和 tool 身份下复用 epoch；完成 handoff 只接受匹配 producer，canonical 对账还会锁定已学习的 source entry。UI 的有界 parked cache 只保存行/块键，不保留第二份 draft 内容；切回同一 item 或收到其完成回执时复用键，不让相同文字的不同 item 继承展开状态。legacy 无 producer 的路径保留原有兼容规则。
- **思考块拓扑。** live 与 final reasoning 都投影为同一个 Thinking 块；summary/content 各自索引仍由 adapter 累积，原始数组保留在来源数据。避免终态将一条预览突然拆成多条新身份的思考。
- **并行活动顺序。** Domain 为实际 ToolStart 分配会话内观察序号，重复的中立 ToolStart 仍代表新的 invocation。UI 仅在没有正文、opaque 或历史边界穿插的连续、可精确关联工具区间内按首现序号稳定排列；canonical history 和 call/result pairing 顺序不改写。没有承诺跨正文/未知事件重排。
- **后台计时与断线。** parent settlement 或另一轮 assistant 的 aborted MessageEnd 不再清掉仍有独立生命周期的工具计时。明确的 exact interruption、stop 或连接退出才撤销 running clock；已 settled parent 断线时也中断未完成活动，但不伪造成功回执。已完成工具及其时长不受影响。
- **终端交互。** `terminalInteraction` 按原命令 thread/turn/item 和已观察 process handle 更新 `TerminalObservation`。process handle、原生 origin、最后一次输入/显式空轮询是元数据，不是 stdout、原始 invocation 参数或新的 shell。sidecar 有大小/总量限制，最终 canonical call/result 保留本次观察；public/saved history 不能注入 live-only terminal sidecar。typed detail 原位替换，结果没有该信息时清除旧 detail，不无限追加。
- **补充覆盖与密度。** `imageGeneration` 仅承认固定版本已核对的 `in_progress/completed/failed`，未知 status 不猜成功；fileId/savedPath 只保留证据，不隐式读取或下载。修正 `guardianWarning` 方法名。opaque Raw 复用既有 disclosure，默认收起且保留精确原文与 Copy；普通助手正文及明确的错误状态不被隐藏。

主要改动入口：`crates/codex/src/protocol.rs`、`crates/codex/src/protocol/terminal.rs`、`crates/codex/src/tools.rs`、`crates/domain/src/session/{message,provenance,activity,projection,tool}.rs`、`crates/backend/src/sessions/resource/{provenance,routing}.rs`、`crates/ui-message/src/presentation.rs`。

### 11.2 当前仍未覆盖

- `sleep` 保留 opaque：其 durationMs 是请求时长，且固定版本的 completed item 可先于错误返回；现有中立 activity 不能诚实表达“观察结束但结果未知”，因此不伪造成功或 elapsed duration。
- thread activeFlags、MCP startup、turn diff 的中立工作状态展示；subAgentActivity/review mode 的专用呈现；丰富审批/item 关联、requestUserInput/MCP elicitation 的完整交互仍未实现。
- 不支持 active-turn live rejoin；没有引入实验 background terminal 查询或断线 delta 重放承诺。
- 未取得用户截图的现场 trace；未改用户 hook timeout；未替换安装的应用、未进行真实 provider 或 GPUI 桌面视觉验收。

### 11.3 实施验证

本批直接运行并通过 **459 个不同测试**（不重复计算多次重跑）：

| 范围 | 结果 |
| --- | --- |
| Codex、Domain、UI-message 库 | 216 passed（65 + 58 + 93） |
| Backend `sessions::resource` | 76 passed；其余测试由 filter 排除 |
| Codex `app_server` + `backend_registration` | 29 passed，5 ignored |
| 本机 installed hook/后台 command control | 1 passed；隔离 CODEX_HOME + 本地 scripted provider |
| Pi `domain_projection` | 54 passed |
| UI-framework `ui_architecture` + agent-protocol `architecture` | 28 passed |
| UI-sessions stream projection/adapters/typed read | 55 passed |

静态检查通过：

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings
git diff --check
```

对本批 adapter/backend/domain/UI 关键改动文件主动查询 LSP，没有报告诊断。新增回归包括：重复 start 不重置进展/后台 parent、首现而非字典序恢复流、active 快照容量拒绝、terminal 身份/大小/handle 绑定、空 poll 和非空输入、后台 settle/断线计时、producer/epoch 冲突、canonical source fence、反向完成时的工具顺序、stream-only eviction 的派生 key/内容缓存上限、终端 detail 替换及 Raw disclosure。

**全工作区没有全绿：**

- README 的串行 `cargo test --workspace --all-targets --locked --offline --no-fail-fast -- --test-threads=1` 尝试在 120 秒预算后停止，最后停在 `backend::tests::preparation_admission::distant_deadline_is_clamped_to_new_backend_budget_and_probe_is_not_tight_spin`；更早一次 300 秒工具超时未形成完整报告。不能宣称所有 target 已执行完成。
- 全 workspace nextest 无法枚举 `octarium-component::native_single_line_input` 的自定义 harness：其输出不符合 nextest 的 `: test` / `: benchmark` 列表格式。改用 `--lib` 后开始了 2667 个测试，但 140 秒预算后仍未完成；期间失败的是 `consuming_finalize_persists_a_write_near_the_deadline`、`navigator_native_rename_preserves_new_session_tabs_before_and_after_snapshot_flush`、`production_agent_keys_keep_provider_run_node_namespaces_and_reject_foreign_owner`。这些 owner 不在本批修复范围，没有据此修改无关业务。
- Pi `architecture::process_and_command_owners_have_no_compatibility_forwarders` 失败于 `assertion failed: !root.join("src/runtime.rs").exists()`；Pi `domain_projection` 的 54 项全部通过。没有删除现有 runtime 文件去迎合该架构断言。
- 两个 UI consumer crate 的全库尝试也超出 70 秒预算；改为受影响的 stream 相关 55 项并通过。不把未完成运行计入 passed。

以上是当前工作树实测结果；没有干净基线对照，因此不将所有外部失败武断归为既有问题。未完成真实桌面窗口验收或截图现场复现，协议/投影测试不能替代它们。

## 12. 全信息流的观察顺序适配

本批修复“工具总排在正文/思考尾部”的问题。第 11 节仅描述上一批的工具区间排序；本节扩展为正文、思考、工具和辅助观察共用的展示位置。**canonical history 仍保持源端的完成/历史顺序，展示排序不改写来源。**

### 12.1 实现与边界

- **Domain 记录首次观察位置。** message、稀疏 block、实际 ToolStart 和 timeline observation 使用会话本地递增序号；snapshot 携带这些位置。它不是 app-server 全局事件序号、时间戳或断线 replay cursor。冷历史没有观察位置时不补造顺序。
- **切换中的预览不再丢失。** 精确 producer/role/tool 身份下保存并恢复稀疏 draft；metadata-only start 不清掉已有内容。完成 suspended item 不会清掉另一个活动预览；完成、canonical enrichment 和 snapshot 对账保留原位置及兼容行键。保留预览有 128 条、8 MiB 内容上限，驱逐不伪造完成。
- **UI 按内容观察位置合并。** 原有工具配对完成后，再合并 thinking、commentary、工具和 timeline 观察；不再把活动工具统一追加到末尾。原始输入与输出仍独立，稀疏 tool result 仍只有一条结果行。排序输入参与缓存失效，普通 delta 不无条件重建整个历史。
- **退休与重连。** 已确认的 host exit、stop、runtime 替换关闭保留 draft 并标记 Interrupted；保留可检查的部分来源，但不允许新 host 将其当作仍在工作的预览恢复。没有扩大为 active-turn rejoin 支持。
- **hook 是辅助观察。** `preToolUse` 不代表实际工具已启动，不参与工具或操作组计数，也不决定工具成败；Failed/Blocked 等来源状态及详情仍保留。hook retention 淘汰旧行后新增的 live omission notice 也取得独立观察位置。没有按 hook 名称、相邻位置或 run ID 后缀配对工具。

主要入口：`crates/domain/src/session/projection/order.rs`、`crates/domain/src/session/hook.rs`、`crates/ui-message/src/presentation/order.rs`、`crates/ui-message/src/input.rs`；Backend 在原有 snapshot 发布和 runtime retirement 边界传递/关闭这些观察。

### 12.2 回归与验证

新增回归覆盖：正文前后夹工具；thinking→tool→commentary 的反向完成；稀疏 source slot 和 metadata-only resume；完成 enrichment 不换键；冷历史不编造观察顺序；退休预览不可重开；hook 不是工具或操作计数；retention 删除/插入等长时的位置保留。另有 **SessionResource→生产 SessionSnapshot projector→TranscriptRead→Presentation** 的实际消费链路测试，验证工具仍处于思考和正文中间且 live/final 行键稳定。

最终运行共 **412 个不同测试通过**，与第 11 节历史验证分开计数：

| 范围 | 结果 |
| --- | --- |
| Domain 库 | 61 passed |
| UI-message 库 | 99 passed |
| Backend `sessions::resource` | 76 passed；865 项由 filter 排除 |
| Codex 库 | 65 passed |
| Pi `domain_projection` | 54 passed |
| UI-sessions stream projection/adapters/typed read/hook | 57 passed；507 项由 filter 排除 |

最终 `cargo fmt --all -- --check`、`cargo check --workspace --all-targets --locked --offline`、`cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings`、`git diff --check` 全部通过。受影响关键路径主动 LSP 查询没有报告诊断；编译和测试是最终判据。

完整工作区的 README 串行测试尝试在 150 秒预算到达后主动终止，最后停于 Backend `child_steering_dispatches_exact_target_without_parent_draft_or_conversation_changes`；此前没有断言失败，但不能视为完整工作区通过。详见本地 `/tmp/codex-chronology-workspace-tests.log`。

未进行真实 provider/用户 hook 的现场复现，未替换安装的 `.app`，未进行运行中 GPUI 窗口的视觉与滚动验收。不能把投影测试的通过称为已完成用户截图的现场验收。

## 13. `preToolUse` 在 agent crate 内闭环

用户复测指出第 12 节仅将 hook 排除出工具计数，仍留下多条 Running 行；本批明确修正为 **不进入 stream**，而非调整 UI 样式或计数。

- `crates/codex/src/protocol/hooks.rs` 在 typed decode、method/status 校验、重复/冲突判断和 Unknown fallback 之前消费 exact `run.eventName == "preToolUse"`。外线程检查仍在更外层生效，不因过滤而放宽来源所有权。
- 不发送 `HookObserved`、hook retention 或 Raw/Unknown 消息；Running/Completed/Failed/Blocked/Stopped，以及 malformed/future/conflicting payload 均不会换个形态进入 stream。adapter history 也不包含这些观察，不因内部数量上限产生可见的 omission notice。
- exact method/params 原始 envelope 仅留在 Codex crate 的独立有界内存 FIFO：128 条、512 KiB 合计、64 KiB 单条；淘汰/超限计数也只在内部。不写日志文件、不提供新的外层诊断 API、不读取或改写用户 hook 配置。
- 本批**没有**给 agent-protocol、Domain、Backend、UI 添加 visibility 字段、native event 名称判断或过滤分支。实际工具、其他 hook、审批和 `hookPrompt` 内容语义不变。

验证：先增加回归，确认旧实现将 Running hook 发送为 `HookRetentionUpdated + HookObserved` 而失败；修复后 Codex 全包 **98 passed，5 ignored**。再单独执行隔离本地 provider 的 installed hook/后台 command control：**1 passed**，原生超时 hook 不外泄，命令仍在 turn settle 后正确输出和完成。静态检查、全工作区编译、Clippy、`git diff --check` 和 Desktop debug 构建全部通过。共 99 个不同测试通过，不重复计入重跑。

README 全工作区串行测试另行尝试，在 120 秒预算到达后终止，最后位于 Backend `first_prompt_actual_prepare_cancel_retires_held_reads_and_started_workers`；此前没有断言失败，但没有完整通过结论。输出位于本地 `/tmp/codex-internal-hook-workspace-tests.log`。

新的可执行文件为 `target/debug/octarium-ui`；没有替换安装的 `.app`，没有杀掉用户正在运行的实例，也没有完成现场窗口验收。旧进程已经发布的 hook 行不会由源码修改追溯删除，需要使用新 binary 重启后重新观察。

## 14. 内部 hook 扩展、跨 turn 命令回执与通用 ANSI 显示

用户再次提供 `userPromptSubmit`、`stop` hook 超时和 command 长时间 Running 的截图，并要求两个独立 agent 分别处置。两条实现 lane 从当前工作区的同一份 SHA-256 source snapshot 隔离运行：Codex 只修改 `crates/codex/**`；ANSI 只修改 `crates/ui-text/**`、`crates/ui-message/**`。主会话审查、要求修复两项终端归属竞态，再逐文件校验 baseline 后合并；原有 dirty index 没有改动。没有新依赖或 native 字段泄漏到中立层。

### 14.1 Codex crate 内闭环

第 13 节的内部消费规则扩展为 exact `preToolUse`、`userPromptSubmit`、`stop`。三者均在 typed decode、status/conflict 和 Unknown fallback 之前进入原有有界 FIFO，且不进入公开 hook history。包括 malformed、future status、失败、阻塞和重复消息；不会改成 Raw 行。其他事件名不按子串过滤，`hookPrompt` 的实际注入内容也不因此隐藏。

`run.handlerType == "command"` 表示 hook 的执行实现，不是 `commandExecution` item；不能把它计成 shell，也不能隐藏真正的命令。识别逻辑没有放进 agent-protocol、Domain、Backend 或 UI。

### 14.2 原命令的成功/失败回执

既有 `tools.rs` 已支持 `completed`、`failed`、`declined` 及非零 exit code 的终态映射。此次确认的适配缺口是 **跨 turn 的 terminalInteraction 身份**：Codex 0.165.0 的 `write_stdin` 使用轮询 turnId，但 itemId/processId 指向原命令；随后输出和完成仍属于原 turn。原来仅查 incoming turn/item，会拒绝合法交互。

现在先在已接收的 active/canonical command 中按 exact item/process 找唯一 owner，再更新原活动。没有已绑定 process 时，才允许 exact incoming owner 建立首个 handle；多个候选一律拒绝且不改变状态或预算。stdin 不变成新调用、不追加为命令输出，不改原始 invocation args，也不结算当前轮询 turn。

完成可早于最后一次输入通知。若 native completion 不含 processId，adapter 将已承认的原 process binding 保留为私有 record sibling `octariumObservedCommandProcess`，不改写 native item；它受原有 8 MiB/4,096-entry history 预算约束，拒绝容量时保留原 active owner。public history hydration 删除该私有证据，不能伪造绑定。已完成命令的合法晚到交互是 no-op，不重开 Running；active 与 committed 的重复 item/process 同样参与歧义拒绝。

回归覆盖 completed→Succeeded、failed/非零 exit→Failed、declined→Cancelled，live 和 saved history 一致；还覆盖无 process 完成先于首次跨 turn stdin、exact incoming key 不能绕过歧义、容量原子性与伪造历史剥离。没有从 stderr、hook 超时或 turn 完成推断命令终态。截图里未取得 native completion 的命令，仍不能宣称已经结束。

### 14.3 通用显示层 ANSI 投影

`crates/ui-text/src/ansi.rs` 将真实 ESC/C1 控制序列投影为 visible UTF-8 和 foreground/dim spans，供 retained plain/code 与 Markdown 入口共用；`ui-message` 的摘要在空白折叠、60 字截断前使用同一 visible-text 处理。原始 Domain/prepared source 不变，不增加 Codex 专用颜色分支。

支持 reset/default、标准/亮色前景、dim/normal、分号形式 256 色和 RGB。OSC（含超链接和剪贴板）、DCS 等控制串及 cursor 操作只消费、不执行。字面 `[31m`、文本 `\\x1b`、ANSI-free Markdown/JSON 不当作转义。每个 source revision 从默认样式解析并缓存；theme 变化只更新颜色，行间不继承状态。

几何与拖选 Copy 使用 visible UTF-8；SelectAll 和显式 Source Copy 保留原始字节。带 ANSI 的 Markdown 当前使用安全 literal styled leaf，不宣称支持 Markdown+ANSI 混合 span 排版；背景、粗体、下划线、反色、冒号 SGR、终端覆盖和外部动作不在本批范围。颜色是 payload 数据，部分配色在具体主题下的对比度尚未做 native 验收。

### 14.4 主工作区验证

- 三个包组合 nextest：**385 run，384 passed，1 failed，5 skipped**。Codex 单包最终 **107 passed、5 skipped**；另选原生隔离 hook/后台 command control **1 passed**，没有访问真实 provider 或改用户 hook。
- 唯一组合失败仍是已记录的 `markdown::tests::table_copy::table_range_copy_is_only_selected_text_but_select_all_keeps_source`：`crates/ui-text/src/markdown/tests/table_copy.rs:94`，left `"ther"`，right `"ther\\nalp"`。原 assertion/file 未改，没有弱化验收，也没有在本任务修表格选择。
- `cargo ck/ckt` 受影响包、全工作区 fmt/check、全 features Clippy `-D warnings` 通过；主会话修了两处纯 lint 写法并重跑 Codex 全包。主动 LSP 没有报告 changed-path errors。
- README 全工作区串行测试在 150 秒预算到达后终止，最后在 Backend `logged_original_compaction_error_timeout_and_retirement_are_once_not_prompt_or_query`，此前没有断言失败；**不能视为完整工作区通过**。日志：本地 `/tmp/octarium-main-workspace-tests.log`。

组合与静态检查日志在本地 `/tmp/octarium-main-{combined-tests,workspace-check,workspace-clippy}.log`。Desktop debug 构建通过，新 binary 为 `target/debug/octarium-ui`（本地构建时间 2026-11-02 00:02）；没有替换安装 `.app` 或终止运行实例。实际 compositor/系统剪贴板、用户截图对应事件 trace 和安装 `.app` 现场验收仍未完成；已发布到旧进程的 Raw/hook 行不会被本次修改追溯删除。

## 15. ANSI 明暗主题可读性

用户截图中的深红色 `ERROR` 在暗色表面上对比度不足。修正位于通用 `crates/ui-text/src/ansi/contrast.rs`，不改变 Codex adapter、中立消息或原始 SGR 数据。绘制前读取当前 MaterialTokens 的 pane、sidebar、nested、chrome、question、outer-canvas 六种不透明 payload 表面，对标准/亮色、256 色、RGB 和 dim 前景统一进行可读性校正。

- 正常字号采用 4.5:1 对比度下限，内部阈值 4.51 留出 f32 转换余量。已经清晰的颜色保持不变；不清晰时选择到黑/白端点的较小 RGB 混合量，并仅在必要时提高 dim opacity。颜色仍来自 payload，不改成语义错误/成功 token。
- cache 的颜色键同时包含 inherited foreground 和六种表面；只切换主题或背景会重算颜色，不重新解析 source，不改变 visible UTF-8、selection geometry 或 Source Copy。布局复用时同时更新 indexed 与 selection-fallback 的 colored payload。
- 自定义主题如果包含互相冲突、没有共同可读前景的明暗表面，选择较好的黑/白端点，不承诺该自定义组合达到统一下限。

验证：13 项 ANSI 相关测试通过。包含全部 256 色、dim/default/RGB、8 个产品主题预设 × 2 种 appearance × 6 种表面的独立对比度计算，以及同一个 mounted leaf 从暗色切到亮色的真实绘制路径、拖选和 Source Copy。`octarium-ui-text` 全包 **180 run、179 passed、1 failed**，唯一失败仍是未改动的表格跨行 Copy 断言（`table_copy.rs:94`，left `"ther"`，right `"ther\\nalp"`）。

本轮 scoped check/Clippy 与 workspace check 通过，Desktop debug 重新构建通过。共享工作区另有并行计时修改：组合回归曾出现 3 个 Running/Frozen timer 断言失败；workspace fmt 检查在未由本任务修改的 `crates/ui-message/src/tool_time.rs` 报告差异，workspace Clippy 在 `crates/ui-message/src/presentation/tests/source_duration.rs:159` 报告 `unused_mut`。未回退或代改这些修改，也不据此宣称完整工作区通过。README 串行 workspace test 在 120 秒预算后终止于 Backend idle test，不能视为通过。日志为本地 `/tmp/octarium-ansi-contrast-*.log`。

自动化绘制/对比度检查不等于用户设备的 native compositor 截图验收；没有替换安装 `.app` 或结束用户进程。

## 附录 A：85 种默认 server notification 完整分类

这是接收路由清单，不是建议把 85 种都放进聊天。全局账户、文件系统、realtime、standalone process 必须进各自 owner。

| 类别 | 数量 | 方法 |
| --- | ---: | --- |
| Thread 状态/元信息 | 20 | `thread/started`, `thread/status/changed`, `thread/readState/changed`, `thread/archived`, `thread/deleted`, `thread/unarchived`, `thread/closed`, `thread/reverted`, `thread/name/updated`, `thread/attachment/updated`, `thread/goal/updated`, `thread/goal/cleared`, `thread/prediction/updated`, `thread/queue/changed`, `thread/project/updated`, `thread/environment/connected`, `thread/environment/disconnected`, `thread/settings/updated`, `thread/tokenUsage/updated`, `thread/compacted` |
| Turn / hook / item 生命周期 | 8 | `turn/started`, `turn/completed`, `turn/diff/updated`, `turn/plan/updated`, `hook/started`, `hook/completed`, `item/started`, `item/completed` |
| 自动审批观察/请求撤回 | 4 | `item/autoApprovalReview/started`, `item/autoApprovalReview/completed`, `autoApprovalReview/strictReviewRequired`, `serverRequest/resolved` |
| 助手/plan/reasoning 增量 | 5 | `item/agentMessage/delta`, `item/plan/delta`, `item/reasoning/summaryTextDelta`, `item/reasoning/summaryPartAdded`, `item/reasoning/textDelta` |
| Turn 内工具进展 | 5 | `item/commandExecution/outputDelta`, `item/commandExecution/terminalInteraction`, `item/fileChange/outputDelta`, `item/fileChange/patchUpdated`, `item/mcpToolCall/progress` |
| 独立 command/process API | 3 | `command/exec/outputDelta`, `process/outputDelta`, `process/exited` |
| Realtime | 11 | `thread/realtime/started`, `thread/realtime/itemAdded`, `thread/realtime/item/started`, `thread/realtime/item/transcript/delta`, `thread/realtime/item/completed`, `thread/realtime/transcript/delta`, `thread/realtime/transcript/done`, `thread/realtime/outputAudio/delta`, `thread/realtime/sdp`, `thread/realtime/error`, `thread/realtime/closed` |
| MCP server | 3 | `mcpServer/oauthLogin/completed`, `mcpServer/startupStatus/updated`, `mcpServer/event/stream/notification` |
| 账户 | 4 | `account/updated`, `account/gatewayOAuth/changed`, `account/rateLimits/updated`, `account/login/completed` |
| 配置/发现/文件系统/集成 | 9 | `skills/changed`, `project/changed`, `app/list/updated`, `remoteControl/status/changed`, `externalAgentConfig/import/progress`, `externalAgentConfig/import/completed`, `fs/changed`, `fuzzyFileSearch/sessionUpdated`, `fuzzyFileSearch/sessionCompleted` |
| 模型/provider/审核 | 6 | `model/rerouted`, `model/verification`, `model/safetyBuffering/updated`, `modelProvider/authRecoveryStarted`, `modelProvider/authRecoveryCompleted`, `turn/moderationMetadata` |
| 错误/警告/平台 | 7 | `error`, `warning`, `guardianWarning`, `deprecationNotice`, `configWarning`, `windows/worldWritableWarning`, `windowsSandbox/setupCompleted` |
| 合计 | **85** | |

注意：

- `thread/compacted` 已 deprecated，优先使用有 item 身份的 contextCompaction。
- `item/fileChange/outputDelta` 是 deprecated legacy 执行输出，不等于 patch 快照。
- `command/exec/outputDelta` 和 `process/outputDelta` 使用各自 process 身份、base64 stdout/stderr；不是 turn 内 item 的普通 string outputDelta。
- `functionCallOutput` 是 item type；本版本没有 `item/functionCall/outputDelta` 通知。
- 源码另有两个 internal-only rawResponse 通知，不在本机导出的 85 项中；不要依赖 internal raw stream 作为稳定 UI 契约。

## 相关仓库资料

- [Codex crate](../../../crates/codex/README.md)
- [Hook 观察与历史调查](hook-observations.md)
- [启动、请求与后台命令历史调查](codex-startup-and-server-requests.md)
- [既有验证记录](codex-verification.md)
- [中立 agent 流设计](../../../docs/plans/10-29-agent-adapter/design.md#design-agent-neutral-flow)
