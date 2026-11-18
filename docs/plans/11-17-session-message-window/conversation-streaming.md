# Session message stream：接收、合并与增量传输

[入口与范围](README.md) · [身份与阅读窗口](design.md) · [实施及门禁](implement.md) · [证据](records.md)

本页只设计消息流从 producer 到原生消息行的路径，不设计会话导航或列表数据。
下文区分已合入基础与目标协议；未实现能力不能写作现有 API。

## 1. 路径与当前检查点

```text
Pi/runtime events
  → domain streaming reducer + service custody/canonical catch-up
  → SessionSnapshot / conversation field patch / future StreamDelta
  → client state reducer + dirty-session publication
  → selected message range + affected live rows
  → section-owned Markdown preparation + NSH reading
```

| 环节 | 当前检查点 | 尚未完成 |
| --- | --- | --- |
| 事件合并 | `StreamingMessage::apply_delta` 已接生产入口；唯一、非空 producer 与局部观察顺序可证明时，支持 canonical 先到的受限交接 | wire/client 尚未接入；无 producer 的 Pi 反序及完整精确 handoff 未关闭 |
| 中断预览 | 切换消息时，已有正文的匿名预览保留为非流式 Interrupted；有 observation sequence 时使用呈现局部 key | 不是 native／producer 身份或完整 custody；legacy reducer 的 128 条／8 MiB 淘汰仍在，生产增长事件现由副作用前预检阻止越界，B5 未关闭 |
| canonical 补读 | Applied `MessageEnd` 进入原有单读＋合并位；空结果保留 ended body；settled 不触发读或重置 idle 权威 | 最后一次空读之后没有新事件时不保证追上迟到持久化；未加入定时重试 |
| source 身份 | `HistorySource` 在 native/file 实际变化或有效 observation 替换时轮换；accepted／deferred history 绑定发送前的 lease、retained owner 和 source，完成前消费精确 request scope | 不是 producer/native handoff 或 durable custody；source 失效时拒绝旧回执，不自动发起替代读取 |
| preview admission | 共享只读预检、opt-in `try_apply`、资源层 `try_route_runtime_event` 及 borrowed `check_runtime_event_admission` 已合入；生产 worker 在任何路由副作用前调用 `try_take_event`，拒绝的原 envelope 及全部后缀留在 FIFO，不再经 barrier／超限强制走 legacy。仅保存一个 metadata-only pressure record，同源 revision 变化后重检，owner／source ABA 保持 fail-closed；真实 pump 的 count／byte sole-body 回归和 WARN／INFO 隐私测试通过 | 主线 sessions＋service 766／766；接收时的 source fence 已覆盖同批 head 与 suffix，但不证明 adapter 逐条 native 来源。生产仍走旧 poll；阻塞队首之后的响应、全流程内存上限、canonical 释放及 B5 仍开放 |
| Pi 接收额度 | raw `poll_bounded`、可选中立 `BoundedPoll` 及显式 `BoundedPollBatch` 已合入；过期记录消耗额度，工具事件对整体交付；Directory 全局额度及 Boxed／Reserved 转发保留 conservative drained 证明 | partial-empty 不能证明排空；drained 只是本轮源队列观察，不是 producer join／consumer custody／commit。sessions 默认关闭的有界调度已合入，维护轮次及异步 readiness 均有回归；生产未启用 bounded poll，原 FIFO 留存也不建立字节或端到端背压 |
| service 发布 | 仍以 `SessionSnapshot` 为权威 | 消除 token 更新中不必要的历史扫描；未提交 payload 的可证明回收 |
| 字段补丁 | `WireConversationPatch` 已合入；schema 后续已到 19 | 专用 stream delta、缺口恢复与端到端等价证明 |
| 客户端发布 | Arc 会话行、版本与 latest + dirty set 已合入 | 仍有轻量 O(N) 扫描、整份 Model 克隆及全局失效回退 |
| 消息投影 | 稳定 row/display 身份；唯一 producer／role-tool／局部顺序对应后，以 typed payload 精确判断覆盖，只隐藏已覆盖 sparse blocks；仍显示的 preview 不向 canonical 让出 key | 这不是 custody 释放；先选范围再投影、离开尾端时 stream-only 不触发历史投影，仍未关闭 |
| Markdown | section-owned preparation 复用已合入 | 完整 AST 分析、原生 Block 克隆、context fragments 的开销仍在 |

首次审计与各批次实际命令、失败及限制见 [records.md](records.md)。旧审计数字
不是当前性能保证；不得把 Arc 重用计作已消除全量计算。

批次接收处的来源围栏已覆盖 head 和 suffix。当前分别验证接收预算与 canonical 交接。
服务回归已证明：仅有匹配的历史回执不会释放 current／suspended 草稿，也不减少计费。
控制回执按实际投递路径验收，物理停止回执单独取证。生产有界拉取的启用与
`StreamDelta` 的前置条件见 [P1 执行顺序](implement.md#p1-执行顺序)。

## 2. 流式状态与身份不变量

- `LiveKey` 由会话／source scope、runtime generation、stream epoch 与 producer
  事实组成。producer ID 可迟到；缺失或重用时不得跨 epoch 猜测。
- native entry ID 只来自 canonical history，不由 responseId、正文、时间戳或
  数组位置推导。`DisplayKey` 服务于显示连续性，不能反向赋予执行权限。
- 每个 live message 按 `Streaming → EndedAwaitingCanonical → Committed` 演进；
  abort／disconnect 为显式未知或中断状态，不直接删除唯一未提交内容。
- message_end、agent_settled、tool end 都不是 canonical commit。
- 只有精确 producer/source/handoff 证据才能原子发布 canonical body、alias 和
  contributor map。现有 raw／normalized-content fallback 不能提前删除，也不能
  被描述为精确身份证明。
- 权限、队列与完成回执仍由现有业务 owner 观察；消息阅读是否可见不改变它们
  的权威或执行生命周期。

完整交接规则见 [design.md](design.md) 第 6 节。

## 3. 先字段补丁，后 stream delta

### 3.1 已合入：conversation 字段补丁

```text
WireConversationPatch {
  timeline: Unchanged | Append { after: native identity + sequence, entries } | Replace(full),
  streaming / suspended_streams / queues / activities / tool_timings / phase / ...:
    Unchanged | Set,
}
```

- 补丁只应用于精确匹配的 baseline，不能作为 bootstrap。
- Append 必须证明非空旧 timeline 是完整前缀，尾端 native identity／sequence
  精确，新增身份不重复且 sequence 严格向前。无法证明就 Replace。
- entry 替换、重排、窗口滑动或冲突不能伪装成 Append。
- 应用在独立候选上完成；身份、baseline 或顺序失败时不部分改写已读状态，
  退回现有快照／resync 路径。
- 仅 streaming 字段变化时不携带 timeline。这个门禁不等于已消除整个 streaming
  payload 的重复传输。

### 3.2 目标：专用 StreamDelta

字段形状在实施前冻结，语义至少包含：

```text
StreamDelta {
  session/source scope,
  live: runtime generation + stream epoch + producer id? + role/tool identity,
  seq,
  base_revision,
  ops: [BlockStart{slot, kind}, TextAppend{slot, offset, text},
        ThinkingAppend{...}, ToolArgsAppend{...}, BlockEnd{slot}, MessageEnd]
}
```

- slot 来自 producer，不按当前数组长度重新编号；offset 的单位、seq 与 revision
  的关联须在协议测试中明确，不能依赖两端偶然相同的实现。
- 重复、乱序、缺失、offset 不符或 scope 过期均有确定处理；无法证明可应用时
  保留已读内容并走快照恢复，不猜测缺失文本。
- 快照仍为权威；delta 只推进 live 状态，不伪造 native ID 或 canonical commit。
- daemon、补丁 baseline 与客户端共用从 domain 提取的纯 streaming reducer，
  以“快照 ≡ 快照 + delta 序列”证明等价，不维护三套近似逻辑。
- 初始合并目标为同会话 16–33 ms；BlockEnd／ToolEnd／MessageEnd 及时刷新。
  合并不能丢终止事件、改变原始工具次序或让旧 revision 覆盖新快照。

本轮先保留现有快照 resync；不把新增持久／环形续传能力作为 delta 的前置工程。

## 4. 客户端发布与增量展示

### 4.1 latest + dirty set

worker 以最新态合并发布；邮箱覆盖旧帧时必须 union 脏 key，并在 request／service／
workspace scope 替换时清除旧 scope。不能跨线程传 NSH signal。

脏集不仅来自 backend revision，也包括 draft／permission 异步回执、完成结果、
locale 和 source 变化。首次观察及新 scope 必须初始化，不能因“本帧没带 dirty”
遗漏已有状态。计数器须覆盖真实 controller、NativeTab 与消息投影入口。

### 4.2 先选择阅读范围，再处理 live

- FollowingLatest 仅更新受影响 live row 与必要的分组边界邻域。
- Reading(old) 时，stream-only 更新不重投影历史、不请求历史页、不改变 anchor；
  只保留轻量生成状态。返回尾端后按最新 live revision 恢复对应行。
- canonical handoff 保持 DisplayKey、selection、disclosure 与 contributor 身份；
  不能先删除 live，再等下一帧补 canonical。
- 按会话发布不等于订阅模型重构；使用现有观察路径，不引入额外观察层。

### 4.3 Markdown preparation

section 保留可证明未变的已闭合块，只重新准备受影响部分；迟到定义、标题全局
状态、footnote、围栏／列表／表格边界变化须保守失效。原始 source、Copy 与映射
不随缓存改变，context fragment 的全文语义不能被局部缓存破坏。

当前实现仍完整分析 AST、克隆原生 Block；这些限制须保留在性能报告中。随机
分片等价、生产 section 入口、release-mode 复用计数共同验收，不只测孤立 cache。

## 5. 状态归属

| 状态 | Owner | 约束 |
| --- | --- | --- |
| canonical body、parent／branch 证明 | domain/service 与 source-owned history store | 唯一权威；按 native identity，不按文本合并 |
| live／ended payload 与 handoff | service 执行侧 custody | 不随 UI unmount 或远离尾端释放 |
| 快照与 delta baseline／序列 | daemon 连接和 client 对应状态 | 严格 scope／revision；缺口走快照 |
| selected range、navigation、pins | client message window | 只选择连续范围，不永久附加整个 tail |
| 显示键、row patch、contributors | ui-message | 保留 Copy、工具配对和交接连续性；不做 I/O |
| 几何、用户 follow 意图、selection | NSH reader | 用户输入及测量 fence；stream 更新不抢滚动 |

草稿与宿主仍沿用既有 owner。消息流改动只验证其不丢失、不重复发送，不在此另建
一套管理层。批次依赖与关闭条件见 [implement.md](implement.md)。
