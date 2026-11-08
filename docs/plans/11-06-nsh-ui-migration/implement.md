# 分阶段实施、验证与发布门禁

状态：NSH UI 各阶段待实施；现先实施 P0-B 的 Backend 职责收敛，不创建 NSH app、不升级依赖。
Backend 前置工作不代表 NSH／原生／多端验收通过；每个切片分别记录实现与验证证据。
各阶段是依赖顺序，不是工期承诺；原生终端、材质与多端打包结果未知，不能按组件数估算完成比例。

## 1. 阶段与退出条件

### P0 — 锁定基线与边界

已补 [2026-11-08 部分基线](baseline-2026-11-08.md)：当前源码／工具链已实测，
历史注册映射仅文档级核对；另补 [当前生产源码注册核对](source-registration-2026-11-08.md)，
纠正 Git／Working 旧映射。[T01–T10 回归证据](behavior-evidence-2026-11-08.md) 已实际执行 22 项代表性测试，
全部通过；不是完整覆盖率或 NSH 原生证明。性能、首发范围、完整测试与原生证据仍未齐备，以下不据此整项勾选。

- [ ] 记录 Octarium commit／dirty diff、NSH 精确版本／源码、工具链和目标 OS；核对当前远程重构进展。
- [ ] 保存生产任务路径、原测试、失败／ignored、原生待验项和 C01–C70 的注册状态。
- [ ] 确定首发范围：桌面功能等价要求、手机／Web 子集、是否需要真实桌面穿透材质。
- [ ] 在当前 GPUI 与预览记录真实内容的时间／内存／CPU／滚动／首屏基线；
  明确数据集、机器、字体、图像数量、流速和测量方法，再定每端性能预算。
- [ ] 决定中立状态的实际归属；不新建与旧计划重叠的远程、文件、Git 或终端服务任务。

退出：有可追踪的范围表、依赖图、当前失败清单和性能预算；提案数值不混写成生产契约。

### P0-B — 会话 Backend 职责收敛（GPUI／NSH 共用前置工作）

目标：减少“Backend 已持有业务状态，但后续推进或清理仍依赖某个 UI controller 存活”的流程。
执行、启动／停止、真实队列调度、历史和设置校验已经由 Backend 所有，不重复迁移。
业务状态归 `service`／`sessions`，daemon 提供认证连接身份与断线信号，`api`／`wire` 负责协议；
不是把 `ui-sessions` 整体搬入 daemon 可执行程序。对应 [行为复用](behavior-reuse.md) T01／T02／T03／T10。

| 顺序 | 切片／当前所有者 | Backend 边界与验收 | 进度 |
| --- | --- | --- | --- |
| B01 | 关闭准备生命周期；`controller/authority/close.rs` | 连接持有未提交 preparation；断线撤销其 fence，不自动关闭、不复活已拒绝 prompt。覆盖排队／等待 capture／已准备时断线、异连接不能 finish、旧 token 与重连隔离、已开始执行的 commit 继续 exact release。本地非连接调用保留原语义。 | 已实现；定向通过，全量门禁未绿（见下） |
| B02 | 队列恢复消费权；`controller/authority.rs::adopt_late_recoveries` | 明确多客户端 claim／稳定 transfer identity／匹配 ACK／断线重领；两客户端不同时导入。跨崩溃不丢不重复还需持久导入凭证或 Backend inbox，不能只加 claim 就宣称 exactly-once。 | B02-a 与同一客户端 namespace 的 B02-b 已实现、定向通过；独立客户端共享证明及未导入 Backend ledger 跨重启仍开放，全量门禁未绿（见下） |
| B03 | 权限 consumer 生命周期；`domain` guard 与 `RemoteBackend` grant | 最后一个真实响应者退出时撤销远端资格，重新获取使用新 epoch；连接仍在但 controller 失效、两客户端、断线／重连、旧决定均需测试。不得自动批准。 | 已实现；定向通过，全量门禁未绿（见下） |
| B04 | 输入投递策略；`input_policy.rs` | 评估共享纯策略或 Backend availability projection，最终命令仍独立校验；用户模式和草稿槽留 UI。 | 已评估：保留现有纯 UI 策略；定向 6 项通过，不新增 Backend projection（见下） |
| B05 | 补全与切换 agent；`panel/completion.rs`、`panel/settings/agent.rs` | `/` 发现允许启动 runtime；项目默认 agent 更新／新会话创建必须原子化。由 Backend 高层意图拥有完整流程，保留客户端呈现和旧结果过滤。 | 已实现；service／store／UI／真实 socket 定向通过，全量门禁仍单独记录（见下） |

B01 的断线与 commit 以 service 的执行准入为界：仍排队／等待 capture 的 commit 可被撤销；
已经进入执行的原始 commit 不因 EOF 取消。清理不能依赖公共 command 队列的空位、UI 重试或结果成功送达。
本切片只处理会话关闭，不将 workspace release 或普通 mutation 隐式变成可撤销工作。

保留客户端：面板／Dock／焦点／滚动／折叠、本地草稿与失败载荷合并、文件／剪贴板导入与预览、
用户确认、snapshot cursor／旧结果过滤／重订阅、原始回执观察、渲染预算与缓存回收。
B02 中 flush editor、选择草稿槽和合并文本／每个图片 occurrence 也必须留客户端。

退出：每项先有 service 确定性测试，再有真实 socket（fixture agent）断线／多客户端证据；
更新适用契约和 crate README。未执行项继续开放；不把 B01 完成写成 B02／B03 或 NSH 已完成。

#### 已批准的产品决定（2026-11-08）

用户批准此前列出的三项决定：

- B02 允许未发送文本、原始编码图片及导入凭证在客户端本地持久化。
  payload 与 receipt 必须同事务提交，提交成功才 ACK；保留／清理沿用已接受的生命周期规则。
  普通面板关闭、controller 替换、workspace release 不视作丢弃草稿；发送后清空 payload 不得抹掉防重复凭证。
  先实现同一本地 namespace 的重建／进程重启恢复，不隐式开启跨客户端同步或共享。
  Backend 重启前未被客户端导入的 ledger 载荷仍需单独持久 custody，不能据此标记为已保证。
- `/` 补全发现可以启动 runtime，执行由单一 Backend 高层意图持有。
- 更新项目默认 agent 与创建新会话必须原子化；不得用两次独立提交加补偿冒充原子事务。

批准不是验收证据；以上持久化及 B05 功能仍须分别完成故障、重启与真实连接验证。

#### B01 实现与验证记录（2026-11-08）

- `api::SessionCloseOwner` 是 host-local 撤销身份，不是新的 wire 字段；可选
  `Backend::session_close_command` 默认拒绝不支持的 custody，不静默退回无所有者 admission。
- daemon 在认证连接开始服务前登记 owner，EOF 时撤销；service 持有原始 completion、
  preparation 和已提交 release 的 owner，在 worker 内清除未提交 fence。
  无新增依赖、协议版本或持久化格式，GPUI 关闭确认与草稿仍留客户端。
- 新增确定性测试：API 2 项、service 6 项、真实 socket 2 项，全部通过。
  socket 测试显式关闭真实 Unix transport；`RemoteWorkspace::shutdown()` 只是释放观察，不能充当 EOF。
- `cargo nextest run -p octarium-api --lib`：21 通过；
  `cargo nextest run -p octarium-service --lib --no-fail-fast`：494 通过、2 失败；
  `cargo nextest run -p octarium-daemon --no-fail-fast`：84 通过、2 失败、3 跳过。
  新增 B01 测试均包含在这些运行中。
- service 失败为原生 history watcher／refresh 通知超时；daemon 失败为两项 PTY 测试，
  当前外层 dispatch 未注册已有的 `pty.mapping` handler。失败路径不在本切片改动范围，
  未修改测试、静默跳过或据此声称原生 watcher／终端已验收；没有干净基线对照，不能宣称已证明历史基线失败。
- 根 README 门禁已执行：`cargo check --workspace --all-targets --locked --offline` 与
  `cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings` 通过。
  `cargo fmt --all -- --check` 报告 65 个本切片外文件差异，未批量重排其他工作；本切片 Rust 文件已格式化。
  `cargo test --workspace --all-targets --locked --offline -- --test-threads=1` 未通过：
  daemon 的 `files::daemon_native_watch_reports_change_and_rejects_uncontained_directories`
  报 `native daemon watch timed out`；此前 `backend_events` 16 项全部通过。
- 源码入口：[API owner](../../../crates/api/src/session_close.rs)、
  [service custody](../../../crates/service/src/close_ownership.rs)、
  [service tests](../../../crates/service/src/tests/close_ownership.rs)、
  [socket tests](../../../crates/client-daemon-tests/tests/backend_events/close_ownership.rs)。
  [exact-release 契约](../../spec/workspace/workspace-switch-contract.md) 与 crate README／代码索引已同步。

B01 的定向语义已验证，工作区全绿与 NSH UI／原生平台验收仍未达到。

#### B03 实现与验证记录（2026-11-08）

- `domain::PermissionConsumer` 将外部 lease 绑定到真实响应 guard 的最后退出；注册失败不发布
  interest，撤销后旧 guard 不影响新 epoch。客户端串行控制 worker 等待旧 grant 的匹配 release ACK
  后才获取新 grant；析构只入清理队列，注册／释放不确定时关闭连接，由 daemon EOF 回收。
- command 入队时捕获精确 grant，daemon 验证认证 origin／workspace／grant。
  `api::PermissionDecisionOwner` 是每个 grant 独立的 host-local 撤销身份，service 在 publication、
  初次发送及未发送重试时验证；别的客户端保持 aggregate epoch 也不能延续已撤销 grant。
  已取得 receipt 的决定保留原 completion 和 no-replay custody，不撤回、不重发、不自动批准。
- wire schema 升至 5，阻止旧 daemon 静默忽略响应权限字段；schema／bootstrap 拒绝显式关闭
  reader 的 socket clone。没有新增依赖、持久化格式或 NSH app。
- 定向 nextest：API owner 1 项、domain consumer 5 项、service permission 11 项、ACP permission
  2 项、headless client 4 项、wire envelope 1 项、daemon 真实 socket 3 项，全部通过。
  socket 包括两客户端隔离、270 次最后 guard 释放（超过 256 grant 上限）、EOF／重连拒绝旧 token；
  client 直接检查 release ACK 前无 acquire 帧。ACP 测试证明新 epoch 不批准旧请求。
- 后续调用链审查发现同步权限注册仍会阻塞前台 bootstrap，已改为保留
  `api::PermissionConsumerRequest` 的非阻塞路径；validated bootstrap 在注册 pending 时继续观察，
  只有验证后的 guard 才提供响应资格。注册中取消、结果完成但未领取、关闭／workspace release／
  terminal observation failure 均撤销 interest；普通 resync 保留 pending 或已获 guard。
  同步工厂仅保留给明确允许阻塞的兼容调用，不再用于 UI。worker 的显式 Stop 结束自持 sender 生命周期。
- 异步增量验证：API pending request 1 项、headless client permission socket 7 项、UI 生命周期／
  bootstrap refusal 4 项通过；扩大回归为 API 全库 24 项、headless client 全库 28 项、typed client／
  recovery／bootstrap 25 项、daemon permission socket 3 项通过。socket 直接验证注册等待时取消、
  completed-but-unclaimed Drop、shutdown 迟到 grant，以及 release ACK 前无 replacement acquire 帧。
  当前异步调用链只读复审无确认问题；LSP 无诊断，但 7 个路径仅 2 个确认 clean，5 个未确认。
- 只读审查发现的 schema 拒绝 reader 泄漏和 ACK 排序测试证据不足均已修复并增加回归。
  适用会话契约及 API／domain／service／wire／client／daemon／ui-sessions README 已同步。
  最新 workspace check／全 feature clippy 通过；47 个本切片 Rust 文件定向 fmt check 与
  `git diff --check` 通过。根 fmt 仍有 63 个范围外文件差异，未批量重排其他工作。
  增量日志见 `/tmp/octarium-b02-validation/async-permission-*.log`。
- 根 README 门禁：workspace check 和全 feature clippy（含 all-targets、locked、offline）通过。
  `cargo fmt --all -- --check` 报告 64 个本切片外文件差异；本切片 21 个 Rust 文件定向格式化，
  `git diff --check` 通过，未全量重排其他工作。
- workspace test 首次运行 420 秒达到执行时限；后续完整运行取得失败结果，不能标绿：
  `octarium-terminal-agents` 的 `node_tests::observer_javascript_regressions` 报
  `Node observer tests failed (timed out: false)`，该 Rust binary 为 72 通过、1 失败。
  内层 Node 测试为 7 通过、5 失败，报 `observer did not publish expected native state`；
  没有干净基线对照，不能据此断言预存失败。原始日志：
  `/tmp/octarium-b03-validation/{fmt,check,clippy,test,test-complete}.log`。
- 源码入口：[API pending request](../../../crates/api/src/permission_consumer.rs)、
  [API custody](../../../crates/api/src/permission_decision.rs)、
  [domain guards](../../../crates/domain/src/session/permission/consumer.rs)、
  [client control lane](../../../apps/octarium-client/src/ipc/backend/permissions.rs)、
  [service tests](../../../crates/service/src/permissions/tests.rs)、
  [socket tests](../../../crates/client-daemon-tests/tests/backend_events/permission_ownership.rs)。

B03 定向语义已验证；B02 的持久导入证明与 B05 实现继续开放。B02／B05 产品决定已批准，
不代表实现验收；NSH UI／原生验收仍未达到。

#### B02-a 实现与验证记录（2026-11-08）

- `api::QueueRecoveryConsumer` 独立于 permission responder；host-local
  `QueueRecoveryOwner` 贯穿 admission／worker，普通无 owner 的恢复命令拒绝执行。
  snapshot 只发现 transfer；correlated claim 返回权威载荷和稳定 token，ACK 精确匹配
  transfer／consumer／token。同 consumer 重试沿用 token，其他存活 consumer 得到 `Busy`。
- daemon 将消费权绑定到认证 origin／workspace／grant；显式 release 与 EOF 先撤销再确认，
  service maintenance 回收未 ACK 的撤销 claim，不依赖公共 business queue 空位。
  wire schema 升至 6，拒绝缺少 claim/token 语义的旧 peer；无新增依赖或持久化格式。
- client 注册通过独立串行控制 lane 异步进行，立即返回 pending consumer，命令以 `Busy`
  参与 controller 的有界退避，不在 UI drain 等待 socket IO。注册中 Drop 会撤销最终 grant，
  旧 release ACK 前不能获取 replacement；错误 registration／release ACK 关闭原连接。
- typed controller 保留原 request handle／correlation；claim 成功才 flush dirty editor，
  按原规则选择 draft slot，保留精确文本、空 caption 和每个 image occurrence。
  导入凭证在同一次 update 写入同一 `SessionResource`，围绕保留资源重建 controller 不重复导入；
  observation failure／close、workspace release 和 Drop 撤销 custody，普通 resync 不撤销。
  claim／ACK 使用 100ms 起、最大 3.2s 的退避；无订阅或无 session 不连续请求 frame。
- 定向 nextest：API consumer 1 项、service ledger／D6 4 项、headless client recovery 4 项、
  wire 深层 command／result roundtrip 等 4 项、UI recovery 6 项、daemon receipt projection
  3 项、真实 daemon socket 3 项通过。真实 socket 使用 opt-in fixture，等待生产 30 秒 clear
  deadline 后才释放原 receipt；验证重复 caption／3 个 image occurrence、两客户端争用、
  显式释放与真实 transport EOF 后重领、稳定 claim token、旧 token 拒绝、匹配 ACK 幂等，
  原 terminal receipt 不变，不重发 prompt／clear。注册中 Drop 的 socket 帧顺序另有 client 回归。
- 只读审查发现的 UI 同步注册阻塞已改异步并补回归；当前异步注册复审无确认问题。
  API／service／wire／client／daemon／ui-sessions README 与
  [late recovery 契约](../../spec/sessions/session-composer-transitions-contract.md#late-queue-recovery-custody) 已同步。
- 当前 workspace check（all-targets／locked／offline）与 clippy（再加 all-features、`-D warnings`）
  通过。根 fmt check 报告 63 个本切片外文件差异；47 个本切片 Rust 文件定向 fmt check、
  `git diff --check` 通过，未批量修改其他工作。
- 前一轮完整 workspace test 在 service 取得 500 通过、1 失败：
  `instrumentation_tests::direct_synthetic_application_keeps_local_detached_and_closing_semantics`
  在 `crates/service/src/instrumentation_tests.rs:623` 预期 2 条 applied trace、实际 1 条；
  单独 nextest stress 连续 8 次通过。该用例未运行 service maintenance，资源 timeline 断言已通过；
  logging 使用非阻塞 admission，存在观测丢弃路径，但当次日志没有 health counters，具体原因未证实，
  未修改断言或据此声称基线失败。日志为 `workspace-test-final.log`／`instrumentation-repro.log`。
- 异步权限注册修复后的最新 workspace test 已跑过 service 全部 501 项，在第 52 个 test binary
  `octarium-terminal-agents` 停止：72 通过、1 失败，失败为
  `node_tests::observer_javascript_regressions`，`Node observer tests failed (timed out: false)`；
  内层 Node 7 通过、5 失败，仍报 `observer did not publish expected native state`。
  后续目标不算已跑完。最新日志：`workspace-test-after-async-permission.log`。
- 另补跑 UI 全库 599 项：596 通过、3 失败，无跳过；失败为 transcript 的
  `raw_unknown_and_long_diagnostics_are_complete_without_disclosure`（`diagnostics.rs:31`）、
  `informational_rows_have_inline_content_without_standalone_title_lines`（`layout.rs:500`）、
  `tools_and_direct_information_share_icon_and_text_columns`（`layout.rs:742`）。
  已定位为 Unknown／Raw 信息行的 header／disclosure／icon slot 与测试预期不符，未修改无关呈现或测试；
  没有干净基线对照，不能宣称这些失败预存。B02 新增的 terminal bootstrap refusal 回归已修复并通过。
  wire 全库 31 项在此前补跑通过。日志目录：`/tmp/octarium-b02-validation/`，
  UI 最新日志为 `ui-library-after-async-permission.log`。整工作区门禁仍未绿。
- 源码入口：[API consumer](../../../crates/api/src/queue_recovery.rs)、
  [service custody](../../../crates/service/src/queue_recovery.rs)、
  [ledger tests](../../../crates/service/src/queue_reconciliation/tests.rs)、
  [client control lane](../../../apps/octarium-client/src/ipc/backend/recovery.rs)、
  [UI integration](../../../crates/ui-sessions/src/controller/authority.rs)、
  [socket tests](../../../crates/client-daemon-tests/tests/backend_events/recovery_ownership.rs)。

B02-a 只保证 service 存活期的独占 claim 与重领，不是整个 B02 完成。
一个 draft owner 导入后、ACK 前退出，另一个 owner 仍可能重领并再次导入；即使没有进程崩溃也有此边界。
独立客户端 namespace 之间仍无共享导入证明；未导入 payload 的 Backend 内存 ledger 也不保证跨 Backend 重启。
用户批准的同一客户端本地原子 draft/import receipt 已按下述 B02-b 接入；这不等于跨客户端 exactly-once。
此前瞬态草稿契约不授权新增落盘，本轮以用户已批准的客户端本地持久化决定为界。
generation 文件 draft store 仍不是 composer 草稿存储，不修改其格式、迁移或回滚路径。
采集时的调查与决策边界见 [部分基线](baseline-2026-11-08.md#6-继续实施前需明确的行为)。

#### B02-b 草稿接口归并记录（2026-11-08）

- 删除无生产 UI 消费者的旧同步 session port／内存实现，以及 `LocalBackendHost` 的
  分配、导出、candidate 传递和只验证旧 Arc 身份的测试脚手架；保留真实 rebind／release／recovery 测试。
- composer 只使用 [API 异步端口](../../../crates/api/src/session_drafts.rs)
  `SessionDraftPersistence`，由 client shell 注入
  [SessionDraftStore](../../../crates/store/src/persistence/session_drafts.rs)。
  IO、revision CAS 与 payload／receipt 原子文档不归 execution Backend。
- 原混合模块拆为 [共享 scope](../../../crates/store/src/persistence/draft_scope.rs) 与
  [文件适配器](../../../crates/store/src/persistence/file_drafts.rs)；文件草稿继续复用
  [DraftStore](../../../crates/store/src/persistence/drafts.rs)，不引入泛型统一存储或改变已有磁盘路径。
- 包级 `ck`／`ckt` 均通过；store 全库 226 项与 host 全库 110 项通过，覆盖 generation 迁移、
  回滚输入保留、重复启动、A→B→None→A、release／recovery，以及 durable store 的真实进程锁与 kill/restart。
  两种 draft adapter 都补充错误 workspace 的拒绝断言。日志在 `/tmp/octarium-draft-consolidation/`。
- UI 已接入后台 IO：启动先 hydrate，期间拒绝编辑／发送／附件变更；保留已接受的最新 editor intent，
  不以空 editor 覆盖加载的三槽文本／images。pending handle 注册 completion wake，并提供 100 ms 检查期限。
- import 冻结完整 payload 和 receipt 的同一事务，之前的 write 完成后再提交；不确定失败重试原 revision／
  原 payload，不以之后的编辑替换。只有已确认落盘的证明允许 ACK；清空／发送保留证明。
  store 返回的旧保留证明合并回资源，避免无变化重写和 close 永久等待。
- close 在 commit 前及 terminal receipt 后都等待当前草稿持久完成；bounded intake 有 lookahead 时不终结，
  替换 incarnation 不误删。关闭撤销含 in-flight claim 的 consumer，其他 session 以新 consumer 继续。
- 新定向验证：store 8 项通过（真实进程锁、kill/restart、已接受 write 不随 observer／port Drop 消失、
  mkdir 后目录及父目录 fsync 失败重试）；UI durable／hydration／typed-close 11 项通过，另真实磁盘 store
  与 controller 重建场景 1 项通过。该场景丢弃 ACK、重建资源和 IO worker、重新领取后不重复 text／images，
  ACK 前磁盘上已有 payload 与证明。受控 IO 测试还覆盖 earlier write／后续编辑、失败重试及 retained proof。
- 以上是同一客户端 namespace 的本地持久恢复证据；真实进程 kill/restart 覆盖 store，UI 重建测试不是
  整个桌面进程 kill 或原生 UI 验收。未声称独立客户端共享证明或 Backend 内存 ledger 跨重启。
  最新日志：`/tmp/octarium-b02-validation/durable-boundaries-{check,store,ui}.log`、
  `durable-real-store-{check,test}.log`；整工作区最新失败仍按前述记录，不因此标绿。

#### B04 评估与验证记录（2026-11-08）

- 保留 [`input_policy::resolve`](../../../crates/ui-sessions/src/input_policy.rs) 作为纯客户端策略。
  mode、draft slot 和本地阻塞状态是 UI 状态；capabilities 是 Backend 观察事实，不能凭未知值授权 queue。
  新增 Backend `sendable` projection 会重复组合这些事实，且不能替代最终命令的独立校验。
- 暂不为尚不存在的第二个 UI consumer 预建中立 crate。NSH 实际接入需要相同策略时，再以同一纯函数／测试
  抽取；不是复制草稿或 queue authority，也不移动编辑器、mode 选择或本地错误呈现。
- 定向 nextest：3 项 `input_policy::tests`、composer mode 对应 draft slot、Enter 的
  refusal／busy／empty／IME guard 共 5 项通过；service 的
  `unsupported_mutations_refuse_before_startup_draft_or_settings_changes` 1 项通过。
  这是现有策略与独立 Backend 校验的证据，不是 NSH 输入／原生 IME 验收。

#### B05 实现与验证记录（2026-11-08）

- 新 `DiscoverSessionCommands` 高层意图持有原始 completion、retained owner、完整 lease 与原始期限，
  覆盖 opening reads、启动／共享 attachment 和匹配 command inventory。`RuntimeAttached` 不是中间成功回执；
  UI 不再自行执行 EnsureRuntime → query。已 attached 的发现不依赖无关的 opening read 成功。
  未发送 mutex 竞争可在原期限内重试，已获得 receipt 后不重发；超时／retirement 结算原 outcome。
- 新 `CreateSessionWithProjectAgent` 在候选 agent、scope 和目录校验后，一次 backend document mutation
  同时提交项目默认值、新 membership、immutable owner 与 epoch，并冻结旧 legacy owner。
  普通 `CreateSessionInitialized` 不改项目默认；不存在先 `SetProjectAgent` 后创建或失败补偿路径。
  `SessionAgentDirectory`／`SessionRegistration` 的新增能力默认拒绝不支持的原子化，不静默降级。
- picker 直接调用异步原子创建入口；仅原始成功结果允许后续 metadata／Dock publication。
  source entity、group、workspace／service、navigation serial 和 closing fences 保留；晚到成功不复活已移动的源，
  也不重绑源会话或消费其文本／图片。local／remote 使用同一 production registration 入口。
- 定向 nextest：service 单意图发现 3 项、typed observer 1 项、UI 补全 15 项、wire 深 fixture 3 项通过；
  store 原子 registry 2 项、composed service 原子创建 2 项、真实 picker／晚到结果 4 项通过。
  service 验证原始 request／retained outcome、期限、foreign receipt／generation、retirement、零重复发送；
  原子创建验证一次 revision、旧 owner 不变、拒绝无 partial state、零 runtime startup。
- 真实认证 socket 1 项通过：创建 fresh dormant session 后，不发送 EnsureRuntime，直接用单发现请求启动并
  返回 exact lease；unknown agent 拒绝后 registry／默认值未变。fixture 补齐 `SessionIntent::DiscoverCommands`
  的响应路由；其原有 subagent discovery port 不等于该 session intent，首轮超时未混写成生产通过。
  日志为 `/tmp/octarium-b02-validation/b05-socket-tests.log`；其余 `b05-*.log` 保存编译与定向结果。
- wire 新命令是 additive vocabulary，沿用 schema 6；旧 peer 对未知命令必须拒绝，不退回 split calls。
  唯一新增依赖边是 service 的 `octarium-agents/test-support` dev dependency，用于真实 registry／directory 组合测试；
  未升级依赖版本、改变 backend document version 或创建 NSH app。原生／多端／性能验收仍开放。
- 源码：[发现 continuation](../../../crates/service/src/runtime_intent.rs)、
  [发现 receipt](../../../crates/service/src/inspection.rs)、
  [原子 registry](../../../crates/store/src/workspaces/api.rs)、
  [service 创建测试](../../../crates/service/src/tests/agent_creation.rs)、
  [真实 picker](../../../crates/ui-app/src/app/tests/selected_controls/agent_selection.rs)、
  [socket 测试](../../../crates/client-daemon-tests/tests/backend_events/session_commands.rs)。

### P1 — 高风险试验与响应式原型

隔离 NSH 原生入口，不导入整个 GPUI UI 依赖；锁定版本。
新 app／crate 的正式名称和 feature 切分在可运行最小依赖闭包后确定，不先把所有 UI crate 改名。

- [ ] 真实 Backend 会话：可变高虚拟 transcript、streamed Markdown／工具行、composer。
- [ ] 输入／IME：中日文 composition、Enter／Shift+Enter、触屏 Return、硬件键盘、拒绝／busy。
- [ ] 同一数据集实现 Compact／Medium／Expanded／Wide；反复旋转／缩放／开关辅助面板，
  保留 draft、scroll anchor、selection、queue、文件 buffer 和 exact child target。
- [ ] overlay：嵌套 modal／popover／sheet、焦点限制、topmost Esc／Back、恢复触发器与失效锚点。
- [ ] Dock：unsaved close、取消／拒绝、同 key 替换后旧 close、unknown leaf／saved-slot restore。
- [ ] 文件：source／preview、save-inflight-edit、冲突、canonical alias；不能只有静态 Editor demo。
- [ ] 终端：独立原生 grid／IME／输入／resize 小试验，明确 renderer 路线和功能差距。
- [ ] 材质：窗内背景与真实桌面穿透分开；macOS 原生宿主验证，GPUI 嵌入不计材质通过。
- [ ] 手机连接至少一个受控开发机：网络断开／恢复、后台挂起、凭据／权限失败可理解。
  远程安全 lane 尚未交付时可做受控测试适配，但不能据此开放公网或发版。

退出：以下“硬问题”各有通过证据或获批准的缩小范围：IME、滚动身份、close 前置准入、
文件保存、移动键盘与导航、远程认证／恢复。完整桌面替代还必须有终端方案。
材质失败可降级实底；不能降级身份、保存安全或 uncertain receipt 语义。

### P2 — 中立策略与 tokens 提取

- [ ] 按 T01–T10 逐项补纯测试，抽出 draft／input policy、panel identity／close、message projection、
  settings state 等；保留 feature 边界和单一所有者。
- [ ] palette／语义 tokens／布局快照与 NSH 样式适配分开；生产 GPUI 继续按现有契约运行。
- [ ] 中立客户端依赖闭包分别检查桌面、移动、wasm；无 GPUI 不等于跨目标已编译。
- [ ] `ui-syntax` Rope／Point、message SharedString 等工具包类型显式转换，不能隐藏在所谓中立 API 中。
- [ ] 同一 PR 更新适用契约／crate README／代码索引；不批量重写现有 view。

退出：GPUI 和 NSH 共享策略回归通过，没有第二个 draft／queue／setting／close authority。

### P3 — Shell、导航与会话首个完整切片

- [ ] C01–C18、C20–C31、C33：系统窗口／导航、workspace switch、会话阅读／发送与 picker。
- [ ] C19 沿用当前 WorkTimer／working_row 的真实状态来源，另验预览差距，不新增重复 Working 行；
  C32／C53 作为开发样例不进入产品导航。
- [ ] 桌面菜单／快捷键与触屏入口同源；手机列表 → 会话 → 辅助详情的 Back 路径完整。
- [ ] 断点、短屏、软键盘、connection 状态／错误、主题／大字作为首个切片验收条件，不延期补做。
- [ ] 每个迁移组件登记 A/B/C/D、T 编号、新 view、平台差异与证据。

退出：至少桌面原生与 iOS／Android 真机各一个代表设备完成真实会话任务；
不以浏览器 390px 截图替代手机验收。尚未具备真机／签名环境的项明确保持开放。

### P4 — 文件、子代理、设置与工作区恢复

- [ ] C34–C52：文件树／Editor／preview、子代理列表／详情／steer、设置与持久化。
- [ ] 桌面 Dock 的 tab／split／restore／close 与手机投影分开保存；未知 panel 无损往返。
- [ ] 文件图片／相对链接／Mermaid／syntax resources 单列差距和验收；不重复认证历史未验项。
- [ ] 终端按 T09 达到约定桌面等价；远程终端未交付时手机明确不开放而非假实现。
- [ ] 设置 live fan-out、hydration、flush／failure；window close 与应用退出都经原协议。
- [ ] C54–C58 只接现有授权功能和真实数据；桌面全窗口设置／扁平导航等变更单独批准。

退出：目标桌面功能对照表无未说明缺失；移动端子集边界与不支持原因可见。

### P5 — Git 与其他条件能力

- [ ] 按已有生产 Git 适配、Shell 挂载与 commit Dock 注册／打开路径逐项迁移验收，保留有效契约。
- [ ] C59–C70 区分已接入与未开放能力：保留 stage／unstage，C64 提交动作仍禁用，commit 页恢复仍待证据；
  不从 branch／worktree 列表推断 checkout／创建已交付，不新增未获授权的写操作。
- [ ] 补各尺寸 diff、长历史／路径与选择复制；恢复完整真实功能测试后才关闭条件门禁。

P5 可晚于首个手机会话版本；但不得让 UI 导航出现无功能承诺的入口。

### P6 — 分平台 beta、发布与 GPUI 退场

- [ ] 分平台构建／签名／安装／升级／卸载／首次运行；复用现有桌面发行规划而非换掉 UI 后丢弃产线。
- [ ] 手机后台被杀／重连、Web 刷新／缓存版本、host 不同版本／capability 缺失的兼容验证。
- [ ] 发布隐私／权限／远程执行说明；按产品实际形态复核商店政策，完成所需商店产物。
- [ ] 只有相应端通过门禁才声明该端 beta／可发布；不能一个端通过就称“多端已就绪”。
- [ ] 完整桌面替代通过后才修改默认入口、移除 GPUI UI 依赖；保留数据／偏好回滚验证。

## 2. 关键试验的失败处理

| 试验 | 必需事实 | 失败时允许的退路 |
| --- | --- | --- |
| IME／提交 | composition 不发送，事件只触发一次，不丢新编辑 | 修输入适配／上游；不能以更换快捷键掩盖桌面回退 |
| Dock 关闭 | application close 在移除前决定，旧事务不影响新实例 | 受控 tab／layout 或上游扩展；不足则阻止完整替代 |
| 流式列表 | 暂停阅读、prepend、换宽、重测、复制正确 | 自定义 transcript renderer；不能退为全量重建／强制滚底 |
| 文件保存 | edit revision、canonical alias、冲突与 stale 完整 | 保留 GPUI 入口或延后文件端范围，不能删掉冲突合同 |
| 原生材质 | 减少透明效果、深浅色、失活、resize 下可读 | 实底；真实桌面穿透需求未达时明确记录，不声称等价 |
| 终端 | 真实 PTY、IME、控制键、cleanup 正确 | 独立 native renderer／明确不开放手机终端；桌面替代仍被阻塞 |
| 移动后台／网络 | cursor 恢复、未知结果不重发、draft 不丢 | 暂缓该端发布，不伪装为一直在线 |

## 3. 响应式与交互验证矩阵

下列尺寸为逻辑点测试样例；还要覆盖每个断点前后 1pt、显示缩放和自定义大字。
设备像素分辨率不直接当布局宽度。

| 场景 | 必测内容 |
| --- | --- |
| 手机 320／360／390／430 宽 | 长中英文／URL、附件、queue、触控目标、页级返回；无根横滚 |
| 手机横屏与 <600 高 | composer 最大高度、键盘覆盖、短屏菜单、发送／停止可达 |
| 平板 768／820 竖向 | 单主视图、设置列表／详情、抽屉与硬件键盘 |
| 平板 1024／1180 横向 | 主＋辅助两栏；旋转／系统分屏后保留 exact object 与 scroll anchor |
| 桌面 1200／1440／1920 | 导航／多面板预算、拖拽／非拖拽等价动作、系统菜单、窗口 close |
| 桌面窄窗／浏览器缩放 | 自动收栏但不关 runtime；200% 字体可操作，无文字裁切 |
| iOS 真机 | 安全区、VoiceOver、软／硬键盘、交互收键盘、挂起／杀进程恢复 |
| Android 真机 | TalkBack、48dp 目标、返回／预测返回适配、IME、edge-to-edge、旋转／进程重建 |
| 浏览器 | Chromium／Firefox／Safari／移动 Safari 的输入、clipboard、权限、滚动与认证恢复 |
| 桌面原生 | macOS／Windows／Linux 键盘焦点、屏幕阅读器、显示缩放、系统外观与安装依赖 |

每条真实任务至少包含：正常、空、加载、拒绝／权限不足、失败、离线、unknown receipt、
只读、取消；深浅色、长文案、字体 fallback、减少动态效果／透明效果分别检查。
视觉验收记录静态截图，输入／焦点／滚动／关闭记录事件或视频证据，系统辅助技术单列。

## 4. 性能验收

不凭“原生”“细粒度响应式”承诺一定更快。P0 建预算，P1／P3／P4 在同一数据集对比：

- 长会话不同高度行、连续 token、折叠／展开、历史 prepend、图片与代码块混合。
- 滚动帧耗时分布／主线程停顿、首屏和切换时延、常驻／峰值内存、CPU／移动端耗电。
- window resize／字体缩放／键盘弹出时重测成本；不可见页面更新、订阅和图片缓存是否有界。
- 长文件、Tree／subagent 历史、diff 与终端同时存在时的资源竞争。

预算须记录端、设备、构建 profile、样本、基线和允许差异；未测不标通过。
若只有部分端满足预算，先收缩该端能力／实底策略或延后发布，不删除基线断言。

## 5. 执行与证据要求

实现内循环遵守仓库 AGENTS：`cargo ck -p <crate>`；触及测试再 `cargo ckt -p <crate>`；
scoped tests 用 `cargo nextest run -p <crate> --lib`，doctest 用 `cargo test -p <crate> --doc`。
不在每次编辑后跑整个 workspace／all-targets，不用 clean／release build 作为调试手段。
NSH UI 适配的 headless 测试与 GPUI harness 分开，复用事件／状态断言而非原 harness 类型。

代码交付前按根 [README](../../../README.md) 完成完整验证；跨目标额外记录实际 target 的
构建、原生窗口／真机和打包测试。无法运行的原生项保持开放，不把主机 cargo check 冒充多端通过。
纯文档切片检查内容、链接、编号和 diff；P0-B 涉及源码，必须执行对应 scoped tests 与交付前完整验证。
不能沿用之前文档合并或其他工作树的测试数字。

每个验证回执至少包含：commit + dirty diff、NSH 版本、OS／设备／输入法／字体比例、
命令／任务步骤、输入数据、实际结果、日志／截图引用、失败与未执行项、测试人员和日期。
已有历史通过数字不得搬来认证本轮工作树。

## 6. 发布门禁（每端独立签收）

- [ ] **macOS**：目标功能闭环、本地 Node／Pi 前提、权限／退出／物理清理、签名／notarization／安装更新。
- [ ] **Windows**：原生依赖闭包、本地进程／PTY／路径／watch、系统窗口、签名安装与升级。
- [ ] **Linux**：发行版／glibc／GTK／图形依赖、实底回退、IME／clipboard、打包安装与升级。
- [ ] **iOS**：安全网络 lane、凭据、真机输入与后台恢复、远程功能范围、签名／TestFlight／审核。
- [ ] **Android**：安全网络 lane、凭据、权限／键盘／生命周期、release 签名和目标 SDK；
  如上 Play，AAB／商店产线与政策验收，APK 不能代替该门禁。
- [ ] **Web**：浏览器 transport、认证／origin／会话安全、wasm 依赖闭包、Safari、部署与缓存版本兼容。
- [ ] **GPUI 退场**：目标桌面全功能与数据回滚通过，终端／文件／Dock／关闭无隐藏缺口，
  默认 NSH 入口获批准后才删除旧 UI 依赖；保留不可逆数据迁移的独立审批。

## 7. 交付与回滚

每阶段可独立合并：中立提取、NSH 适配、平台入口、测试证据分清，避免巨型框架替换提交。
GPUI 与 NSH 并行验证期间必须使用隔离测试配置／明确的单写者，不能让两个 app 同写同一 store。
持久 schema 保持可读和未知字段／leaf 无损；新增字段版本化。

回滚是恢复旧入口和兼容配置，不是删用户数据、回退 runtime 身份或自动重发未确定命令。
阶段未过可停在可运行切片；不把“文档已合并”写成“迁移完成”。
