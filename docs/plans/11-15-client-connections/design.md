# 分析与设计

[入口](README.md) · [心跳](heartbeat.md) · [后台同步](background-sync.md) · [实施与门禁](implement.md) · [实际证据](records.md)

**目标设计；P0 与诊断性心跳部分实现，注册流程单独交付，其他目标不等于当前保证。**
初始源码观察基线为 2026-11-15 的未提交工作树；下文故障路径和行号保留历史证据，
不是对当前实现的重复描述。历史 HEAD 为 `f7f5821d`，不能代表整个运行产物。
当前阶段以 [implement](implement.md) 为准，2026-11-16 实现差异与验证见 [records](records.md)。

## 1. 故障判断：已经知道与仍然未知

### 1.1 原始现场

日志中 client 于 `10:39:17.149Z` 启动，首次 events 失败为 `11:02:23.319Z`，
之后为 `11:17:11.849Z`、`11:28:55.851Z`。首次约 23 分 06 秒，后续间隔约
14 分 49 秒和 11 分 44 秒；没有证据表明是一个固定 idle timeout。

client 的现有 JSONL 与终端时间吻合，但失败记录只有 stage，后续 UI error 记录只有
severity/outcome，无法恢复被丢弃的 typed cause。检查到的 daemon 日志没有同时段故障记录，
但不能证明它就是指定 socket 的 daemon，也不能据此排除 daemon 故障。

AppKit 的 `invalid glyph index 0`、window move 和 IMK 提示属于另一个诊断域；
`nix v0.28.0` future incompatibility 属于构建提醒。当前均无与 events 失效的因果证据。

### 1.2 当前失败链

1. `apps/octarium-client/src/ipc/remote/reader.rs:49-56,149-175`：读失败保存部分 typed
   invalidation、撤销输出、将未决请求标为 Unknown 并关闭订阅；200 ms read timeout 则继续。
2. `apps/octarium-client/src/ipc/backend.rs:874-987`：事件闭合／重同步失败可让工作区观察失效。
   `ObservationFailed` 可以只影响观察而保留连接和原始请求结果，不等于 EOF。
3. `apps/octarium-client/src/nsh/runtime/projection.rs:55-80`：观察状态被转换成 String；
   释放和断连提示不带完整原因分类。
4. `apps/octarium-client/src/nsh/runtime/lifecycle.rs:139-219`：`worker_failed("events")`
   加 `fail(error)`；撤销当前操作权限、发布 ObservationUnavailable，worker 循环仍继续。
5. `apps/octarium-client/src/logging.rs:110-121,275-284` 和
   `apps/octarium-client/src/nsh/ui/notifications.rs:68-104`：没有故障上下文，通知再次记 ERROR。

另外：reader 对无法解码的部分业务帧仅输出／丢弃；这会隐藏观察偏离。后续必须明确其协议错误、
可重同步或连接失效策略，不能把坏帧当心跳成功，也不能静默继续呈现「最新」。

### 1.3 假设排序与最小判别实验

排序按已发现机制的排查价值，不是对本次事故的概率判定。

| 顺序 | 候选路径 | 代码证据／边界 | 应增加的判别实验 |
| --- | --- | --- | --- |
| 1 | 工作区重订阅失败 | resync、QueueRecoveriesChanged 或不可增量表示的事件触发同步 snapshot subscribe；失败为 ObservationFailed；RPC 等待上限 130 s，且从写入之后开始 | 只扣住替换订阅响应，另一 workspace/RPC 保持正常，断言仅该观察失效并记录 refresh 原因 |
| 2 | 消费积压触发 resync，继而路径 1 | client 事件缓存 64；溢出清空旧队列并产生重同步屏障，不直接等于断连 | 暂停消费者，推入 65 个事件，再分别成功／拒绝 resubscribe，检查原子快照与原因 |
| 3 | daemon writer 饱和导致整 lane 退出 | 512 帧／8 MiB 队列；普通 event 等待 20 ms 后改发 barrier；barrier 连续 2 s 无法入队则断开 | 停止 peer 读取并填满 writer，验证 resync_barrier／subscription_loss，所有受影响观察关闭 |
| 4 | EOF、socket 读写／协议错误、daemon 退出 | reader 全连接 invalidation；正常 result 入队等 2 s 失败会 peer_stopped_reading；writer 失败也会关闭 | 注入 EOF、reset、坏帧、结果背压，区分原因与 workspace-local failure |
| 5 | 半开／路径黑洞缺少主动发现 | server 能 echo Ping，client 忽略 Pong；没有 probe scheduler、nonce deadline 或健康投影 | 丢 Pong／丢所有响应但不关闭连接，验证检测时延、无误重启及 Unknown |

主要位置：`apps/octarium-client/src/ipc/remote.rs:36,376-390`、
`apps/octarium-client/src/ipc/remote/subscription.rs:45-60`、
`apps/octarium-client/src/ipc/backend.rs:894-895,1012-1032`、
`apps/octarium-daemon/src/ipc/connection.rs:45-49,154-162,220-285,741-883,1203-1218`。
130 s 不含之前所有写入／排队成本；2 s 队列等待也不是完整 socket write deadline。

## 2. 修复边界：先保真，再按原因恢复

### 2.1 结构化失败不能依赖显示文案

在现有 invalidation/error owner 中补充可跨 mailbox 保留的有限分类和上下文，不从 String
反向匹配错误。目标形状（命名待与 QUIC owner 冻结，不预先新增公共 crate）：

- `stage`：connect / authenticate / bootstrap / subscribe / events / resnapshot / reconcile。
- `scope`：link / workspace_observation / request / pty_output。
- `cause`：eof / read_timeout / write_timeout / io_reset / io_other / protocol_invalid /
  auth_rejected / identity_mismatch / incompatible / peer_backpressure / subscription_overflow /
  resubscribe_timeout / stale_service / observation_released / unknown。
- `retryability`、`initiator`、可用的 `io_kind`／OS errno、当前 link generation 和耗时。
- typed ServiceId、WorkspaceKey、request/observation 身份留在受控 owner；日志只派生安全引用。

只记录本地可证明的信息。例如 client 只看见 EOF 时必须记录 eof，不能猜 peer_backpressure；
后者需要 daemon 的明确本地事件或未来经过审查的 wire close reason。
观察关闭先保存原因和上下文，再撤销权限／释放 owner，避免 cleanup 后只剩空 LogContext。

### 2.2 对应修复

- **观察局部失败**：保留连接；有界 resnapshot/resubscribe；成功后原子切换 snapshot+cursor+订阅，
  新快照可用之前只显示 stale reading，不开放写权限。失败不可拖垮其他 workspace。
- **传输失效**：新连接重握手、校验 pinned BackendId、协商版本／能力、获取当前 daemon service，
  然后重新 acquire workspace 和观察。旧连接的 pending 结果通过原 owner 核对，不能转成失败后重发。
- **背压**：保留 bounded queues 与明确 resync；使控制／探活不被大量输出永久饿死，控制也要有界。
  记录队列水位、屏障发送结果和延迟后再判断分流／批处理，不直接扩大内存阈值掩盖问题。
- **超时／协议故障**：使用覆盖排队、写入、等待的总 deadline 和取消；不要把 130 s 统一改大。
  具体默认值由原操作语义和故障测试确定，探活必须独立于阻塞 resnapshot。

## 3. 单 daemon Link owner 与连接状态

复用 `docs/plans/11-10-quic-direct-remote/tasks/06-client-link.md` 的 transport-neutral
BackendLink 方向，先承载当前 Unix，再接 QUIC；不写第二套 link/retry/epoch 管理。
连接机制属于 client IPC/link，业务观察属于 workspace owner，进程管理仍属于 daemon-manager。

### 3.1 健康是多个维度，不是一个 connected bool

- LinkReachability：offline / dialing / authenticating / live / suspect / backoff / blocked。
- BackendReadiness：unknown / bootstrapping / ready / incompatible。
- ObservationHealth：stale / subscribing / live / resyncing / unavailable（每个 workspace 独立）。
- PendingOutcome：pending / known / unknown（每个原始操作独立）。
- ManagedRuntimeStatus：只能由授权管理通道提供；business link 失联不推导 runtime dead。

用户手动 offline/cancel/remove 是终止条件；禁止旧回调把新选择或新 generation 覆盖掉。
恢复完成必须同时满足身份、bootstrap、所需 workspace 和订阅边界，Pong 不代表 UI 可操作。

### 3.2 心跳与保活

参数、probe 状态机、拥塞判别、兼容性和实验以 [heartbeat.md](heartbeat.md) 为唯一来源。
每 backend/link 独立 owner，单 reader 分派 Pong；不依赖 UI 可见性，不为每 session 创建心跳。

重点约束：client 大请求持 writer 锁、daemon 同步 route 和共享 FIFO 均可能阻塞现有 Ping/Pong。
必须先有 bounded control admission 与安全分片调度，不能简单加 timer 后用缺 Pong 误判进程死亡。
有有效业务入站时，缺 Pong 只表示心跳／控制路径降级；没有任何有效入站且连续 probe 失约才判失联。
控制 Pong 不能证明独立 PTY lane、workspace 观察或后台内容最新；休眠／旧 peer／QUIC timeout
分别处理。正常心跳不逐条 INFO，不重启 daemon、不重发业务操作。

### 3.3 恢复算法与不可重放边界

1. 冻结失败 generation 的作用域和原因；撤销相应权限，保留草稿、读取快照和原始 receipt owner。
2. 在预算内退避；只对临时可达性错误自动重连。认证、身份不符、协议不兼容转 blocked，需用户处理。
3. 重新握手并验证 BackendId；不因同 socket/IP 改投另一个 backend 而自动接受。
4. 比较 daemon ServiceId；控制 daemon service 和 workspace service 分开保存，二者 epoch 不能混用。
5. 无论是否同 epoch，新 connection-scoped grants／leases 都重新 acquire；epoch 变化额外使旧
   service scope 全部失效。刷新 caps/catalog，不能复用旧 authority。
6. cursor 属于精确 workspace service。只有协议与 owner 支持时尝试 resume；过期／缺口／epoch
   变化时用全量 snapshot + subscribe。原子投影，明确 stale/resync，不能拼接不连续事件。
7. 对已发出的业务操作只用原 identity 查询 outcome；当前 peer 不支持查询或证据过期就保持 Unknown。
   发送、权限决定、session close、文件保存、创建、Git mutation 均不得自动重放。
8. PTY 按 daemon-issued terminal identity 重新 attach，验证映射／cursor；遇 gap 重置 parser 并使用
   已有 replay prelude。不是重新启动 shell/agent，更不重放输入字节。
9. 所需观察就绪后恢复该 workspace 的有效控制；其他 workspace 与 pending Unknown 单独报告。

## 4. 多 daemon：profile、backend 与 workspace 不混用

2026-11-16 用户调整当前交付：remote daemon 尚未就绪，先完成注册流程。实际新增
`daemon_profiles` catalog／CLI／显式选择与本机 attach-only 验证；远程仅保存配置并报告
Unsupported。以下完整多 backend owner、UI 和路由仍是后续目标，不是注册流程已实现的保证。

### 4.1 身份与数据

- ProfileId：用户配置／显示身份；持久记录 endpoint、预期 BackendId、rights、credential reference、
  显示名与显式连接意图；不存 token/private key。建议沿用 manager 提案的 `client/daemon-profiles-v1.json`。
- BackendId：稳定的业务身份，不能以 socket 路径、IP、显示名或 profile 排序替代。
- LinkGeneration：本地连接 incarnation，所有异步完成都携带，防旧连接响应覆盖新连接。
- ServiceId：backend + epoch；daemon service 与 workspace service 分域。
- WorkspaceKey：backend + workspace；沿用当前实现，session/terminal/editor/draft/cache 路由必须完整。

先将 profile resolve/authenticate，再绑定 backend owner。推荐同一 BackendId 的重复 profile
默认不建立第二个隐式可写 owner：显示别名／重复配置并请求显式选择；不同权限/credential 不能
静默合并授权。连接前因身份未知产生的临时 owner 必须在绑定后安全归并／拒绝，不抢占现有 owner。
registry 原子写入、版本校验与权限保护；增加／修改 endpoint 不自动接受新 identity。

### 4.2 owner 与 API 责任

目标：`ConnectionRegistry` 持有 profile 配置与 backend 索引；每个 `BackendConnection` 自己拥有
link、control、bootstrap、重试预算、workspace controllers 和 lane；UI 只消费状态和提交显式意图。
名字是方案草案，不是现有导出 API。

- 不把已有单个 Worker 外面简单包 HashMap：需要拆开全局选择状态、backend 局部状态与 workspace
  retained owner；当前 terminal registry/current、editors、snapshots、drafts、close/creation receipts
  均要逐项审计路由，不让一次 fail 清空所有 backend 的资源。
- 每 backend 串行化生命周期变更；全局协调器只管索引／预算，不持锁跨网络或磁盘 I/O。
- 前台 workspace 只影响渲染／优先级；已连接但未前台的 backend 继续受预算约束的保活和原始结果跟踪。
- 手动断开一个 profile 关闭它的观察和授权，不停止 daemon 上已接受的任务；管理 stop 必须是另一显式操作。
- 一个 daemon 卡住、版本不兼容、凭证失败或恢复预算耗尽不阻塞其他 daemon，也不能偷换当前选择。

### 4.3 资源和产品规则

建议初期每 backend 复用控制连接，workspace acquire 和 PTY output 延续当前多 lane 机制；
「一个 daemon 永远只有一个 socket」不是目标。不同 lane 共享 pinned backend 绑定。

初版建议最多 8 个同时在线 backend（配置可多于此数，超出排队／显式离线），最多 2 个并发握手；
确切资源上限在压力测试后冻结。queue、待决请求、快照、订阅和重试均有 per-backend 及 global 预算，
不能把当前 64 workspace slots 直接乘每个 profile 而不做容量分析。

UI 需要 host/profile badge、每 backend 独立状态／重试入口、workspace stale 状态和 Unknown 操作入口；
不能在「任一 daemon 正常」时把全局标成全部正常，也不为每次心跳失败弹 toast。
跨 daemon 文件复制、session 迁移、任务转发不在本次范围。

### 4.4 非前台会话同步

[background-sync.md](background-sync.md) 定义 backend 轻量状态流、Hot/Warm/Cold 内容分级、
窗口隐藏策略、watermark、缓存预算和返回前台补齐。心跳在线不等于会话同步。
现有 workspace subscription 会携带完整 session 内容，没有全 backend metadata-only 订阅；
需要明确的受授权聚合接口和 byte-bounded 内容读取扩展，不能以订阅所有 workspace 或全量轮询替代。
后台同步不 mark-read、不启动冷会话、不领取额外 responder/recovery authority。

## 5. 日志：具体但不泄密

遵守 `crates/logging/README.md` 和当前静态 schema facade，不启用 raw tracing 格式化或
`Display/Debug` 错误直出。单事件最多 24 fields，label 采用有限枚举，文本上限和队列预算保持原契约。

### 5.1 事件清单与文案

下列为待冻结的 schema 名称；改名前更新 inventory、测试和任何消费者。一次故障的主事件只发一次。

| 事件建议 | 级别 | 固定英文文案 | 必要语义 |
| --- | --- | --- | --- |
| client.connection.established | INFO | Daemon connection established | lane、transport、generation、握手耗时 |
| client.connection.lost | WARN | Daemon connection lost; affected observations revoked | typed cause、scope、retryability；不是进程死亡 |
| client.observation.failed | WARN | Workspace observation unavailable | cause、stage、link_state、snapshot_age_ms、recovery |
| client.observation.resync_started / resync_completed | INFO | Workspace observation resynchronization started / completed | trigger、cursor 状态、耗时、成功边界 |
| client.connection.retry_scheduled | INFO | Daemon reconnection scheduled | attempt、delay_ms、budget_remaining |
| client.connection.recovered | INFO | Daemon connection and required observations restored | downtime_ms、epoch_changed、outcomes_unknown |
| client.connection.blocked | ERROR | Daemon reconnection requires user action | auth/identity/compatibility，下一步类别 |
| client.connection.retry_exhausted | WARN | Daemon reconnection budget exhausted | attempts、elapsed_ms、next_action=manual_retry |
| client.request.outcome_unknown | WARN | Operation outcome unknown; automatic replay prevented | operation_kind、cause、reconcile 状态 |
| client.ui.notification.queued / deduplicated | DEBUG | UI notification queued / duplicate suppressed | 原因事件的本地 incident ref、类别、队列结果 |

`queued` 表示入队，不表示已显示；若需要 displayed 必须在真正呈现边界另记。
恢复成功之前不能发 recovered。UI 通知不再把同一失败二次记 ERROR；真正 UI 渲染故障单独定义。
`worker_failed` 不再用于普通观察断开；若保留，限定真正 worker panic／异常退出。

建议普通故障文案：
- 「工作区实时更新已中断，最近一次读取仍保留；正在重新同步。」
- 「与此主机的连接已断开，正在重连；已接受的任务可能仍在运行，不会自动重发操作。」
- 「主机身份与保存记录不符，已停止自动连接。请核实主机配置。」
- 「连接恢复，实时观察已同步；仍有操作结果待核对。」

文案只能声称当前确实存在的恢复行为；P0 尚无自动恢复时应提示显式重新连接／选择。
UI 消费 typed message key + safe parameters，不直接展示底层错误文本或使用路径当 host 名。

### 5.2 关联与字段边界

- LogContext 携带 run-local 的 profile/link/service/workspace/request/observation 安全引用；
  `generation`、attempt、时长、水位、错误枚举、受审查的 OS errno 可作字段。
- daemon service、workspace service 分别派生引用；scope 与字段不能超过 schema 上限，按事件选用。
- 当前 run-local HMAC ref 不可跨 client/daemon 比较。若需精确跨进程关联，新增经过审查的随机
  diagnostic connection id，在握手协商传递、双方记录；不得复用 auth token、稳定设备 ID 或业务 ID。
  旧 peer 不支持时明确无跨进程 ref，不能用相同数字 generation 冒充关联。
- 正常连接结束写 INFO；意外订阅丢失／barrier 投递失败／writer 错误在 daemon 默认日志中可见。
  现有 DEBUG-only `subscription_loss`、`resync_barrier` 不够支持生产定位；记录局部队列与阶段证据，
  不把每次正常 workspace release 提升成告警。
- 原始 error、endpoint 全路径、token、命令、prompt、文件内容、stdout/stderr、env 值都不进入常规日志。
  不允许用「更详细」为理由绕过安全 schema。
- 正常心跳不刷日志。可重复非终结 WARN 才可用 advisory；连接终结、恢复完成、blocked、Unknown 等
  关键边界不能通过当前 `with_advisory_limit()` 合并掉。UI toast 去重与故障事件去重不是同一个 key。
- 增加构建来源的受审查字段（版本、build profile、可用时 source revision／artifact revision），区分
  当前源码与用户运行包；不把整个 dirty diff 或本机路径写入构建信息。

## 6. 推荐改动地图

| owner | 改动职责 |
| --- | --- |
| apps/octarium-client/src/ipc/remote.rs、remote/reader.rs、remote/subscription.rs | typed close、probe generation/deadline、解码失败分类、pending Unknown |
| apps/octarium-client/src/ipc/backend.rs | resync cause、可取消 deadline、原子观察替换、局部失效 |
| apps/octarium-client/src/ipc/control.rs、ipc/workspace.rs | pinned identity、service 域、重新 acquire 与 outcome owner |
| apps/octarium-client/src/nsh/runtime.rs、runtime/lifecycle.rs、workspace.rs、projection.rs | 状态与权限撤销、backend 隔离、显式／自动恢复意图，保持 UI 非阻塞 |
| apps/octarium-client/src/logging.rs、nsh/ui/notifications.rs | schema、scope、typed UI 文案、通知日志去重 |
| apps/octarium-daemon/src/ipc/connection.rs、src/logging.rs | 背压／barrier／writer 的生产可见原因与关联 |
| crates/daemon-manager | registry 与管理权限复用；不接管 UI 观察或业务重试 |
| crates/api、crates/wire、daemon backend/service catalog | 授权 metadata index、独立 service/cursor、snapshot/resync、bounded content range；不隐式开启 runtime |
| client sync owner、crates/ui/ui-message、NSH window visibility/read-ack owners | 分级下载、完整路由与 watermark、bounded cache，保留 draft/native/receipt custody |
| crates/protocol、crates/wire、crates/transport、crates/quic | 仅在 nonce/capability/关联或 transport deadline 确需时扩展，先审兼容性 |

当前协议和 payload baseline 为 protocol 4/4、schema 12/12；不要照旧计划里的历史数值新增
不兼容帧。heartbeat、correlation 和 close-reason 扩展都必须先定义协商／旧 peer 行为。
