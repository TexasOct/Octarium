# 外部参考：Agent 消息流如何恢复连续历史

本笔记不是 Octarium 协议规范。Paseo 取公开 main 提交 [`24a2e8f`](https://github.com/getpaseo/paseo/tree/24a2e8f07c6c44bc327ac8e01de270c0fd21080e)；其他产品区分官方接口、SDK 源码、设计规格与 Octarium 已有适配。未运行外部产品。

## Paseo：实时通知不是历史权威

- **持久化与广播分开。** 服务端的 `AgentTimeline` 使用 SQLite；SQLite 后端在写入回调中用 `next_seq` 分配并推进 sequence。`AgentTimeline.append` 先等待提交，再发布；发布失败仍返回 `unpublished` 和已提交记录。见 [持久化装配](https://github.com/getpaseo/paseo/blob/24a2e8f/packages/server/src/server/agent/timeline/index.ts)、[SQLite 后端](https://github.com/getpaseo/paseo/blob/24a2e8f/packages/server/src/server/agent/timeline/internal/sqlite-backend.ts)、[服务端时间线](https://github.com/getpaseo/paseo/blob/24a2e8f/packages/server/src/server/agent/timeline/internal/agent-timeline.ts)。这个顺序是对已核实的 `append` 路径的描述，不是对所有 provider 原始事件的承诺。
- **客户端按覆盖范围推进。** `{epoch, seq}` 绑定到历史实例。连续的已提交实时记录可向前推进；重复位置丢弃，跳号从最后确认位置触发 `after` 补读，不把游标跳到收到的最大序号。投影页携带 `sourceSeqRanges` 等覆盖信息；一个显示项可覆盖多个源位置，已折叠/撤回不等于缺失。补读的完整项替换重叠的实时文本，不再追加一份。见[同步契约](https://github.com/getpaseo/paseo/blob/24a2e8f/docs/timeline-sync.md)、[客户端 reducer](https://github.com/getpaseo/paseo/blob/24a2e8f/packages/app/src/timeline/session-stream-reducers.ts)和[服务端补读测试](https://github.com/getpaseo/paseo/blob/24a2e8f/packages/server/src/server/agent/timeline/agent-timeline.test.ts)。
- **断线、缺口和裁剪是不同状态。** 重连先订阅再比较游标，避免检查和订阅之间漏掉提交；`current` 可不读取。在线缺口分页直到 `hasNewer=false`；重连时若有大量积压，可以安装一个新的完整轮次尾窗，向上再分页，而不是把旧前缀拼到新尾窗。已裁剪或无法无损表示的显示缓存不能充当同步权威。见[同步契约](https://github.com/getpaseo/paseo/blob/24a2e8f/docs/timeline-sync.md)、[客户端恢复](https://github.com/getpaseo/paseo/blob/24a2e8f/packages/app/src/timeline/viewed-timeline-sync.ts)。

保证范围是 **Paseo 已记录的、可恢复的时间线覆盖**。不应将其解读为所有 provider 原始事件都到达、所有 payload 字节都保留、或者重连立即展示整份历史。同步契约还记录了 provider reload/import 的 prompt 前缀核对、payload 限制和 whole-turn 尾窗策略。

## 其他协议如何拆分实时和历史

| 参考 | 实时 | 历史与恢复边界 |
| --- | --- | --- |
| [Codex App Server](https://developers.openai.com/codex/app-server) | `item/started`、`item/completed`、文本增量通知 | `thread/turns/list`、支持该能力时的 `thread/items/list` 读取持久化历史。`thread/resume` 恢复继续对话的能力，不等于承诺逐条重播通知。 |
| [ACP v1](https://agentclientprotocol.com/protocol/v1/session-setup) | `session/update` 通知 | 支持 `session/load` 时，先重播整段会话再应答；支持 `session/resume` 时，恢复但**不得**重播历史。规范不承诺断点逐条回放未提交增量。 |
| [OpenCode V2 规格](https://github.com/anomalyco/opencode/blob/dev/specs/v2/session.md)，非发布验证 | 实时文本、推理等 delta 不进入耐久回放 | `sessions.log(after, follow)` 按 session sequence 重播已持久化事件；`follow` 先订阅、再重播至水位，发同步标记后续接实时。 |

补充外部参考：

- [GitHub Copilot SDK 事件契约](https://docs.github.com/en/copilot/how-tos/copilot-sdk/features/streaming-events)分开持久事件和不重播的临时 delta；`parentId` 串联事件。[Python SDK `get_messages`](https://github.com/github/copilot-sdk/blob/ea90f076/python/copilot/session.py)读取整份会话，不提供有界区间参数；不能据此推断有 Paseo 式断点分页。
- [OpenCode 客户端](https://opencode.ai/docs/build/client/)明确通用事件订阅只实时、无回放或自动重连。它与上表的 V2 会话级耐久日志设计不是同一个接口。
- [Gemini CLI](https://geminicli.com/docs/cli/session-management/)自动保存会话、支持恢复上下文，却未在该页承诺流重放游标。[Cursor SDK 发布说明](https://cursor.com/docs/release-notes/sdk)提到云端 run 短暂掉线可重连回放，不能外推到本地 CLI 或可分页的长期会话日志。

## Octarium 已有适配：不同来源需要不同证据

四种内置 Agent 见 [daemon 注册](../../apps/octarium-daemon/src/agents.rs#L23-L43)。[共享 history port](../../agents/protocol/src/history.rs#L216-L288)已有可选读能力，但还没有跨来源统一的区间证明。

| Adapter | 可用事实 | 对修复的约束 |
| --- | --- | --- |
| Pi | JSONL 原生 `id` / `parentId`；有索引、文件分页和精确定位。[索引](../../agents/pi/src/history/pages/indexed.rs#L123-L205) | 在选定分支及固定端点上验证父链；文件顺序不等于分支顺序。 |
| Claude Code | Transcript 有原生 `uuid` / `parentUuid`；拆出的部分工具结果由适配器合成身份和连接。[记录归一化](../../agents/claude/src/history.rs#L136-L190) | 先在原始条目层证明覆盖，再映射到投影。保留原始 transcript 与压缩后模型上下文的区别；[Claude Agent SDK 的自定义存储说明](https://code.claude.com/docs/en/agent-sdk/session-storage)明确后者可能省略压缩前内容。 |
| Codex | 有 thread/turn/item 分页；当前投影 ID 含条目内索引，前驱链接是归一化时合成的。[分页](../../agents/codex/src/catalog/history_pages.rs#L112-L297)、[投影](../../agents/codex/src/protocol.rs#L197-L245) | 用权威 RPC 页和稳定的条目/页边界证明覆盖；不能拿某一批里合成的 `parent_id` 证明相邻，也不能把 live `item/completed` 当成历史写入水位。暂时不能证明稳定覆盖时，以可验证重建或显式缺口降级。 |
| Antigravity / ACP | 现有适配可用支持 `session/load` 的回放及运行期 SQLite history lane；没有对应的 detached native pager。[回放](../../agents/acp/src/driver.rs#L407-L434)、[存储](../../agents/acp/src/storage.rs#L96-L132)、[catalog](../../agents/acp/src/agent/catalog.rs#L370-L387) | 先考虑完整 replay 的结束边界或独立重建。不能认为 `session/resume` 会回放，或把旧的运行期接收顺序外推为上游长期可恢复的完整日志。 |

## 对 Octarium 的取舍

1. **统一契约，不统一父链。** 客户端只消费来源绑定的检查点和适配器验证的覆盖结果；检查点至少绑定会话、来源代次及分支或等价视图身份，位置不透明。将精确有界区间、可信重建、仅实时作为可协商的能力。`Pending`、`Reset`、`Unavailable` 不能编码为空成功。能力跟实际连接和来源走，不按 Agent 名字硬编码。
2. **保留一条共同的正确性路径。** 投影只能在覆盖可证明时推进确认位置。无证据就保留旧锚点、展示断点并尝试恢复；明确切到最新尾窗时，用新的独立窗口，不把旧前缀接上。临时 delta 与已确认历史分离，规范化投影及合并不得吞掉未显示源记录的覆盖证据。
3. **首批用不同证据模型验证抽象。** Pi 可最早修复生产问题；同批至少用 Codex 或 ACP 的不同能力做验收。短期让各自权威历史承担恢复，不强制引入第二份历史库。若产品要求仅实时来源也能跨进程恢复 Octarium 已接收的内容，才评估 daemon 级持久日志：先提交后发布、单调序号和来源覆盖；它也不能补回上游从未交付的事件。
4. **公共契约测试加适配器测试。** 验证无重叠、订阅/水位竞态、实时与历史重复、来源切换和迟到回执；分别覆盖原生分支、Claude 一条拆多条、Codex 多页/缺页、ACP 不支持回放。断言已确认覆盖、精确顺序、去重和缺口状态，而不只看 UI 行数。

## 当前实现与边界

- 分离后，客户端以当前可确认的最新消息为固定上界，用 `SessionHistoryAround` 打开原生只读视图，再沿同一视图的游标向前补读。只有读到保留尾部并验证整条接缝，且提交时来源和当前窗口仍匹配，才一次性合入。如果补读期间最新消息已推进，必须在当前窗口中看到原上界以及直接连到新水位的已确认父链。实时窗口仍保持 120 项；未确认条目可以显示，但不能推进保留尾部。
- 页必须由其来源证明哪些条目可作为连续链节，而不是由上层解析原生 JSON。公共页类型只携带抽象的 `HistoryPageContinuity`（页内经过来源核验、无跳漏拆分片段且具备真实 `(id, parent_id)` 链接的条目索引）。Pi 的索引和逆序分页器均校验原生记录，Claude 在分页器中自行校验 `uuid/parentUuid` 并在一条原始记录拆出多个工具结果时不将该记录标为已证明；未提供证明的来源或旧服务仍可普通分页，但不参与自动合入。
- 当前补读上限为 8 页、4,096 条、累计返回 32 MiB、累计扫描 64 MiB，客户端在 5 秒后不再接受该尝试的结果。原生书签页及其向前游标每页最多返回 4 MiB、扫描 8 MiB；Pi 的索引构建另受索引预算约束。视图失效等可重试错误只允许重新打开同一书签一次，不复用旧视图已读页面。
- Codex 和 ACP 目前安全降级为显式缺口，尚未实现自动恢复。Codex 需要稳定的原生条目覆盖证据，而不是归一化后合成的前驱；ACP 需要可隔离、明确完成的历史回放，不能在活动会话上把 `session/load` 当作只读查询。两种模式仍待适配验收。
