# `entry_appended` 相关 session 记录统计

本轮仅统计，不实现适配、不改变可见性、不修改生产代码。用户先提出适配，随后明确改为“先不适配，先统计”。

## 1. 结论与证据边界

1. **实时事件入口存在整体缺口。** 当前 `KnownEventWire` 没有 `entry_appended` 分支；收到这种事件会保留外层 raw 并进入 live Unknown，不调用历史 entry decoder。
2. **历史读取不是全部未适配。** `custom_message`、`custom`、compaction、session info 等已有历史分支，但“历史能读”不等于“实时追加能解包”，通用 custom 消息呈现也不等于结构化子代理语义适配。
3. **近期类型与现有专门适配类型不同。** 近期顶层样本有 778 条 custom message，8 种 customType；当前专门活动适配仅识别的 `subagent-notification` 和 `background-task-notification` 在这个近期样本里均为 0。不能仅据类型名称认定新旧 schema 等价。
4. **隐藏状态不等于丢消息。** 778 条中 `display:true` 445 条、`display:false` 333 条；另外还有 280 条 `custom` 状态记录。后者不是 280 条理应显示的普通消息。
5. **独立的历史未知类型是 `context_edit`。** 近期顶层 75 条，嵌套本项目 session 9 条；当前历史读取走 Unknown。只能报告观测结构与目标，不能把 `replacement:null` 直接解释为界面删除指令。
6. **本地 session 存储不构成 RPC 事件日志。** 本次扫描的结构化事件位置没有找到原始 `entry_appended` envelope，因此下面都是保存的 entry 出现次数，不是实际 RPC 发出次数，也不能推断事件和 entry 一一对应。

## 2. 快照与范围

- 冻结时刻：**2026-10-27T12:39:44.509874Z**。
- 近期窗口：**2026-10-20T00:00:00Z 至冻结时刻，含边界**，按每条 entry 的 timestamp 过滤，不按文件名日期筛选。因此包含窗口前创建但窗口内仍活动的文件。
- 全量是本次纳入文件的全部有效对象记录，不代表其他项目、其他 worktree 或所有 Agent 的全量。
- 顶层来源：`~/.pi/agent/sessions/--Users-texas-Workspace-octarium-ui--/*.jsonl`。
- 嵌套来源：同目录下递归 JSONL，仅纳入 `type=session` 文件头且 `cwd` 精确等于本项目路径的文件。
- Crew 来源：仓库 `.crew/artifacts/team_*/sessions/**/*.jsonl`，单独成层；不把同源 transcripts 加为另一份 session。
- “顶层”是存储位置分类，不据此保证每个文件都是用户主会话。嵌套层也不凭路径推断每个文件的代理角色。
- 当前这条统计会话通过精确 user request 定位；整个根会话及经 `parentSession` 指向它的子树均排除，避免统计过程自污染。父引用支持完整路径、session ID 或文件名匹配，文件名匹配是额外兼容规则。没有使用正文相似度去重。

### 文件分类

| 层 | 枚举文件 | 纳入 | 排除 |
| --- | ---: | ---: | --- |
| 项目顶层 | 661 | 660 | 当前研究根 1 |
| 项目嵌套 | 857 | 361 | 当前研究子树 11；非 session 工件 342；不同 cwd 143 |
| Crew sessions | 42 | 42 | 0 |
| **合计** | **1,560** | **1,063** | **497** |

不同 cwd 的 143 个嵌套文件中，39 个属于 sibling worktree，104 个属于其他 cwd；本次不混入这些来源。342 个非 session 工件中，298 个文件头有 transcript `recordType=message`，44 个没有 session header/type，全部不当作持久化 session。

### 记录范围

| 层 | 全量文件 | 全量记录 | 近期有记录文件 | 近期记录 |
| --- | ---: | ---: | ---: | ---: |
| 顶层 | 660 | 147,416 | 70 | 20,232 |
| 嵌套本项目 | 361 | 51,830 | 126 | 10,212 |
| Crew | 42 | 2,345 | 42 | 2,345 |
| **物理出现合计** | **1,063** | **201,591** | **238** | **32,789** |

这些是物理文件/记录出现次数，不是去重后的对话、任务或独立事件数。未发现完全相同的整文件副本；有 11 组重复 session header ID 且文件内容不同，不能按 header ID 合并。按规范化 JSON 对象指纹发现 29 次重复记录出现，其中 28 次跨顶层/嵌套；另有 5 个 entry ID 对应不同对象值。统计保留来源分层和原始出现次数，不静默删记录。

固定读取每个文件枚举时的字节前缀，并记录 SHA-256。未发现损坏 JSON 行、短读或读取期间增长；补充统计逐文件复核同一前缀的 SHA-256。UTF-8 字节长度为保存行的长度，不代表可见正文长度或原始 RPC envelope 大小。

## 3. 近期 entry 类型

| type | 顶层 | 嵌套本项目 | Crew | 当前历史路径 |
| --- | ---: | ---: | ---: | --- |
| `message` | 18,805 | 9,609 | 2,141 | 规范化 message |
| `custom_message` | 778 | 7 | 34 | 通用 custom message；按 display 及已有活动适配规则处理 |
| `custom` | 280 | 13 | 0 | CustomState，隐藏保留原始记录 |
| `context_edit` | 75 | 9 | 0 | **Unknown entry** |
| `compaction` | 49 | 9 | 0 | CompactionSummary message |
| `session_info` | 36 | 187 | 44 | 隐藏，合法 name 更新 session 名称 |
| `model_change` | 71 | 126 | 42 | 状态更新与 marker |
| `thinking_level_change` | 70 | 126 | 42 | 状态更新与 marker |
| `session` | 68 | 126 | 42 | SessionHeader，隐藏 |
| **合计** | **20,232** | **10,212** | **2,345** | |

本次纳入文件的全量记录也没有 `branch_summary`、`usage`、`label` entry；代码有相应历史分支，但不能据此声明本项目真实样本已覆盖它们。message 的近期顶层 role 为 assistant 7,698、toolResult 10,499、user 505、system 103；未发现新的 message role。

## 4. 近期顶层 `custom_message`

以下“显示/隐藏”仅指保存值 `display:true/false`，不等于已做实际原生窗口逐条验收。8 种类型均没有当前 `adapt_custom_message` 的专门分支；历史路径仍有通用承接，不应概括为全部丢弃。

| customType | 记录 | 文件 | display true | display false | 观测结构，不解释协议语义 |
| --- | ---: | ---: | ---: | ---: | --- |
| `subagent-notify` | 231 | 10 | 31 | 200 | string content；`details.runs[]` |
| `subagent-incremental-child-notify` | 161 | 8 | 30 | 131 | string content；details 含 `childKey/outcome` |
| `jev-agents` | 158 | 1 | 158 | 0 | string content，无 details |
| `subagent_supervisor_request` | 118 | 10 | 118 | 0 | string content；request/run/child 身份及 expectsReply |
| `subagent_control_notice` | 85 | 6 | 85 | 0 | string content；details 中有结构化 event |
| `pi-crew-subagent-notification` | 18 | 15 | 18 | 0 | string content，无 details |
| `subagent_steering_notice` | 5 | 4 | 5 | 0 | string content；run/request/session 身份及 state |
| `subagent-compaction-resume` | 2 | 1 | 0 | 2 | string content，无 details |
| **合计** | **778** | 不相加去重 | **445** | **333** | display 全部为布尔值 |

### 关键 details 字段

- **`subagent-notify`**：231 个 `runs` 元素；每个都有 `agent/status/runId`。230 个有 `asyncDir/durationMs`；177 个有 `sessionLabel/sessionValue`；51 个有 `workflowReceiptPath/childOutputs`，52 个有 `workflowRunId`，50 个有 `childRuns`。还有少量 `handoffPath/source/resumeNotice`。字段存在不是打开路径或执行控制的授权。
- **增量通知**：161 条都有 `childKey/outcome`；outcome 观测为 completed 131、failed 30。不能把通知条数当成不同子任务数，也不据此改动组汇总状态。
- **supervisor request**：118 条都有 `agent/childIndex/childTarget/expectsReply/id/reason/replyHint/requestBody/requestId/runId`；保存值中 expectsReply 均为 true、reason 均为 need_decision。没有据此添加可点击回复控件。
- **control notice**：85 条都有 `asyncDir/childIntercomTarget/event/noticeText/source`。event 都包含 `type/to/ts/runId/agent/index/message/reason/taskPreview`；55 条额外包含 turns/tokens/toolCount/currentTool/currentToolDurationMs，51 条有 toolCallId，40 条有 workflowKey，18 条有 hasCommandController。这里只统计字段类型与出现次数，不导出正文、命令或实际路径。
- **steering notice**：5 条 details 都包含 `asyncDir/currentSessionId/message/noticeText/requestId/runId/source/state/ts/type`。

### 其他来源

- 嵌套本项目近期：`subagent_supervisor_request` **6** 条、`pi-crew-subagent-notification` **1** 条，均 display true。
- Crew 近期：`crew-steer` **34** 条，分布在 **21** 文件，均 display false，string content 且无 details。
- 不把跨层通知、子会话正文、transcript 副本混为新增操作。

## 5. 近期 `custom` 状态记录

| customType | 顶层记录 | 顶层文件 | 嵌套记录 | 观测 data |
| --- | ---: | ---: | ---: | --- |
| `crew:run-completed` | 163 | 37 | 0 | runId/status/durationMs/timestamp 均存在；162 条有 goal/taskCount/team/workflow |
| `subagent_supervisor_reply` | 112 | 10 | 6 | agent/childIndex/childTarget/createdAt/message/reason/requestId/runId |
| `crew:run-started` | 5 | 4 | 0 | goal/runId/status/team/timestamp；1 条有 workflow |
| `web-search-results` | 0 | 0 | 7 | id/timestamp/type；另有 fetchCache/urlMetadata 或 artifact/queries 等变体 |
| **合计** | **280** | 不相加去重 | **13** | |

这些当前历史分支都以 CustomState 隐藏保留，不是通用 custom message。不能从 completed 与 started 数量不对称推断任务遗漏：只是本次窗口和保存来源的出现次数。

### supervisor 请求/回复的严格键对应

在同一来源层、同一近期窗口中，以 **`(runId, requestId)` 精确相等**匹配，不使用正文或时间相似性：

- 顶层：118 个不同请求键，112 个不同回复键；**112 个键两侧都有**；6 个请求键在此层此窗口内没有对应回复。没有重复请求/回复键，也没有仅回复键。
- 嵌套：6 个请求键、6 个回复键，全部一一对应。

“本窗口未找到回复”不等于当前 pending/未处理：可能受窗口、来源或后续变化影响；本轮不查询运行态、不发消息、不创建回复按钮。

## 6. `context_edit` 与 compaction

### `context_edit`

近期顶层 **75 条/17 文件**；嵌套 **9 条/3 文件**。所有记录都只有常规 entry 身份/时间和 `targetId/replacement`，replacement 全为 null；所有 targetId 均能精确找到同文件中更早的 `message/assistant` entry。

当前历史解码未识别该 type，保留为 Unknown。以上只是保存结构和对应事实；没有修改删除、压缩、消息可见性或重放行为。

### compaction

近期顶层 **49 条/8 文件**，嵌套 **9 条/1 文件**。历史已有 CompactionSummary 规范化。观测附加字段包括 `firstKeptEntryId/fromHook/tokensBefore/details/systemMessage/usage`，details 有 `readFiles/modifiedFiles`。

顶层保存行 p50 **256,118 B**、最大 **363,896 B**；其中 summary 字符串 UTF-8 p50 **62,896 B**、最大 **129,860 B**。行大小还包括 systemMessage 等，不应把整行大小当成用户可见摘要大小。本轮未做性能或原生渲染测量。

## 7. 全量历史对照

### 顶层 custom message

| customType | 全量 | 近期 |
| --- | ---: | ---: |
| `jev-agents` | 1,255 | 158 |
| `subagent-notify` | 852 | 231 |
| `trellis-runtime-context` | 701 | 0 |
| `subagent_supervisor_request` | 658 | 118 |
| `subagent-incremental-child-notify` | 643 | 161 |
| `subagent-notification` | 384 | 0 |
| `subagent_control_notice` | 367 | 85 |
| `goal-contract` | 74 | 0 |
| `background-task-notification` | 59 | 0 |
| `pi-crew-subagent-notification` | 18 | 18 |
| `subagent_steering_notice` | 12 | 5 |
| `subagent-compaction-resume` | 2 | 2 |
| **合计** | **5,025** | **778** |

全量顶层 custom 状态为 `goal-state` 4,116、`subagent_supervisor_reply` 580、`subagents:record` 476、`plannotator` 386、`crew:run-completed` 163、`web-search-results` 14、`crew:run-started` 5，共 5,740。

全量 `context_edit`：顶层 582、嵌套 55；全量 compaction：顶层 311、嵌套 81。旧活动通知适配在全量中有样本，但这次没有重新运行其语义解析/渲染测试；这里只对照类型出现次数。

## 8. 当前代码覆盖定位

| 层 | 当前事实 | 源码位置 |
| --- | --- | --- |
| live RPC | `entry_appended` 无 Known 分支，保存外层 Unknown | `crates/pi/src/protocol/event/schema.rs:13–24,29–184`；`protocol/event.rs:258` |
| live projection | Unknown 转 `UnknownTimelineItem::live(raw)`，没有在此解包历史 entry | `crates/domain/src/session/projection.rs:1107–1109` |
| history decoder | 已有 message/custom/custom_message/compaction/session_info 等分支；context_edit 未列入 | `crates/pi/src/history/wire.rs:29–85`；`history/entry.rs:39–77` |
| history visibility | CustomState/Label/Header/Usage 隐藏；SessionInfo 更新名称；Unknown 保留 timeline | `crates/domain/src/session/projection.rs:570–583` |
| custom activity | 只匹配 background-task-notification 与 subagent-notification；其他返回 None | `crates/pi/src/activity.rs:54–69` |
| custom display | display false 保留隐藏历史；其他按通用消息或已有 activity 规则投影 | `crates/pi/src/protocol/decode.rs:30–63`；`crates/domain/src/session/projection.rs:623–650` |

以上为本次源码读取快照，不是上游协议的版本承诺。没有确认当前 app 所选 Pi producer，没有据本地 JSONL 宣称其他 runtime 兼容性。

## 9. 可复核产物与验证

本地统计目录：`/tmp/octarium-entry-appended-statistics/`，不含导出的会话正文。

- `analyze.py`：固定字节快照、范围分类、逐 entry 统计、结构/大小统计、重复风险。
- `supplement.py`：对同一 manifest 前缀 hash 复核，计算可见标记、严格请求/回复键、context target 与 compaction 大小。
- `test_analyze.py`：**8 项合成单元测试通过**，覆盖类型计数分区、display 布尔、UTC 边界、文本提及不算事件、结构统计不泄漏值、free-text label 散列、固定前缀/坏尾行、精确 user 请求识别。
- `manifest.json`：每文件来源、固定字节/hash、纳入/排除原因及有效行数，不含正文。不同 cwd 的 39/104 细分来自文件头的单独聚合检查，manifest 本身只保留 cwd_match 布尔，不足以独立重算该细分。
- `statistics.json`：全量/近期分层聚合、customType、字段类型、大小与重复统计。
- `supplementary.json`：补充结构和关联计数，仅聚合，不导出实际 request/run ID。

独立复核使用真正的带时区 datetime 比较重新读取所有纳入文件的固定前缀，六组来源/时间窗口的 entry 类型分布全部一致；未发现 hash 变化或坏行。报告数字和 Unknown/隐藏/未匹配回复的证据边界另经只读复核，没有据此验收生产适配。

关键产物 SHA-256：

```text
manifest.json       9c5cce9c28efcb18408387004d59d04239a83f0fa9b5fbefe4056212f07bfdf1
statistics.json     c3f67acd85aac4c8246cc7895801a86b2a5fbd112a2e6dcb5fa0da8045f3a813
supplementary.json  eb4f0111a7848a9c27f66092d53267a3644a1e13a7fa9c54c15150ad7545aaa3
```

原始 RPC 检查只检查 JSON 对象的顶层 `type`，以及一层 `event/payload/data.type` 与 transcript 的 `sourceEventType`，不对正文字符串搜同名词；这些结构位置没有命中。未找到 live trace 的证据不等于实际从未发出事件，也没有断言扫描了所有可能诊断目录。

本轮不运行 Cargo/原生 UI 验收，不修改 Pi/domain/UI 适配，不发送 provider 请求，不写 session，不改变当前 PRD AC 状态。只有本统计报告进入仓库，脚本与详细清单暂存本地统计目录；不承诺 `/tmp` 的长期保存。未 staging/commit。
