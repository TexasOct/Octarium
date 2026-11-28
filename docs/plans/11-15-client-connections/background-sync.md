# 非前台会话的状态与内容同步

[入口](README.md) · [总体设计](design.md) · [心跳](heartbeat.md) · [门禁](implement.md)

**P2 首批：已接通各在线 daemon 的只读成员状态流。** 主、次节点各自通过现有 `observe.members` 更新工作区活动摘要，
不要求选中工作区。断线或游标失效时保留上次摘要并标记过期，接受同一后端的新流基线后才恢复实时。
这是摘要同步，不是会话正文同步；下文的内容 revision、Warm tail 与分层缓存仍是设计提案。

## 1. 当前能力和缺口

| 范围 | 当前行为 | 不可据此声称的能力 |
| --- | --- | --- |
| 当前观察的 workspace 内、非选中 session | workspace-wide snapshot 更新所有已观察 session 的状态、内容、权限和队列 | 不是只同步摘要，也不表示所有已保存 history 已打开 |
| 已离开的 workspace | 撤销旧观察，部分 transcript reading／owner 保留 | 缓存与原始 receipt polling 不等于仍在实时观察 |
| 其他 daemon | 每个在线 daemon 的控制连接独立观察成员摘要；断线不影响其他节点 | 不同步会话正文，也不申请工作区租约或审批响应资格 |
| 当前窗口失焦／最小化 | worker 独立循环；read acknowledgment 受前台／可见性约束 | 尚无最小化后的原生端到端调度验收 |
| registry | 可读 project/workspace 元数据；独立成员流按 cursor 校验基线和增量 | 成员流 cursor 不是会话内容 revision，也不保证过渡事件留存 |

证据定位：

- `apps/octarium-client/src/nsh/runtime/projection.rs:54-161`：当前 workspace 的所有 snapshot/session 投影。
- `apps/octarium-client/src/nsh/runtime/workspace.rs:125-154`：选择时撤销旧观察并清空当前 snapshot；
  `apps/octarium-client/src/nsh/runtime/session.rs:52-76` 保留的是原始 receipt polling。
- `apps/octarium-client/src/nsh/runtime.rs:69,147-163` 和 `runtime/lifecycle.rs:159-271`：单 owner，
  worker 16 ms；`window/lifecycle.rs:134-144` UI 16 ms；`window/tab_activity.rs:9-44` 已读受可见性约束。
- `apps/octarium-daemon/src/backend/state.rs:494-514`、`crates/wire/src/catalog.rs:515-519`：registry 无 session/cursor。
- `crates/wire/src/lifecycle.rs:312-362,416-420`：订阅需要 acquired workspace；snapshot+revision，
  请求无 resume cursor，SessionChanged 含完整状态；缩窄 filter 仍不能得到 metadata-only bootstrap。
- `apps/octarium-daemon/src/ipc/connection.rs:602-700,965-1004`：workspace-scoped 订阅；初始序列化
  所有 retained session；上限 16 subscriptions/connection，每 subscription 一个 15 ms poller。
- `crates/api/src/events.rs:122-161,193-201`：atomic snapshot/listener barrier、sticky overflow/resync。
- `crates/api/src/queries.rs:24-36`、`crates/service/src/session.rs:1772-1830`：History since entry ID
  存在，但未打开可失败、anchor 不存在需全量；不是 byte-bounded tail/range API。
- `crates/ui/ui-message/src/transcripts.rs:44-46,79-128`：presentation cache fenced by service/opening，
  当前没有明确数值缓存上限。256-event queue 不限制完整 transcript 内存。

当前 daemon host 64 workspace slots、service listener 256 events；不能为每个历史 workspace
新建完整 snapshot subscription 当作后台状态同步。观察会 compose／保留 host，有成本；释放观察
不是停止执行（`crates/host/src/backend_host/owner.rs:405-443`）。

## 2. 三条独立通路

1. **连接保活**：per-link Ping/Pong 与 reachability，见 heartbeat.md；不说明 session 内容最新。
2. **轻量状态同步**：每 backend 一个受授权范围约束的聚合 metadata stream，覆盖有权观察的
   workspace/session、活跃 turn、待处理和最新 content revision；不包含完整 transcript。
3. **内容同步**：按可见性／活跃度分级，同步当前内容或有界 tail/range；持久全文仍由 daemon／provider
   的原有 history owner 管理。client 不承担把所有会话全文长期镜像到本地的默认责任。

per-backend SyncCoordinator（方案名）拥有观察计划、优先级、watermark、下载预算和 cache；
UI 只报告可见性／选择意图，不拥有网络 timer。多窗口共享 backend 状态和数据 cache，保留各自
presenter/native input 与已读／焦点边界，不能让一个窗口最小化暂停另一个可见窗口的数据。

## 3. 分级策略

下列为初值和目标，不是当前 latency 保证。无变更不定时全量重读；只有 stream loss 时做有界补偿。
「后台活跃」包括已知正在运行、等待审批／输入、有未核对原始结果，以及用户明确 pin 的会话。

| 级别 | 对象 | 状态 | 内容 | 渲染与已读 |
| --- | --- | --- | --- | --- |
| Hot | 任意可见窗口内真正显示的 session／pane | event-driven，批量呈现目标 100–250 ms | 连续增量，使用服务端 revision；只为可见区／当前阅读构建 UI rows | 保留现有真实可见性与阅读 ACK 规则，不以网络接收替代阅读 |
| Warm | 非选中 tab、其他 workspace/daemon 的后台活跃／pin 会话 | 聚合状态目标 1 s 内可见 | 无需全量历史；低优先级尾部／变化同步，目标 2–5 s；多更新合并到最新 revision | 不创建隐藏全文布局，不抢焦点，不 mark-read |
| Cold | 已保存但未打开、长期空闲且无待处理会话 | 聚合 metadata／content revision | 只记 dirty/revision，不主动 Open、hydrate、启动 agent 或抓全文；用户 pin 可提升到 Warm | 切回时补齐；显式缓存状态，不假装最新 |
| Window hidden | 整窗口隐藏／最小化且无其他窗口显示这些内容 | 在线 backend 状态流和心跳继续 | 原 Hot 降为 Warm；超过预算可只追 revision，返回前台再补内容 | 暂停布局、token 动画、无意义 16 ms 重绘；不暂停原始 receipt settlement |
| Offline | link 不可用／预算耗尽 | 显示 last-known + stale/unknown | 保留 bounded cached reading；禁止以缓存授予业务权限 | 新握手和 resnapshot 后才恢复 live；不提前清未读 |

Warm 目标受网络、数量与预算影响；超过承载量要显示「内容待同步」，公平轮转而非无限建线程。
所有已授权会话仍有轻量状态覆盖，但不承诺任意数量的后台全文都能 2 s 内下载。
用户可按 backend 选择「后台仅状态」以节约远程流量；这不取消原操作结果核对。
用户手动 offline 明确暂停该 backend 的网络同步，不是仅暂停当前 tab。

## 4. 状态流的最小协议扩展

### 4.1 不能伪装成已有接口

当前没有 backend-wide、metadata-only、无 workspace acquire 的 session 订阅。新增协议需先冻结
DTO、权限、capability 和版本兼容性；不是更换 Resource filter 就能完成。

建议提供一个逻辑上的 **backend session-index snapshot + subscribe**：

- 绑定已认证 backend 的观察权限；可见性按授权 scope 过滤，不凭 BackendId 就取得所有 workspace 数据。
- registry 与存储 catalog 提供 dormant 元数据，活跃 runtime 发布最新事实；读取聚合索引不得 compose
  所有 workspace、OpenSession、hydrate 全部 history、启动 agent 或领取 responder/recovery grants。
- bootstrap 原子返回索引快照、聚合 service identity 与 cursor；后续 upsert/remove/coverage-change 递增。
  聚合 service 与各 workspace service 分域，不可把其中一个 cursor 用于另一个域。
- 大索引必须 byte/count-bounded 分页，并固定 snapshot generation；快照期间缓存有限增量，若溢出
  明确要求新快照。bootstrap 未完成前不把未返回的 session 当作删除。
- 支持的 peer 可协商 cursor resume；当前协议只有 fresh snapshot。新实现必须先支持 fresh
  atomic snapshot+subscribe，再考虑保留日志重放；cursor 过期或 epoch 变更必走新快照。

每条摘要至少包含：完整 WorkspaceKey/SessionKey、当前 workspace service／incarnation（已知时）、
显示名的受控业务字段、runtime/conversation 原始事实、观测覆盖、待处理计数、latest content revision
或明确 unavailable、最后已知 turn outcome/version。显示名是 UI 数据，不进入常规日志。

状态优先级复用 Workspace/Session 计划，不能擅自重新定义完成语义：
- Running、WaitingForInput、Idle、Dormant 和 Settled/Failed/Aborted 保留原始含义。
- **Idle／Settled 不等于整个任务已完成**。有权威 turn-completion 才报告该轮结束；无全任务完成证据就不造「已完成」。
- 未知／离线是 coverage/freshness 维度，不能把不可达推成空闲、完成或资源删除。
- pending permission 通知只是观察事实；实际操作时重新取得并校验精确授权，不能凭摘要响应审批。

对外部 native 工具继续写入的已保存会话，daemon 没有 runtime 事件不代表源文件未变。聚合索引需
区分 daemon-live、provider-observed、catalog-last-known、unavailable 等 coverage。只有 provider
已有安全的只读通知／索引能力才接入变化提示；否则用有预算的 catalog reconcile，或明确显示
「外部更新待重新读取」，不承诺实时。不得为监控所有冷 history 启动 agent、扫描全文或创建无限 watcher。
外部源变化先标 content revision/source dirty，下一次受支持的内容读取再核验，不以 mtime 直接
拼接 transcript，也不借此扩大当前 SourceMissing 的权威删除规则。

### 4.2 合并、终态和删除

- token 级变化只更新 content revision／dirty，不让 metadata 承载全文。
- backend 在有限时间／数量窗口合并重复摘要；运行→等待→结束等通知边界使用带 sequence 的
  有界 change feed 或可核对的 last-transition version，避免只保留最新状态而永久漏掉完成／审批事实。
- feed 缺口显式 gap/resync。超过 retention 的历史不承诺重放所有短暂过渡；snapshot 负责当前事实，
  待处理和重要结果由原始 request/turn owner 核对，不能把丢失过渡推成没发生。
- 只有权威 tombstone／完整快照覆盖证明能移除 session；分页未到、断流、cache miss、stale opening
  都不是删除证明。权限被撤销和 session 被删除也要分开。

## 5. 内容同步与返回前台

### 5.1 可用路径与必要新增

当前 History since entry ID 可用于有合法 anchor 的后缀读取，但结果不保证 byte-bounded；
wire transport chunking 只分帧，不是可随机读取的 transcript paging。不能声称已经支持尾部分页。

为 Warm 内容预算需要新增 revision-fenced、byte-bounded tail/range 或等价的读取能力：

- 请求精确 session/service/incarnation 和 anchor／range，带 max_bytes/max_entries。
- 响应带 source identity、revision、起止 anchor、has_more、gap/reset 状态；continuation 绑定同一来源与
  一致性边界。源变更或 anchor 失效时明确 reset，不拼接不连续内容。
- 读取已持久内容不附带 OpenSession／执行／审批语义；provider 只能在 attached 时读到的内容应报告
  unavailable/needs-explicit-open，不能为了后台预取启动该 provider。
- 单条超大 entry／image／工具结果必须有 oversize 标志和受限内容引用／范围读取；不能无视 byte budget
  填入整条，也不能把截断展示当成完整权威 history。
- 只读尾部缓存和完整 history 分开标记。全量回填只因明确阅读／搜索需求，不作为每次同步默认操作。

实施过渡期沿用已有 History／snapshot 正确性，不在客户端收到完整数据后再丢弃来冒充网络节流。
新协议缺失时可明确降级「后台仅状态」，而不是启动无限 full snapshot poll。

### 5.2 分离 watermark，切回必须补齐

至少分别保存 `latest_known_revision`、`cached_content_revision`、`presented_revision` 与
`last_read_turn/version`；不能用「数据下载完成」直接推进已读。后台 cache 没覆盖的内容保持 dirty。

切回流程：
1. 可以立即显示已有 bounded reading，但标明缓存／同步中；原 composer/draft/native host 保持原 owner，
   不复制、不 remount、不丢 composition/undo/custody。
2. 校验 link/service、source/opening incarnation 与现有缓存是否兼容；旧 epoch 缓存仅作阅读。
3. 获取 latest metadata，再按来源和 revision 补齐可见内容／尾部；必要时原子重建 snapshot+subscription。
4. 抵达请求开始时冻结的目标 revision／一致 snapshot 后标记 live，继续跟随流；运行中的会话可以
   持续产生更高 revision，不要求永远追上一个不断移动的零延迟目标才显示内容。
5. 只有真实可见／聚焦并满足现有 read-ack 规则才推进 last_read；网络重连、后台下载和通知不消除未读。

没有完整来源证明时，不能把一个新的 opening 的 rows 拼接到旧 transcript。既有 service/opening
fence 延续；source reset 和 gap 的展示应清楚，不把部分缓存当完整历史。

## 6. 资源预算与公平调度

建议初值，必须压测后冻结：

- backend 共享一个 metadata feed，不为每 session 起 poller；摘要 queue 按 key 合并且有 byte/count cap。
- Warm 内容抓取最多 2 个／backend、4 个全局并发；控制／foreground 与 Warm 下载独立预算，
  Warm 使用 weighted round-robin，完成／审批相关优先但不使长尾永远饥饿。
- 每 Warm session 仅保留最近 256 KiB 可丢弃内容 tail；可丢弃 transcript cache 上限建议
  32 MiB/backend、128 MiB/global，按 byte 而不是 event 数限制。容量还要覆盖解析模型额外开销并测量。
- 页面不可见不构建全文 layout／syntax 等昂贵投影；渲染策略遵守已有 scroll-memory owner。
- 超预算先降级 Warm 内容到 revision-only，再淘汰可重取的 Cold reading；保留 metadata 和明确 freshness。
- **不参与 LRU 淘汰**：未保存 draft、IME/native input、原始 mutation/permission/recovery receipt、
  未核对 Unknown、必须保存的 parser state。它们走已有独立 custody 限额和持久化规则；
  custody 满时拒绝／延迟新 admission，不通过 cache eviction 丢弃原始操作。
- 终端用既有 credit、byte window、gap 与 replay prelude；不可见时不无限缓存 raw bytes，也不能
  因 detach 自动关闭 PTY。预览只读状态不意味着后台解析所有终端全文或自动重启进程。
- 未读／last_seen 如需跨重启保留，用 client 本地版本化 preference/watermark，不写成 daemon 业务状态；
  多窗口合并规则需冻结，避免其中一个隐藏窗口推进另一窗口的未读。

## 7. 故障、权限与通知

- metadata feed 断开先将其覆盖范围标 stale，不把所有 session 改 completed，也不清列表。
- heartbeat 正常但 feed resyncing：link live、状态 stale；内容抓取失败只影响对应 content coverage。
- epoch、source reset、overflow 和权限撤回分别失效，恢复均做 identity + atomic snapshot。
- 后台 observer 默认 read-only；permission responder 和 queue recovery custody 维持已有显式 owner，
  不为每个后台 session 隐式领取。原来已有的 receipt 必须继续结算，不随 tier 降级取消。
- 摘要显示「需审批／待输入」并提示所在 host/workspace；点击后选择目标并取得当前精确观察与权限，
  不从旧 toast 直接执行审批、不自动发消息。
- 通知按 backend/session/authoritative transition 去重；同一 incident 恢复期间不逐 probe 刷 toast。
  OS 通知可选且遵循隐私设置；默认不把消息全文、工具输出或敏感工作目录推到系统通知。
- 日志记录 tier transition、sync gap/resync、budget throttling 与 catch-up 耗时的安全枚举／引用，
  不记录后台 session 内容；正常 token/revision 更新不逐条 INFO。

## 8. 交付验收

- 活跃 workspace 中非选中 tab 持续变化；切回内容不漏、不重复、draft/IME owner 不换，无后台已读。
- 切换 workspace／daemon，后台运行、待处理、turn 结束仍更新；冷会话不自动 Open 或启动 provider。
- 窗口失焦、最小化、隐藏后状态继续；重新显示先 cached/syncing 后 live；真实休眠期间明确无实时保证。
- 数据页不足、anchor 不存在、source reset、epoch 变更、大 entry、image、feed gap 都可复现并正确重同步。
- 观察权限受限的 client 不看到越权 metadata；轻量流不领取响应／恢复 grant，不 compose 全部 dormant host。
- 大量后台会话下队列／FD／线程／内存／流量有界，Warm 公平推进，Hot 和 heartbeat latency 不被饿死。
- A backend 失联不影响 B/C，metadata 健康不能冒充内容完整，Pong 健康不能冒充 metadata 已同步。
- 原始操作在隐藏／切走／cache eviction 后仍只执行一次并结算；Unknown 保留且不能 replay。
