# 外部参考：Agent 消息流如何恢复连续历史

本笔记不是 Octarium 协议规范。Paseo 取公开 main 提交 [`24a2e8f`](https://github.com/getpaseo/paseo/tree/24a2e8f07c6c44bc327ac8e01de270c0fd21080e)；Codex、ACP 取官方接口文档；OpenCode 仅引用 V2 设计规格。未运行外部产品。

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

## 对 Octarium 的取舍

1. 先保留 Pi JSONL 为权威，以来源/分支绑定的原生检查点补 `(A, B]`；不必为首期引入第二份完整历史库。若之后需要统一多 provider 的恢复语义，再评估 daemon 级持久化序号与规范化日志；不要把临时传输序号变成历史游标。
2. 投影或 UI 只能在覆盖可证明时推进确认位置。无可证接缝时保留旧锚点，展示断点并补读；若有用户主动选择或明确策略切换到最新尾窗，则把它当作一段独立历史，不能拼成伪连续范围。
3. 加入竞态验收：订阅/水位之间提交；同一增量同时经实时和补页到达；投影折叠多个源记录；断线和超预算；来源切换后的迟到回执。断言原生边界、序列和去重，不只看行数。
