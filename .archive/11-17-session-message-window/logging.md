# 消息窗口与历史会话日志

状态：本批已合入并完成定向验收（2026-11-18）。主 session 负责事件设计、级别、审阅和合入；Flash 只执行已确定的改动。此次恢复消息窗口管理，不继续单独排查暂时无法复现的重复问题，也未重启 client/daemon。此状态仅适用于日志批次，不代表消息窗口计划或 P1／B5 关闭。

## 方法与边界

复用 `octarium-logging` 的静态 `EventSpec`、枚举标签、数字字段和 run-local HMAC 关联引用。UI controller 显式接收可选 `Logger`；daemon 沿用进程持有的 Logger，并为每个订阅捕获不可变的日志上下文。未注入或被过滤时，不改变业务行为；日志不重试业务操作、不做同步文件 I/O。

不记录消息正文、thinking、历史条目 ID、游标、view token、文件路径、凭据、原始错误、协议 JSON、payload Debug 或正文指纹。service/workspace/session/request 只写脱敏引用；这些引用仅在同一 logger 实例内可关联，不能假定 UI 与 daemon 的引用相同。跨进程排查结合各自 service epoch、revision 和订阅阶段，不能把日志引用当成业务身份或授权。

## 位置、事件与级别

### UI：历史窗口 owner

实现位置：`crates/ui-sessions/src/controller/history.rs`，事件与上下文放在其正常子模块 `history/logging.rs`。注入从 `apps/octarium-client/src/logging.rs` 经 `nsh/runtime/lifecycle.rs`、`SessionInboxInit` 到达 worker 内的 `HistoryPager`。不在虚拟列表逐帧渲染或 token reducer 中打日志。

| 位置 | 事件 | 级别 | 字段 / 频率 |
| --- | --- | --- | --- |
| 首次建立 lane / 服务或 incarnation 替换 | `ui.history.lane.opened` / `ui.history.lane.replaced` | INFO | incarnation、lane identity；替换原因有限枚举 |
| 分页请求真正被 backend 接受 | `ui.history.page.requested` | DEBUG | tail/older、pages、entries、page revision；loading/exhausted no-op 不输出 |
| 分页通过现有校验并安装 | `ui.history.page.installed` | DEBUG | 收到/保留条目数、source/scanned bytes、pages、revision、has_older；不重新序列化正文计算大小 |
| 查询提交、完成或页面接纳失败 | `ui.history.page.failed` | WARN | request/poll/adopt/unexpected_result、有限 error code；可恢复异常，可按现有 advisory 限流 |
| 窗口结构变化后投影 | `ui.message_window.projected` | DEBUG | namespace、source/stream revision、pages、entries、顶层 rows、join/missing；仅结构摘要改变时输出，不以 stream revision 为触发条件 |
| 拼接出现 Invalid / Retained / missing | `ui.message_window.join_degraded` | WARN | join 与 missing；同一状态不重复输出，不能据此丢弃内容或重发请求 |
| 接受 JumpLatest | `ui.message_window.jump_latest` | INFO | 导航序号、旧 namespace、释放前 pages/entries；动作成功后输出 |
| Follow 模式实际改变 | `ui.message_window.follow_changed` | DEBUG | following、导航序号；不记录每个 viewport/pixel 意图 |

这里没有已确认的 UI 终止故障边界，因此不为了凑级别新增 ERROR。`ui-sessions -> octarium-logging` 是明确批准的单向机制依赖，需同时更新现有架构依赖白名单；不允许 UI crate 反向依赖 client/daemon。

### daemon：快照、投递、恢复边界

实现位置：`apps/octarium-daemon/src/ipc/connection/subscription.rs`；事件和 per-subscription 日志观察器放在 `src/logging/subscription.rs`。观察器捕获 service/workspace 和经 connection origin 限定的 subscription 脱敏引用，不能把数字订阅 ID 当跨连接唯一身份。

| 位置 | 事件 | 级别 | 字段 / 频率 |
| --- | --- | --- | --- |
| 初始快照成功交给 writer 后 | `daemon.subscription.opened` | INFO | metadata/windowed/full、revision、sessions；失败不能写成功事件 |
| 初始快照不能交付 | `daemon.subscription.snapshot_failed` | WARN | 有限 delivery 原因；保留现有 writer 的终止所有权 |
| update 交付成功且 patch baseline 已 commit 后 | `daemon.subscription.update.delivered` | DEBUG | revision、有限 event kind、累计/本段成功计数；首次及至多每秒一次，无定时线程 |
| poll/表示/投递/lag 导致必须 resync | `daemon.subscription.resync.requested` | WARN | poll_failed/window_unrepresentable/update_unrepresentable/delivery_lost/hub_lagged；一次恢复边界只输出一次 |
| resync barrier 实际交给 writer | `daemon.subscription.resync.delivered` | INFO | revision、原因；不是客户端完成恢复的证明 |
| unsubscribe/stop 取消恢复 | `daemon.subscription.resync.cancelled` | DEBUG | revision、原因；不关闭 lane，不记 ERROR |
| 恢复 barrier 本身失败 | `daemon.subscription.resync.failed` | ERROR | revision、原因；在现有 close 分支输出，不在重试循环内输出 |

`Busy` 是短暂锁竞争，沿用现有重试，不逐次输出 WARN。不能提前推进 `last_delivered`，不能把编码失败当成功，不能为了日志额外读取历史、启动 runtime 或改变重同步/关闭逻辑。

## 使用方式

- 日常配置默认保留 INFO／WARN／ERROR；正常分页和投影的 DEBUG 不在日常日志中刷屏。
- 开发配置 `OCTARIUM_LOG_PROFILE=development` 开启 Octarium DEBUG。也可以在下一次正常启动时使用窄范围过滤：
  `OCTARIUM_LOG=warn,octarium=info,octarium::ui::history=debug,octarium::daemon::subscription=debug`。
- UI 的 `octarium::ui::history` 属于现有 `ui_performance` 临时诊断范围；daemon 的新订阅 target 不属于现有 `sessions`／`wire` 范围，不能假定仅开启这些临时范围就能收到订阅 DEBUG。此次不修改全局诊断范围定义。
- 配置由各可执行程序在启动时捕获，本文不意味着已改变正在运行的进程或授权重启。需要排查时应分别取得 UI 与 daemon 的日志；INFO barrier delivered 只代表 writer 接受，不能解释为客户端已经重订阅或完成渲染。

## 验收

1. 静态 inventory 唯一、字段合法；JSONL 验证事件名与 DEBUG/INFO/WARN/ERROR，`invalid_fields == 0`。
2. 使用带 SECRET 正文、路径、游标、view、错误字符串的 fixture，检查 JSONL 和文本均不包含这些值；同一 run 的 service scope 稳定，epoch / connection origin 改变后关联引用改变。
3. UI 的真实 pager 调用路径覆盖请求、安装、接纳失败、投影、JumpLatest；重复同结构投影和 stream-only 变化不刷屏。无 logger 与关闭过滤时现有分页、namespace、行与导航行为不变。
4. daemon 的真实 EventHub / writer 恢复路径覆盖 delivered 与 cancelled；ERROR 只对应恢复失败。更新采样使用注入时间的确定性测试，不能 sleep 验证采样。
5. 每个受影响包执行 `cargo ck` / `cargo ckt`，scoped nextest；client 的全库测试用 `scripts/test_client_daemon.py` 包装。运行架构依赖测试确认批准的新机制依赖；不修复无关图标、其他并行改动或原有工作区失败。
6. 主 session 先审阅隔离工作树差异与测试，再在逐文件基线一致时合入。实现后更新本文件状态和 `records.md`，保留仍未完成的窗口管理工作，不宣称 P1/B5 或重复问题关闭。

## 本批结果与限制

- UI 的 9 个事件与 daemon 的 7 个事件已接入上述真实 owner。UI 保留可选注入与关闭过滤时的行为等价；daemon 的成功投递日志位于 commit 之后，恢复日志不改变取消、重试或关闭所有权。
- 主工作区 `cargo ck`／`cargo ckt` 覆盖 ui-sessions、client、daemon，通过；ui-sessions lib **146／146**、daemon **97／97** 通过。ui-sessions 的严格 lib clippy 通过；daemon 的 all-target clippy 通过，但仍报告 Pi 既有的两处 redundant-field 警告。
- 初始 subscribe 的 opened／snapshot_failed callsite 和编码后 sessions 计数经过编译及源代码审阅，尚无完整初始订阅 E2E fixture。实际 EventHub＋Writer 的 update、delivered／cancelled／failed 恢复边界已有测试；不能把后者扩大为前者的覆盖。
- client 包装 nextest 为 395／396，单项重跑仍因 terminal navigation stalled 失败；完整串行 workspace 运行中的 client 为 396／396、3 项忽略。该间歇性结果未修复，也没有删除或放宽断言。
- workspace all-target check 通过；完整测试随后停在既存 ui-message → octarium-wire 未审查生产依赖。fmt 的 13 处差异不在本批文件；严格 workspace clippy 仍有 Pi 和其他并行 ui-terminal 改动的错误。rustqual 退出 0 但相对基线有新增 findings，整体门禁并非全绿。
- 没有修改正在运行进程的过滤配置、重启进程或执行真实 provider 请求。新代码需要后续正常构建、启动才会进入运行中的进程。详细命令、超时与验收结果见 [records.md](records.md)。
