# NSH 迁移实施与验证记录

> 状态：**历史**。逐轮记录保留当时结果；进展汇总见 [current-status.md](../current-status.md)，本页不认证当前构建。

按日期记录的切片交付与验证证据。本文件是**历史证据**，不是门禁：阶段范围、退出条件与发布门禁
在 [implement.md](../implement.md)，样式契约在 [design.md](../design.md)，行为与组件映射在
[behavior-reuse.md](../design/behavior-reuse.md)、[component-reuse.md](../design/component-reuse.md)。

新切片按同一格式追加（日期、改了什么、验证到什么、仍开放什么）；不要在此文件重述门禁，
也不要把它当作当前编译／测试状态——那以实际命令回执为准。

| 分组 | 内容 |
| --- | --- |
| P0-B | B01 关闭准备、B03 权限 consumer、B02-a 队列恢复、B02-b 草稿接口、B04 输入投递、B05 补全与切换 agent |
| P1 | 正式入口接管、原生只读入口、草稿发送、权限响应、结构化 transcript、统一样式、生产流式投影与原生阅读、Stop／队列返还／原生编辑、分组导航、图片草稿移除与发送、原生光标选择隔离、slash 补全 |
| P2 | 并行 crate 抽象分离首批（syntax／terminal／workspace navigation） |

## P0-B — 会话 Backend 职责收敛

### B01 实现与验证记录（2026-11-08）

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
- 源码入口：[API owner](../../../../crates/api/src/session_close.rs)、
  [service custody](../../../../crates/service/src/close_ownership.rs)、
  [service tests](../../../../crates/service/src/tests/close_ownership.rs)、
  `socket tests`。
  [exact-release 契约](../../../spec/workspace/workspace-switch-contract.md) 与 crate README／代码索引已同步。

B01 的定向语义已验证，工作区全绿与 NSH UI／原生平台验收仍未达到。

### B03 实现与验证记录（2026-11-08）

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
- 源码入口：[API pending request](../../../../crates/api/src/permission_consumer.rs)、
  [API custody](../../../../crates/api/src/permission_decision.rs)、
  [domain guards](../../../../crates/domain/src/session/permission/consumer.rs)、
  [client control lane](../../../../apps/octarium-client/src/ipc/backend/permissions.rs)、
  [service tests](../../../../crates/service/src/permissions/tests.rs)、
  `socket tests`。

B03 定向语义已验证；B02 的持久导入证明与 B05 实现继续开放。B02／B05 产品决定已批准，
不代表实现验收；NSH UI／原生验收仍未达到。

### B02-a 实现与验证记录（2026-11-08）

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
  [late recovery 契约](../../../spec/sessions/session-composer-transitions-contract.md#late-queue-recovery-custody) 已同步。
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
- 源码入口：[API consumer](../../../../crates/api/src/queue_recovery.rs)、
  [service custody](../../../../crates/service/src/queue_recovery.rs)、
  [ledger tests](../../../../crates/service/src/queue_reconciliation/tests.rs)、
  [client control lane](../../../../apps/octarium-client/src/ipc/backend/recovery.rs)、
  当时的 UI integration `crates/ui-sessions/src/controller/authority.rs`（已迁移，当前路线见
  [会话调用链](../../../code-index/flows.md#会话发送与观察)）、
  `socket tests`。

B02-a 只保证 service 存活期的独占 claim 与重领，不是整个 B02 完成。
一个 draft owner 导入后、ACK 前退出，另一个 owner 仍可能重领并再次导入；即使没有进程崩溃也有此边界。
独立客户端 namespace 之间仍无共享导入证明；未导入 payload 的 Backend 内存 ledger 也不保证跨 Backend 重启。
用户批准的同一客户端本地原子 draft/import receipt 已按下述 B02-b 接入；这不等于跨客户端 exactly-once。
此前瞬态草稿契约不授权新增落盘，本轮以用户已批准的客户端本地持久化决定为界。
generation 文件 draft store 仍不是 composer 草稿存储，不修改其格式、迁移或回滚路径。
采集时的调查与决策边界见 [部分基线](../research/baseline-2026-11-08.md#6-继续实施前需明确的行为)。

### B02-b 草稿接口归并记录（2026-11-08）

- 删除无生产 UI 消费者的旧同步 session port／内存实现，以及 `LocalBackendHost` 的
  分配、导出、candidate 传递和只验证旧 Arc 身份的测试脚手架；保留真实 rebind／release／recovery 测试。
- composer 只使用 [API 异步端口](../../../../crates/api/src/session_drafts.rs)
  `SessionDraftPersistence`，由 client shell 注入
  [SessionDraftStore](../../../../crates/store/src/persistence/session_drafts.rs)。
  IO、revision CAS 与 payload／receipt 原子文档不归 execution Backend。
- 原混合模块拆为 [共享 scope](../../../../crates/store/src/persistence/draft_scope.rs) 与
  [文件适配器](../../../../crates/store/src/persistence/file_drafts.rs)；文件草稿继续复用
  [DraftStore](../../../../crates/store/src/persistence/drafts.rs)，不引入泛型统一存储或改变已有磁盘路径。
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

### B04 评估与验证记录（2026-11-08）

- 当时保留 `input_policy::resolve`（`crates/ui-sessions/src/input_policy.rs`，旧路径）作为纯客户端策略。
  mode、draft slot 和本地阻塞状态是 UI 状态；capabilities 是 Backend 观察事实，不能凭未知值授权 queue。
  新增 Backend `sendable` projection 会重复组合这些事实，且不能替代最终命令的独立校验。
- 暂不为尚不存在的第二个 UI consumer 预建中立 crate。NSH 实际接入需要相同策略时，再以同一纯函数／测试
  抽取；不是复制草稿或 queue authority，也不移动编辑器、mode 选择或本地错误呈现。
- 定向 nextest：3 项 `input_policy::tests`、composer mode 对应 draft slot、Enter 的
  refusal／busy／empty／IME guard 共 5 项通过；service 的
  `unsupported_mutations_refuse_before_startup_draft_or_settings_changes` 1 项通过。
  这是现有策略与独立 Backend 校验的证据，不是 NSH 输入／原生 IME 验收。

### B05 实现与验证记录（2026-11-08）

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
- 源码：[发现 continuation](../../../../crates/service/src/runtime_intent.rs)、
  [发现 receipt](../../../../crates/service/src/inspection.rs)、
  [原子 registry](../../../../crates/store/src/workspaces/api.rs)、
  [service 创建测试](../../../../crates/service/src/tests/agent_creation.rs)、
  当时的真实 picker `crates/ui-app/reference/app/tests/selected_controls/agent_selection.rs`
  （GPUI 参考源码已移除，仅在 Git 历史中）、
  `socket 测试`。

## P1 — 高风险试验与响应式原型

### 正式入口接管记录（2026-11-08）

- 将原 NSH 模块物理搬入 `apps/octarium-client/src/nsh/`，`src/main.rs` 仅调用 `nsh::run`；
  不使用跨目录 `#[path]`、复制源码或创建反向 client 依赖。
- client 默认 feature 为 `nsh`、默认 binary 为 `octarium-ui`。旧 GPUI composition 仅由
  `--no-default-features --features ui --bin octarium-ui-gpui` 显式启动，NSH 失败不会自动降级。
- 抽取现有 `managed_profile_from_environment`，两条入口共用既有 daemon manager、认证与 lane factory。
  默认本地启动可按原策略启动相邻 daemon／supervisor，显式 `--socket` 仍 attach-only；不重放失败业务。
- NSH 固定 `0.4.0`／`f8cfd1a650640bd4b2668201d364e08e3b0ab570`；原 workspace 纳入必要依赖，
  `objc2 0.6.4 → 0.6.5` 是满足此固定 revision 的最小共享 patch，未批量更新旧依赖。
- 入口接管时曾等待确认 preview1；用户随后澄清为原计划的 preview，对应 Modern `modern.html`。
  统一样式按下述记录落地，不将入口切换、框架默认 theme 或编译通过视作视觉验收。
- 当前原生宿主仅 macOS。Linux／手机／平板、打包、完整会话与原生交互门禁保持开放；
  暂停扩展测试／性能的优先级不变。编译与入口核对结果另行记录，不以入口切换勾选阶段退出。

### 原生入口与只读适配记录（2026-11-08）

- 改造前检查点：`0b269df320aa785e087a1fd685722ee0075d0ff0`，包含当时全部 Git 可见修改；
  未 push。NSH 固定 `0.4.0`／`f8cfd1a650640bd4b2668201d364e08e3b0ab570`，不跟随远端 HEAD。
- macOS 原生 `run_app` 入口已实现。复用关闭 UI feature 的 `octarium-client`、现有认证、registry、
  exact workspace key、RemoteBackend snapshot／subscription；不是新增 Backend 或本地执行 fallback。
- 首个界面可选择已注册工作区和 retained session，展示状态与只读文本投影；同 service 游标、
  exact session revision／release lease 和用户选择序号隔离过期结果，overflow 原子替换 snapshot 与 listener。
- 连接、workspace acquire／release、bridge shutdown 均由后台 worker 持有；NSH signal 仅在 engine
  线程更新，cleanup 只请求停止、不 join。无需 permission／recovery responding grant，
  不启动 daemon／session runtime、不注册项目或发送业务命令；失败后显式重新连接，不自动重放。
- 独立 `cargo check --locked`、`cargo clippy --locked -- -D warnings` 与 macOS debug binary 链接通过；
  `--help`／无效参数 smoke 通过。独立 lockfile 不含 GPUI，父 `Cargo.lock` 未改变。
  这不是原生窗口、输入、IME、GPU、辅助技术或真实 daemon 会话验收；按用户优先级暂停扩展测试与性能。
- 尚未迁移 composer、Markdown／工具行／图片、文件、终端和设置；此只读首步不满足下列完整会话门禁，
  也不代表手机／平板或 P1 阶段通过。

### 文本草稿与发送切片记录（2026-11-08）

- 当前在上述入口上增加 native multiline input 与显式 Send；Enter 插入换行，不猜测键盘修饰符或自动提交。
  会话选择提交原 `OpenSession`，确认后才允许发送；显式 `PromptWithImages` 可启动 runtime，
  不将选择／观察误当发送，也不因失败重放。无需新增 wire 命令、Backend 或 daemon 启动器。
- 将 GPUI 既有纯 delivery resolver 原逻辑移至 `octarium_api::session_delivery`，GPUI wrapper 保持行为；
  NSH 共用 slot／mode／capability 策略，Backend 仍独立验证 input policy、执行准入和 queue ownership。
- 复用 `SessionDraftPersistence`／`SessionDraftStore` 和 GPUI 的 client-local `session-drafts-v1` namespace。
  hydration 前不编辑；immutable commit 保留原 handle 与 exact payload 重试，StaleRevision 不覆盖另一 owner。
  所有 slots、已有 image occurrences 与 import proofs 保留；本切片没有附件控件，含附件的当前 slot 禁止发送。
- Send 捕获完整 service／session／generation／opening incarnation、slot、mode 与 exact text；只提交一次。
  原 observer 跨导航、断线与重连保留，outer poll Busy 仅重读同 handle；matching accepted receipt 仅清除
  仍完全匹配的已发送 payload，不清随后编辑。accepted 不代表 agent 完成，unknown／不可读回执阻止重发。
  UI click ACK 只解除本次入队等待，不是 delivery receipt。
- 输入法 composition 固定原 session／slot／editor overlay；已确认编辑不在 composition 内被模型刷新移除，
  结束时补做 ACK reconciliation。后台编辑 mailbox 按 slot 合并，UI try-lock 失败保留本地文字并重试；
  原 Open 按完整 service 区分，旧连接的完成不能覆盖新连接的 opening。
- 磁盘失败不阻塞显式 reconnect；后台继续持有旧 draft owner 与 original requests。cleanup 不 join，
  只限时尝试完成保存；关闭窗口／进程退出不是已确认的 flush barrier，尚未提交的编辑不承诺 crash durability。
- 本文本发送切片交付时未接 permission decisions／queue recovery import／slash completion，未取得 responding grant；
  权限响应的后续实现记录见下。rich transcript、移动布局、原生 IME／辅助技术与真实 daemon
  交互验收仍开放。按用户优先级仅做 scoped 编译、lint／原生链接核对，不扩展测试或性能数据。
- 本切片的 API／GPUI sessions 包级 check、独立 NSH `check --locked --offline`、
  `clippy --locked --offline -- -D warnings` 与 macOS debug binary 链接均通过；定向 rustfmt／
  `git diff --check` 通过。8 个改动 Rust 文件的主动 LSP 核对无 error／warning，只有非 macOS 分支的
  inactive-code hint。父 `Cargo.lock` 未改变，独立 NSH lock 不含 GPUI；未执行原生窗口或真实 daemon 验收。

### 权限响应切片记录（2026-11-08）

- 新增 `ui-nsh/src/permissions.rs` 与 `permission_panel.rs`，复用现有异步 `request_permission_consumer`、
  confirmed guard、`DecidePermission` 与原 `Applied` 回执，不新增 wire 命令或审批／执行权威。
  responding custody 属于工作区 controller，不随 tab 选择或 subscription resync 反复注册；
  workspace 替换、显式 reconnect、观察失败及 cleanup 撤销 pending／ready custody。
- 卡片保留 tool、request、generation、advertised scope 和 option label；Cancel 先于所有选择，
  没有默认批准或 Enter-to-approve。注册未就绪、transition、composition、pending／uncertain 决定均实际禁用；
  断线仍显示保留的禁用请求，注册失败需显式选择工作区或重连。
- 每次选择捕获 full service／session／generation／opening incarnation／permission ID 以及原 options，
  后台对最新 snapshot 再验证且只提交一次。原 handle 跨导航／重连保留，UI click ACK 只解除入队等待；
  correlated `Applied` 才是 acceptance。outer poll Busy 只重读同 handle；终态 Busy、unknown、异常结果或
  不可读回执不触发重发，确定拒绝也必须重新显式选择。权威请求移除或 lease 替换才清理过时反馈。
- scoped NSH check、`clippy --locked --offline -- -D warnings` 与 macOS debug binary 链接通过；
  定向审查修正断线卡片消失、终态 Busy 重提及退出前过早丢 observer，复审无新增确认问题。
  按用户优先级不扩展测试／性能；真实 daemon／窗口、键盘／焦点／IME／辅助技术验收仍未进行，
  本记录不勾选 P1 完整会话门禁。

### 结构化 transcript 首切片记录（2026-11-08）

- 新增 `ui-nsh/src/transcript.rs` 与 `transcript_panel.rs`。后台从现有 assembled conversation snapshot
  投影不可变结构化行，NSH 只渲染 keyed virtual rows；不复制第二套消息／流式状态机，不依赖 GPUI renderer。
  text、thinking、tool input／result metadata、image metadata、notification、diagnostic、marker、compaction
  和 work duration 分别保留结构；hidden 在生成显示元数据前过滤，unknown 保持不透明。
- source／preview 对应保留实际 sparse block slot、producer／source identity、observation sequence 与
  stream epoch。已知身份冲突或 occurrence 歧义不借用旧 row ID；不以文本 hash、相同文字或虚拟位置去重。
  只有记录的 completion handoff 同时匹配 timeline 位置、epoch／generation、message metadata 与 block
  identity 才转移 preview 身份，包含合法 anonymous producer；服务或 opening incarnation 变更重置投影域。
- 控制字符做 literal escape，不模拟终端；工具输入／输出尚未配对，image 仅显示 MIME／payload presence，
  不输出 base64 或解码图片。Markdown、code／table 布局、selection／exact Copy、变高测量、scroll anchor、
  prepend 等仍开放；stable keys 不等于这些行为已通过。
- 独立 NSH `check --locked --offline`、`clippy --locked --offline -- -D warnings`、macOS debug binary
  链接与定向格式检查通过。审查修正 sequence／epoch 冲突借用及 anonymous handoff 过度拒绝，复审无新增
  确认问题。父 `Cargo.lock` 未变；按用户优先级未扩展测试／性能，也未运行真实 daemon／原生窗口验收。
  本记录不勾选以下 P1 完整会话门禁。
### 统一样式与表现模块化记录（2026-11-08）

- `crates/ui-theme/src/design.rs` 成为无工具包类型的 Modern 数值所有者：opaque 深浅色角色、
  间距、圆角、字号／行高、尺寸和断点。`gpui` 默认 feature 维持旧消费者兼容，
  NSH 以 `default-features = false` 使用该 crate；不把 GPUI 带入正式入口或顺带给旧视图换肤。
- `apps/octarium-client/src/nsh/style.rs` 只负责原生主题映射与标准控件配方，
  `app.rs` 负责根组装；`state`、`layout`、`navigation`、`session_panel`、`editor`、
  `permission_panel`、`transcript_panel` 分开。后续 `ui-*` 替换可迁移对应适配，
  不复制 token 表、不把 Backend／草稿／原业务回执转移到样式层。
- 采用 Modern 实底色、6pt 面板间距、12pt pane 圆角、760pt 阅读上限，
  用户消息右对齐／助手正文无逐条装饰卡片，代码与工具载荷使用局部 inset。
  原生窗口按钮、桌面背景、预览假交通灯、装饰渐变和阴影不复制进产品。
- 宽窄布局保持相同 native 子树；composition 固定原 session／slot，结束时重新核对已移除目标。
  短屏保留输入行与有界滚动，Send 位于滚动区之外；权限区服从剩余高度预算。
  Expanded 当前没有已迁移的真实辅助面板，暂用单主视图，不伪造 inspector。
- 统一契约已同步到 `DESIGN.md`、`ui-style-system.md` 与本计划 `design.md`；
  当前只是首批样式／模块实现，真实窗口、极小尺寸、键盘／焦点／IME、动态文字与移动端仍待验收。
- 定向验证：`ui-theme --no-default-features --lib`、默认 GPUI 兼容主题和默认 client 的
  `cargo check` 均通过；正式 `octarium-ui` 的 Clippy `-D warnings` 通过。
  实际默认 client normal dependency graph 中 GPUI package 为零；定向格式化与 `git diff --check` 通过。
  审查发现并修复 composition 结束后的失效选择、短屏零高度输入框及权限超时文案越过预算；
  超时文案／标题与权限卡片现都在同一有界区域内。未扩展测试或性能工作，不据此勾选阶段退出。

### 生产流式投影复用与原生阅读替换（2026-11-09）

- 用户进一步明确：不要求兼容 GPUI；移除的是 GPUI 强耦合实现，用 NSH 等价抽象替换，
  不能把原有功能一起删掉。默认 client 没有第二套 Backend，也不保留 GPUI 回退 executable。
  尚未迁移的 `ui-*` 功能继续按原行为转移；本记录不声称整个 workspace 已无 GPUI。
- `ui-message` 直接保留原 `Presentation::update_read`、borrowed `TranscriptRead`、source/display key、
  tool pairing、Thinking／execution、完成态 handoff、tool facts 与 timing 算法；删除旧 GPUI painter 和兼容
  feature。NSH 原先平行的 source/preview 匹配算法已删除，worker 只将原生产 rows 转成跨线程 owned DTO。
- `ui-text` 将元素、选择、富文本、代码、ANSI、图片和 modal 绘制替换为固定 revision 的 NSH 抽象。
  保留 Rc 文档身份、原文／定义／引用／HTML literal／映射／累计更新与 exact Source Copy；
  片段使用原消息定义但不把上下文复制进 payload。原生 TextView 绑定累计 document，不按 token 重建整棵富文本。
- 用户消息仍是 plain text；assistant Markdown／literal JSON 按原分类处理；tool details 默认折叠，
  source 重分组与跨 session 导航保留展开归属，完成态详情保持 Output／Detail／Input／Source 的阅读顺序。
  原有毫秒／秒／分钟时间精度和 hook 状态不改成推断值；readable JSON 不覆盖原始 Copy source。
- 图片复用原准入与解码规则：32 MiB encoded、16 MP／32768 边长、orientation、静态首帧、512 thumbnail，
  两个全局 decoder permits、独立 thumbnail／viewer 128 MiB resident leases；仅 admitted pixels 编码成原生 PNG。
  native dialog 提供明确 Open／Close／Escape；不据此宣称 zoom／save／clipboard 与资源缓存回收已完整等价。
- 原 `ActivityGroups` 也直接接入：组头保留 factual summary／canonical operation count，
  展开组只显示原 children，子项详情独立折叠。完整 source tree 按 namespace 保留展开归属，
  group／child 的 source 继承分开。Code／匿名 Tool result／Bash fallback label 采用原语义映射，
  不借用简化的 native 标题。原 geometry／nested viewport 的等价验收仍开放。
- 定向验证：默认 client 和 migrated owners check／Clippy `-D warnings` 通过；保留的 source controls 可编译；
  原生产 projection filter 最新共 70 项通过（包含新增 group semantic label 断言）；其中 group filter
  5 项也独立复验通过，不相加当作额外覆盖。另有 3 项引用／alert／CRLF 映射及 8 项有界图片断言通过。
  Headless client `--no-default-features` 可编译；旧 GPUI feature owners 尚未迁移，不声称全 workspace／all-features 已通过。
  审查确认并修复重复前缀扫描、alert 标记回灌、canonical reference 冲突、CRLF display/source 坐标、
  原生 image load callback、latest-action 标签及跨导航 disclosure 归属。
- 官方 pinned NSH 工具实际打开保留 workspace/session：浅／深色、宽／窄／短屏截图（1 pass）、
  group／child 独立展开（1 pass）及 exact Source Copy／resize／workspace 导航阅读状态（1 pass）通过。
  后者先失败：普通 workspace select 清空 projector，返回时错误生成新 namespace；改为保留 inactive
  workspace projector、只按观测 workspace 剪枝后，同一脚本通过。full service／opening fence 没有放宽。
  Copy 证据来自 test-owned clipboard，不冒充系统 clipboard。没有 typing、Send、approval 或 provider execution；
  截图反馈修正重复事件摘要与过强复制工具条。完整 streamed-provider、系统 clipboard、IME、图片 modal focus、
  scroll anchor／prepend 与多端仍未验收。
- 仍开放：原始 Source selection-format 与 native visible-text selection 的等价适配、action-chain 原生 geometry、
  local Markdown images／Mermaid／host anchors、附件编辑发送、其余 UI feature。
  这些是待迁移行为，不因删除 GPUI painter 自动视为通过；不扩展 broad tests／性能工作。

### Stop、队列返还与原生编辑绑定切片（2026-11-09）

- 已将经独立评审的 `queue_control`／`recovery`、source-aware 原生编辑器及绑定 ACK
  合入当前 `main` 工作树；这是源码接入，不代表已提交 Git 或整个 P3 门禁关闭。
  Stop 只提交现有 `StopWork`，捕获完整 lease／opening incarnation／connection fence，
  保留原始 observer；未知结果不重放，也不以停止进程代替 Backend 命令。
- `QueueControlRecovery::{ControlClear, QueueItem}` 明确返还 custody，wire schema 为 7。
  item 的原回执仍是 canonical；Stop 不重复导入 item payload。直接 clear 和 late recovery
  分开处理，后者必须经 claim、原子本地 payload＋proof 提交、匹配 ACK。清除草稿保留 proof。
- 一个持续挂载的 AppKit 编辑器通过固定 NSH revision 的公开 `NativeComponent` 接入；
  Change 携带实际 source token，只有实际 Adopted 才确认 binding。成功的编辑 ACK 独立于当前
  workspace projection，避免切换后旧编辑无法确认而阻塞新输入。composition 保持 pin，
  不用读取当前 model 将旧回调重新标记为新草稿。
- 定向证据：主工作树 client 测试目标编译与 library Clippy `-D warnings` 通过；
  Stop／recovery／binding／native protocol 控制共 37 项通过、30 项过滤跳过。
  两个真实 socket 客户端的 coalesced Stop 控制另通过；这些不是全 workspace 测试。
- 官方 pinned NSH 工具在隔离、fixture-only daemon 上实际点击 Stop：1 项通过。
  先观测 Running＋两项队列，随后得到明确 Abort acknowledged，精确 session 的 clear marker
  与独立 Backend observation 确认 Idle＋空队列；UI 显示返还队列已本地保存。
  脚本同时捕获窄屏截图。没有真实 provider，也不宣称已验证全部 IME／系统剪贴板／无障碍。
- 本机执行证据位于 `/tmp/octarium-nsh-stop-slice/` 的 `main-stop-{ckt,tests,clippy}.log`、
  `stop-socket-test-after-barrier.log`、`native-stop-main-final.log` 与
  `native-stop-main-final-result.json`；临时日志不是可移植发布产物。
  附件、补全／picker、完整导航和后续功能模块仍待迁移；broad tests／性能扩展继续暂停。

### 项目分组导航切片（2026-11-09）

- 已将通过独立评审的 `nsh/model.rs`／`navigation.rs` 合入当前 `main` 工作树。
  registry 投影保留真实 `ProjectId`、项目顺序、空项目和完整 `WorkspaceKey`；
  同名项目不合并，组内工作区保留原顺序，未列出的父项目仍按原 path fallback 显示。
- 同一个 mounted virtual list 消费 typed project／workspace keys；展开状态属于导航 mount，
  不属于回收 cell 或 Backend。普通刷新／重排保留折叠，精确选择变更只展开所属项目。
  桌面 session tabs、窄屏单主页面和原选择／Stop／草稿路径未改写。
- 主工作树 scoped `ck`／`ckt` 通过；本轮七项导航控制及既有 Stop／composer／recovery／
  editor-binding／native-protocol 控制组合运行，共 44 项通过、30 项过滤跳过。
  日志在本机 `/tmp/octarium-nsh-next-wave/main-navigation-logs/`；不是全 workspace 或原生验收。
- 原生 disclosure／虚拟 cell 回收／键盘／无障碍仍未执行。固定 NSH Button 未暴露 expanded trait，
  当前仅提供明确 Expand／Collapse 动作 label，不据此宣称无障碍等价。
  创建／重命名／关闭、附件及 slash／agent picker 是后续切片，不将本轮记为 P3 完成。

### 已持久化图片草稿的移除／发送切片（2026-11-09）

- 已将附件 owner 的八个精确文件合入当前 `main` 工作树，包括实际 mounted metadata tray、
  off-UI worker removal 和现有持久化／发送链路；不将未接入 helper 当作交付。
  相同图片的每个 occurrence 使用独立身份，remove-one 捕获完整 session／slot／binding／
  restoration，不因前项删除而重新指向后项；图片仍保留原顺序与编码字节。
- Send 冻结已确认 durable revision、原 caption、顺序 occurrence IDs 与 encoded payload，
  沿用原 input policy／capability discovery 和 `PromptWithImages`。匹配 Delivered
  只清除仍存在的已发送 occurrences，caption 单独精确匹配，后来编辑／新同值图片／proofs 保留。
- 首轮独立评审发现 malformed Delivered 的 wire-to-API 转换可返回 InvalidInput，旧分类会
  丢失原 handle 并重新开放 Send。原 owner 已保守归为 uncertain，保留 terminal 原件并阻止重发；
  两项新控制经真实 wire 转换验证此路径及明确 Rejected 后的手动重试，先红后绿，独立复审通过。
  代价是真实但无法区分的 InvalidInput 拒绝也保持阻止；未按错误文案猜测执行结果。
- 主工作树普通 scoped `ck`／`ckt`、library Clippy `-D warnings` 均通过。
  导航七项、附件十三项及原 Stop／composer／recovery／editor-binding／native-protocol
  组合控制共 57 项通过、30 项过滤跳过；本机日志 `/tmp/octarium-nsh-next-wave/main-combined-logs/`。
  该组合已包含前一导航记录的控制，不相加为额外覆盖；未运行 broad／性能／全 workspace 测试。
- Native tray Remove／图片 Send／AX／IME／窄短窗几何、真实 socket 图片发送仍未验证。
  本轮只处理已有持久化图片；文件／剪贴板导入、缩略图／完整 viewer 和 slash／agent picker
  继续开放。源码接入不等于 P3 或原生验收完成，未自行提交 Git 或发布。

### 原生光标／选择与失败采用隔离（2026-11-09）

- 已将通过独立复审的原生 selection 切片移植到当前 `nsh/ui/` 所有者，保留外部
  `controller/`／`ui/` 重组，仅适配两处测试 import，未恢复旧路径或覆盖重组。
  实际 AppKit UTF-16 selection 与 Rust UTF-8 scalar byte range 双向转换；显式非法范围
  在 mutation 前拒绝，None 保持／安全 clamp 原位置，不假定 caret 位于文本末尾。
- 文本／source／selection 原子采用后才确认 Adopted；selection-only 增加 native sequence，
  不生成 LocalEdit／持久化写入或 proposal 循环。IME 仍整体延迟请求，旧 source 回调不重标归属。
- 首次独立评审发现 postcondition mismatch 后普通 capture 会把候选文本归入旧 source。
  修复在 suppression 内执行受测 finish-apply seam；任何 mismatch 终止性 quarantine，
  保留已确认快照、锁定编辑／选择、清 pending/adopted authority，后续 callback／retry
  均不能泄漏候选。跨／同 source 各五类故障控制及独立复审通过。
- 用户批准 registry `0.4.0` 并集中 workspace 定义后，主工作树 scoped client／ui-text `ck`、
  client `ckt` 通过；此前 57 控制加 selection 九项、修复四项，共 70 通过、30 项过滤跳过。
  日志在本机 `/tmp/octarium-nsh-completion-wave/workspace-nsh-logs/`；不相加重复统计。
  显式范围按 Unicode scalar 边界，不新增 grapheme 或 CRLF-pair 不可分割要求。
- 真实窗口 selection 通知、IME、focus／undo、失败禁用表现仍未验收；quarantine 保留草稿，
  不宣称自动恢复。接下来的补全按键／命令发现提供者及实际 mounted UI 另行验证，
  agent picker 和应用 slash actions 继续按依赖顺序推进，不将本前置切片记为 slash 完成。

### Agent slash 补全源码闭环（2026-11-09）

- 两个提供者分别独立验收并进入主树：native completion policy/key events 与
  retained `DiscoverSessionCommands` owner；其组合控制 101 项通过。发现 owner 将
  原请求 admission/no-replay custody 与 exact-scope inventory adoption 分开，正常 startup
  的 I→I′ 不会开放重复命令，也不凭旧 receipt 猜测新的 opening lineage。
- 实际 composer 已挂载 agent-only 菜单及单个持续 native editor，支持真实 UTF-8 caret
  筛选、完整 token 替换／suffix 保留、上下选择、Escape 关闭及 Tab／Return 插入；不 Send。
  仅显示真实 inventory；应用同名命令需已支持的 `/agent:`，不支持时隐藏，不静默混路由。
- 首个 writer 超时的部分源码已保存，恢复后选择 native-first：显式有效选择固定 source-A
  意图，native 条件采用成功才形成一个 pinned LocalEdit，再经精确 EditAck／模型发布退休。
  条件拒绝不写 completion、不补偿回滚、不自动重签，保留原 post-setter mismatch quarantine。
- 独立行为／输入评审发现并修复四项：跨 request/session 全局 latch、成功 status 遮蔽空态、
  raw-text equality 阻塞合法恢复重放、关键测试绕过生产协调。复审均 PASS。
  真实 Composers 恢复／slot settlement、caption/images、后续 typing、Bound/Send 与不同
  SessionKey A→B 控制现在经过生产使用的协调函数，不靠清 insertion 冒充完成。
- 主工作树 scoped `ck`／`ckt`、library Clippy `-D warnings` 通过；相关控制共
  128 项通过、30 项过滤跳过，包含之前 101，不累加当作额外覆盖。
  本机证据 `/tmp/octarium-nsh-slash-ui/main-integration-logs/`，验收后临时源码归档清理。
- 未执行真实 AppKit 菜单点击／firstResponder、键盘／IME、AX、短窗几何、实际 mailbox
  容量饱和及物理持久化端到端验收。应用 slash actions、agent/model/thinking picker、`@`
  文件和完整会话能力继续开放，不将本源码切片称为 P3 或原生全部完成。
## P2 — 中立策略与 tokens 提取

### 并行 crate 抽象分离首批（2026-11-09）

- 按用户授权，将可独立验证的三个 seam 分别在当前源码快照中并行处理；主会话负责
  scope／输入哈希、跨 crate 接入和组合验证，不在同一目录启用多个 writer。
- `ui-syntax::parsing` 的实际增量解析器改用共享 UTF-8 `SourceText` 和 LF byte offsets，
  不再暴露 GPUI `Rope`／`Point`。保留 worker-local checkpoint、suffix convergence、取消、
  accepted syntax allocation／revision 及精确字节范围；原 editor／readonly adapter 已直接消费。
- `ui-terminal::input_protocol` 提供中立 key／modifier／cell／mouse report 类型，复用原
  key、paste、SGR／UTF-8／legacy mouse 编码。原事件处理器现在只做事件转换及原有 selection、
  scroll、capture、IME／clipboard／PTY 副作用；不存在另一套字节编码策略。
- `ui-workspace::navigation::model` 保留 ordered domain-keyed rows、project disclosure、
  selected/busy/unavailable 与 exact rename target/error/generation。原 Navigator 和 rows
  已消费同一个模型；它不获取 workspace、不持久化、不拥有 Dock／close 生命周期。
- 三条分支均经独立源码评审；syntax 首次编译暴露一个仍传 `Rope` 的已注册测试调用，
  原 owner 仅迁移该输入，保留所有 stale／closed／replacement／disconnect 断言，复评通过。
  主工作树三个受影响包的测试目标组合编译、9 项定向原行为控制及 library Clippy `-D warnings`
  通过。仅有已有 `block 0.1.6` future-incompat 提示，不将其混写为当前编译错误。
- 本批没有改依赖版本、manifest 或 lockfile，没有新 crate、兼容 feature、未注册备用模型或
  第二 Backend。抽象分离不等于整个 crate 已无 GPUI：剩余 event／paint／host adapter 仍需
  使用 NSH 等价抽象替换，并通过真实接入调整；不因此勾选 P2 或终端／导航原生验收。


### 阅读反馈与设置／终端中立入口并行批次（2026-11-09）

- 三条独立 worktree 分别实现，逐项独立源码评审，只有精确候选通过后才进入主树；
  原 owner 处理返工，没有复制新的设置 store／终端解析器或另造 Backend。
- `nsh/ui/payload_panel.rs` 的实际 Source Copy 增加同槽一秒提交反馈，重复激活重启。
  身份由 canonical SectionKey＋原始 source value 决定；相同 key／字节的新 Arc 是连续来源，
  不把分配地址升级为身份。真实 key／内容变化、移除重挂、旧到期以及 Readable JSON 切换
  通过实际 Core `each`／`set` 和 manual clock 控制。主树 client `ck`／`ckt`／Clippy 通过，
  相关控制 137 通过、30 项过滤跳过（包含此前 slash 128，不累加为额外覆盖）。
- `ui-settings` 公开同一个原 `SettingsState`／intent／change／preferences，中立入口
  使用 `--no-default-features`；不是在 NSH 另写设置状态机。生产 normal/build 依赖图无 GPUI，
  旧 dev/test 图仍可能编译 GPUI，默认 renderer/test 注册保留。主树中立 `ck`、八项 state
  控制和 Clippy 通过；设置窗口、hydration／fan-out／flush 接线仍未交付。
- `ui-terminal::frame::TerminalFrame` 移入原 paint Snapshot 可见网格捕获，原 painter
  直接消费同一实现，样式／字体／shaping 仍在 mutex 外。中立入口保留 runtime、
  input_protocol、settlement；没有复制 VT、输入编码或 PTY 生命周期。独立评审通过，
  初次主树默认 35 控制与中立 12 控制、编译及两种 library Clippy 通过。
  这是 renderer provider，不是已挂载 NSH terminal。
- 并行期间另一轮已批准的 ui-theme／ui-syntax 中立化删除旧 GPUI API，当前未迁移的
  ui-component 等 consumer 仍引用这些类型。故本批最终重验 settings／terminal 的默认
  GPUI renderer `ck` 均失败，不能沿用删除前的 PASS 冒称当前默认图全绿；settings／terminal
  中立 library 和默认 NSH client 当前仍通过。不回滚中立化、不补旧兼容层、不删测试遮蔽错误。
  默认 renderer 的替代责任归后续对应功能 owner；相关 root／lock 外部改动完整保留。
  终端的 no-default dev/test 图仍经保留的 ui-workspace 拉入 ui-component，因此当前这项
  测试编译同样失败；前述 12 控制仅是接口删除前证据。当前 terminal no-default library
  `ck`／Clippy 仍通过；settings no-default 八项 state 控制在当前主树重验通过。
- 本机证据分别在 `/tmp/octarium-nsh-expansion/main-reading-settings-logs/` 与
  `main-terminal-logs/`；完成 worktree 按验收／合入／归档逐文件校验后清理。
  Native clipboard／几何／AX／真实 PTY／原生设置／持久化端到端均未由本批证明；
  不把中立入口当完整设置／终端界面，也不据此勾选 P4／P6。

### 中立导航／设置状态的实际 NSH 消费与 Agent picker（2026-11-10）

- 当前 `ui-workspace` facade 已只编译中立 navigation，NSH 实际列表改为消费同一
  `NavigationModel::hydrate/toggle_project/is_expanded`，删除本地 ProjectDisclosure
  及其 collapsed-set 策略副本。适配器只负责 Backend namespace、完整 WorkspaceKey 和
  retained NSH projection；混合／不匹配 authority 保留诊断行但禁用动作。
  Backend 替换重置共享状态，project virtual keys 同样包含 scope，避免本地 ID 跨域复用。
- 真实 `workspace_list` 同时由生产 navigation 和 mounted Core fixture 消费，覆盖刷新／
  selection 展开、backend 替换、disconnected／composition／foreign scope callback。
  导航独立只读评审 PASS；当时 NSH 142 控制通过。共享 crate 可编译，但 nextest
  零注册测试、exit 4，不算 PASS，不恢复迁走的参考测试迎合数量。
- 原生 System／Light／Dark 设置与 Agent picker 的限定源码候选经返工复审 PASS 后接入当前
  中立化主树。只启用 neutral `ui-settings`／`ui-workspace` dependency，未恢复 retired ui
  feature、旧 app 目录、GPUI renderer 或 terminal partial source。旧 RemoteStartup 已是
  uncompiled reference，实际设置从 active ipc/preferences 引用原 bootstrap 提取实现。
- 设置使用原 `SettingsState`、domain AppearancePreference、ClientPreferenceStore 与
  coordinator。真实协议 fixture 验证 missing-only import／认证／corrupt 不覆盖；appearance
  patch 保留非默认 fonts／syntax／navigation／snapshots。失败 revision→submission
  保留至 matching Persisted，显式 Flush 恢复可清 unsaved，旧成功不确认新选择。
  原生 pre-close barrier 仍缺，Drop 仅 off-thread deadline BEST EFFORT。
- Agent picker 来自 Backend advertised choice，单个 CreateSessionWithProjectAgent 原子创建
  新会话并更新默认 agent，不改变 source agent／草稿／图片／执行。result 只有在 Focus
  成功 admission 后才消费；背压保留同一结果，导航／project／selection revision／IME 复验。
  mounted fixture 走实际 ViewState→Connection→Worker→AgentPicker→result→Composers.focus／
  OpenSession，不以直接调用 owner 替代真实接线。
- 当前组合主树 client ck／ckt、headless no-default check、library Clippy -D warnings 通过，
  相关控制 173 通过、30 项过滤跳过（包含导航与此前控制，不重复累加）；主动 LSP 八个
  接入模块 clean。依赖图使用 registry NSH 0.4.0，正常生产闭包无 GPUI。
- 本机证据 `/tmp/octarium-nsh-neutral-nav/` 与
  `/tmp/octarium-nsh-native-batch1/current-neutral-integration/`；源码／Core／协议和持久化
  fixture 证据不替代真实 AppKit theme／keyboard／IME／focus／AX、live daemon／provider
  或完整生命周期验收。终端只通过 HOST/PROTOCOL 阶段，IME／paint 尚未完成，本轮不挂载。

## P6 — GPUI 退场

按 [gpui-removal-feasibility.md](../research/gpui-removal-feasibility.md) 的建议顺序推进：先搬样式数据，
再按 feature 删源码。本节只记录已执行的删除／搬迁与验证，不勾选 P6 门禁。

### 样式数据先行与首批死文件清理（2026-11-09）

- 新增 `crates/ui-theme/src/quiet.rs`：把原先内联在 `palette.rs`、只在 `gpui` feature 下编译的
  Quiet 数据搬成中立所有者——8 个强调色预设（label／seed／light[5]／dark[6]）、两套 27 role
  十六进制表、`[raised, hover]` 填色。新模块不引入 GPUI 类型、不做颜色计算、不序列化，
  `lib.rs` 无条件声明；`palette.rs` 改为投影该数据（`let roles = if dark { DARK_ROLES } else { LIGHT_ROLES }`），
  `preset.rs` 的调色板查询改指 `quiet`。
- 为什么先做这一步：删除 GPUI 渲染层时，用户可选的 8 个主题预设是唯一会**静默消失**的样式资产，
  而且没有任何测试会因此失败。现在删除 `gpui` feature 只会丢掉投影代码，不会再丢取值。
- 刻意不做：不把 Quiet 的 spacing／sizing／shape／typography 搬成第二套数值所有者。Modern 已在
  `design.rs` 拥有几何，复制一份是漂移风险而不是保留；该取舍写进 crate README。
- 验证：`cargo ck -p octarium-ui-theme`（默认 gpui）与 `--no-default-features` 通过；
  `cargo nextest run -p octarium-ui-theme --lib` **23 通过**（含新增
  `serialized_theme_set_matches_the_neutral_quiet_data`，逐预设逐模式核对 background／foreground／
  border／accent.background／accent.foreground／button.* 与 `quiet` 常量相等）；
  `--no-default-features` 下 4 项 `quiet` 数据自检通过；`cargo clippy -p octarium-ui-theme --all-targets -- -D warnings`
  0 error（仅既有 `block 0.1.6` future-incompat 提示），`--no-default-features` Clippy 无问题。
- 删除首批死文件（`cargo metadata` 之外、模块树里无人引用的残留，共 423 行）：
  `crates/ui-message/src/tests.rs`、`src/tests/pairing.rs`、`src/tests/tool_timers.rs`（引用已删除的
  `crate::information`／`scroller`／`stream_owner` 与 GPUI `TestAppContext`，无 `mod` 声明）与
  `crates/ui-sessions/src/status.rs`（无声明、引用不存在的 `crate::theme`）。
  删除后用同一模块树脚本复核：ui-message／ui-sessions 无其它不可达文件；`cargo ck -p octarium-ui-message`
  通过、`cargo nextest run -p octarium-ui-message --lib` **88 通过**。
- 被删死测试记录的意图不静默丢弃：`tool_timers.rs` 曾断言「稳定输入不重排版、变化的组只通知一次」、
  「暂停／恢复／完成／移除时定时器保持」、「亚秒工具时长渲染毫秒而非平面 0」。这些语义在 NSH 侧
  尚无等价断言，迁移计时视图时必须重新覆盖，不能因为文件已删当作已验证。
- 本轮未删除任何 crate。逐条核对入站引用后的结论：**没有可以在当前阶段整包删除的 GPUI crate**，
  每个都至少被一个未迁移功能使用（例：`ui-composer` 的 644 行皮肤虽已被 NSH composer／附件栏替代，
  但仍被 `ui-app/src/app/creation.rs` 的**工作区创建草稿**使用，而 NSH 明确「不注册项目」）。
  下一个可删单位因此是「迁移工作区创建」之后释放的 `ui-composer`，不是先删文件再补功能。
- 与上一轮可行性核对相比没有新增门禁证据：没有原生窗口、真 provider、移动端或发布验证；
  P6 的构建／签名／安装门禁与 P1 原生交互门禁仍全部开放。

### ui-theme 完全中立化（2026-11-09，按用户"直接移除、不加 feature tag"指示）

- 用户明确本轮口径：GPUI 实现直接删除，不用 `#[cfg(feature = "gpui")]` 保留兼容路径，
  要求 `ui-theme` 完全中立。原先的"默认 `gpui` feature 兼容旧视图"方案作废。
- 删除（GPUI 实现，无中立残留）：`apply.rs`（主题注册／模式切换／刷新）、`palette.rs` 与
  `palette/tests.rs`（Kit `ThemeConfig` wire 序列化，593→0 行）、`preset.rs`（`Hsla`/`rgb` 预设投影）、
  `MaterialTokens` 及其 `Theme::global` 派生、`Elevation`、`sizing::session_content_box() -> Div`、
  字体全局（`Fonts`/`init`/`apply`/`reapply`/`family`/`reading_family(cx)`）、图标 asset source
  `icons::Assets`、`fonts/tests.rs`、`apply/tests.rs`、以及两个 GPUI 控件测量 harness
  `tests/native_input_width.rs`、`tests/native_markdown_width.rs` 与 `tests/fixtures/markdown_width_source.md`。
- 中立化（数值与事实保留，类型改为纯 Rust）：`spacing`／`sizing`／`shape` 由 `Pixels` 改为 `f32`；
  `typography` 由 `Rems` 改为 rem 倍数并改名带单位（`size_rem`/`line_height_rem`、
  `INTERFACE_ICON_REM`、`CHROME_CONTROL_HEIGHT_REM` 等）；`TypeToken`/`InterfaceType` 为 `f32` 字段；
  `session_content_width(available: f32)` 改为纯算术并用 `clamp`；`fonts.rs` 只留
  `SYSTEM_UI_DEFAULT`／`MACOS_READING_FAMILY`／`reading_family_for`；`icons.rs` 只留
  `DRAWINGS`＋`drawing()`＋网格／可着色断言。`typography::MARKDOWN_FONT_FAMILY` 改为引用
  `fonts` 的中立常量，单一来源。
- 依赖结果：`Cargo.toml` 只剩 `octarium-domain`；`[features]` 段删除；`Cargo.lock` 中
  `octarium-ui-theme` 去除 `gpui-kit`／`serde`／`serde_json` 三条。`cargo tree -p octarium-ui-theme`
  除 domain 外无 UI 框架。
- 验证：`cargo check -p octarium-ui-theme` 与 `cargo clippy -p octarium-ui-theme --all-targets -- -D warnings`
  无问题；`cargo nextest run -p octarium-ui-theme --lib` **13 通过**（quiet 4 + fonts 3 + icons 3 + lib 3）；
  `cargo fmt -p octarium-ui-theme -- --check` 干净；NSH 侧 `cargo check -p octarium-client` 与
  `cargo nextest run -p octarium-client --lib` **158 通过**，`ui-text`／`ui-message` **123 通过**。
- 代价（有意接受，逐项计数）：12 个旧 crate 与 test-support 中对被删项的引用共 **883 处**，分布：
  `ui-sessions` 258、`ui-settings` 142、`ui-files` 104、`ui-subagents` 100、`ui-component` 79、
  `ui-workspace` 73、`ui-shell` 31、`ui-framework` 31、`ui-app` 27、`ui-terminal` 26、`ui-composer` 9、
  `test-support` 2。它们此前已因 `ui-text`／`ui-message` 删除 painter 而无法编译；
  本轮另使原本可能单独构建的 `octarium-component` 变为 69 个错误（`f32`→`Pixels` 51、
  `MaterialTokens` 7、改名 11），这是"不加兼容 feature"的直接结果，不修、不补兼容层。
- 装配侧同步：`apps/octarium-client` 的 `ui` feature 删除 `octarium-ui-theme/gpui`；
  `DESIGN.md` 样式归属表、`docs/spec/ui/ui-style-system.md`、`crates/ui-theme/README.md`、
  `docs/code-index`（README／surfaces）改为中立口径。
- 未做／仍开放：`docs/code-index/local-crate-dependencies{,-tree.html,-layered.svg,-circular.svg,-dev.svg,-topology.html}`
  是生成的依赖图，尚未重新生成，仍显示旧的 ui-theme→gpui 边；图标迁到 NSH 通道、主题预设接到设置界面、
  以及 P6 的构建／签名／安装门禁全部未开始。

### 删除首个 GPUI 皮肤 crate：ui-composer（2026-11-09）

- 结论先行：`crates/ui-composer`（644 行源码 + README + manifest）是**唯一没有明确中立内容**的
  残留 GPUI crate——它自带说明即"不持有 retained editor、草稿或命令"，只有帧几何、工具栏行、
  附件轨和按钮配方。因此按用户"直接移除、完全中立"的口径整包删除，而不是再搬一层适配。
- 删除内容：`src/{lib,composer,attachments}.rs`、`README.md`、`Cargo.toml`；workspace
  `[workspace.dependencies]`、`crates/ui-app`、`crates/ui-sessions` 三处依赖边同时移除。
  `cargo metadata` 成员数 41 → 40，`octarium-ui-composer` 不再存在。
- 逐项核对"是否有中立内容被一起删掉"：`GUTTER`/`TEXT_INSET`/`MAX_COLUMN_WIDTH` 只是
  `ui-theme::sizing` 的别名（中立值已在 `ui-theme`）；`SubmitOnEnter`、`ActionTone`、
  `round_action`、`toolbar_action`、`frame`/`column`/`region`/`InputArea` 都是 GPUI builder 配方；
  唯一有语义的是 `thinking_label(&str) -> Option<&'static str>`。该映射**已被**中性所有者覆盖：
  `octarium-agent-protocol::ThinkingLevel` 的 7 个已知级别 + `is_known()` + `as_str()`，
  未知值 round-trip。为不丢显示文案，此处记录当时的标签表供迁移时复核：
  `off→Off`、`minimal→Minimal`、`low→Low`、`medium→Medium`、`high→High`、`xhigh→Xhigh`、
  `max→Max`。NSH 的 thinking 选择器应按 `ThinkingLevel::is_known()` 判定可用性，
  标签按产品文案（可能走 i18n）另定，不复制这张表当协议权威。
- 有意留下、未做的事：`ui-app/src/app/creation.rs`(25)、`creation/agent.rs`(1) 与
  `ui-sessions` 的 `panel/composer.rs`(4)、`composer/view.rs`(7)、`attachments.rs`(4)、
  `settings/{agent,model,options,thinking}.rs`(各 1)，共 **44 处**调用点现在是死引用。
  没有顺手删这些渲染段：它们属于尚未迁移的"工作区创建草稿"与旧会话 composer 视图，
  按"先迁移再删"的顺序留待对应切片整段替换；本轮只保证依赖图不再声称存在该 crate。
  这些 crate 在上一轮 `ui-theme` 中立化后已无法编译，因此新增死引用不改变任何可构建状态。
- 验证：`cargo metadata --no-deps` 成员 40、无 `octarium-ui-composer`；`cargo check -p octarium-ui-theme`
  与 `cargo check -p octarium-client` 通过（NSH 侧不受影响）；`cargo nextest -p octarium-ui-theme --lib`
  仍 13 通过（本轮未改该 crate 代码）。未运行旧 UI 目标（本就红）。
- 文档同步：`docs/code-index/README.md`、"Change a field/composer" 行改指 NSH 适配层、
  `crates/ui-component/README.md` 去掉"共享 composer 配方"表述、`crates/ui-sessions/README.md`
  标注该 crate 已移除；生成的依赖图 `local-crate-dependencies.md` 加"待重新生成"横幅
  （成员数、节点与边仍为旧值，SVG/HTML 同样待生成）。
- 与历史计划的关系：`docs/plans/11-02-acp-composer-readiness` 中对该 crate 的引用是当轮回执与
  设计记录，按日期证据保留，不改写成当前状态。

### 逐 crate 判断与第二个中立转换：ui-syntax（2026-11-09）

判断口径（沿用 `ui-composer` 的结论）：先问"这个 crate 里有没有非渲染的中立内容"。
有 → 先提出中立内核再删视图；没有 → 直接删；内核属于未迁移行为 → 暂不删。

测量方式：对每个仍依赖 `gpui-kit` 的 crate，统计**不含任何 GPUI 引用的生产文件**行数，
再逐条核对这些文件是否只是"恰好没写 `use gpui`"（例如依赖 GPUI DTO）。

| crate | 中立生产行 | 中立内容 | 判断 | 阻塞 |
| --- | --- | --- | --- | --- |
| `octarium-component` | 17（另有约 110 行 shortcuts 策略表） | `shortcuts`：命令身份、平台键位、context、标签 | **B**：先定"命令/键位"的中立归属再删 | 没有中立 owner；不应留在名为 component 的 crate 里 |
| `ui-framework` | 93（`identity.rs` 70） | `PanelKey`／`PanelKind`／`HostScope`，以及 panel-state 编解码（现在与 `dock_to_gpui` 同文件，需拆） | **B**：先提 identity 与编解码 | Dock／窗口恢复未迁移（P3/P6） |
| `ui-settings` | 162（`state.rs` 154） | settings 状态机（hydration／live fan-out） | **C**：暂不能删 | 设置 feature 未迁移（P4） |
| `ui-shell` | 98（`notices.rs` 66、`geometry.rs` 18） | `NoticeKind` 词汇、`ShellPanelPreferences` 持久化形状 | **B**：先提这两处 | chrome band／drawer／通知视图属 P3 |
| `ui-subagents` | 666（`subagents/model.rs`） | AgentIdentity 层级／状态模型 | **B**：先提 model | 列表／详情／steer 未迁移（P4） |
| `ui-files` | 1,385（navigator/model 619、client 287、projection 133、ports 97、git/port 70、copy 66） | 导航模型、文件 client/ports、投影、Copy 语义 | **B**：先提 navigator/client/ports | Editor／preview／diff／Mermaid 未迁移（P4） |
| `ui-workspace` | 254（`navigation/model.rs` 240） | 有序 project/workspace 行模型 | **B**：先提 model（NSH 目前用自己的导航，尚未消费） | workspace 生命周期操作是唯一参考 |
| `ui-terminal` | 1,079（settlement 329、input_protocol 316、runtime 115、frame 88） | 输入协议、settlement、runtime 生命周期、frame 解码 | **B**：先提这四个 seam | PTY renderer／IME／resize 未迁移（T09） |
| `ui-sessions` | **5,952**（authority 1,634、close 992、typed_client 566+656、resource 456、native_commands 348…） | 关闭准备、队列恢复、受限客户端命令、资源投影 —— 最大的中立逻辑块 | **B（大）**：整体提成中立 owner | 视图仍承载 picker／inspector／queue 面板等未迁移行为 |
| `ui-app` | 878（instrumentation 397、logging_shutdown 128、background 111、ports 107、lifecycle 65、startup 52） | 启动、生命周期、关闭顺序、端口与日志收尾 | **B**：先提 lifecycle/startup/ports | 菜单／快捷键／Dock／窗口恢复属 P3/P6 |
| `test-support` | 444 | 测试 hosted backend（381）与性能采样 | **C**：随 `client-daemon-tests` 迁 headless | 目前用 GPUI 作测试宿主 |
| `client-daemon-tests` | — | 整个 socket 级 Backend 集成测试套件 | **C**：需要新宿主 | 删除会丢整类 Backend 回归 |

结论：**没有第二个可以"直接删"的 crate**（`ui-composer` 是唯一一个），其余要么有中立内核
（B），要么其内核就是未迁移行为（C）。因此本轮执行的是 B 里边界最清楚的一个：`ui-syntax`。

#### 已执行：`ui-syntax` 转为中立

- 删除（GPUI 编辑器实现）：`src/editor.rs`、`src/editor/{adapter.rs,service.rs}`、
  `src/editor/adapter/{reply_gate.rs,reply_gate/tests.rs,tests.rs}`、`src/editor/tests.rs`、
  `src/editor/tests/bundled.rs`、`src/readonly.rs`、`src/readonly/tests.rs`，共 2,224 行；
  依赖去掉 `gpui-kit`（含 dev-dependency）。
- 保留并成为全部内容：`registry.rs`（581）、`parsing.rs`（286）、`bundled.rs`（62）+ 中立测试
  （`tests.rs` 528、`tests/bundled.rs` 271、`bundled/tests.rs` 43）。
- 被删实现的行为不静默丢弃：README 新增"Removed with the GPUI renderer"段与 records 本节记录
  绑定不变量——parse key = 精确源码 + 规范语言 + 已接受语法分配/版本；仅主题变化时重映射 scope
  不重解析；checkpoint 只留在 worker 线程、跨通道只传 `ScopeDocument`；用 generation 与资源
  校验拒绝过期结果；叶子卸载即取消任务并断开 worker，且没有全局内容缓存。
- 验证：`cargo check -p octarium-ui-syntax` 通过；`cargo nextest run -p octarium-ui-syntax --lib`
  **10 通过**（原 28 项中 18 项属被删的 GPUI adapter/readonly）；`clippy --all-targets -D warnings`
  无问题；`fmt --check` 干净；`cargo check -p octarium-client` 仍通过（NSH 不依赖该 crate 的旧 API）。
- 代价：`ui-files` 38 处、`ui-settings` 27 处、`ui-app` 7 处共 **72 处**死引用，属 P4 文件/设置切片
  的替换对象；与 `ui-composer` 一样不顺手删渲染段。

#### 下一个可执行单位（按"中立内核最大且边界清楚"排序）

1. `ui-sessions` 的 `controller/`（5,952 行）——同时是 P0-B 的落点，提成中立 crate 后
   NSH 可直接复用；视图留在原 crate 待逐面板迁移。
2. `ui-files` 的 `navigator/model` + `client`/`ports`（约 1,100 行）——文件功能的中立一半。
3. `ui-terminal` 的 `input_protocol` + `settlement` + `runtime`（约 760 行）。
4. `octarium-component` 的 shortcuts 策略表——需要先决定中立归属（建议放 domain 的
   `settings::shortcuts` 或独立 `ui-command`），属于需要用户确认的产品/架构选择。

### 外观类设置统一归 client 设置，并删除控件包 octarium-component（2026-11-09）

用户定案：**快捷键、字体、主题颜色等外观类全部是 client 的设置项**，要按类别归位。
据此新增的分类表写进 `crates/domain/src/settings.rs` 的模块文档：

| 类别 | 归属 | client 存什么 |
| --- | --- | --- |
| 外观／主题颜色 | `domain::settings::appearance` | `AppearancePreference`、`ThemePreset` **及其强调色取值**（`ThemePreset::palette()`） |
| 字体 | `domain::settings::fonts` | 每目标可选 family，缺省即继承 |
| 快捷键 | `domain::settings::shortcuts` | 命令身份、各平台默认键位、生效 context、提示文案 |
| 语言 | `domain::settings::locale` | locale 偏好 |
| 语法资源 | `domain::settings::syntax` | 语言／主题选择与资源补丁 |

边界也随之明确：`ui-theme` 只保留"渲染器怎么画"的投影取值（Modern `design` + Quiet 27 role 表
与 raised/hover），**不再拥有用户可选的预设强调色**；适配层读设置，不另存第二份默认值。

#### 执行

- 新增 `crates/domain/src/settings/shortcuts.rs`：10 个命令身份（`Shortcut`）、`Platform::current()`、
  每平台默认键位、context（含 `TREE_CONTEXT`）、`keystrokes()`／`context()`／`hint()`、
  中立 `command_for(context, keystroke)`，以及 4 项断言（目录完整且无重复绑定、hint 取主键位、
  作用域命令只在自己的 context 应答、终端两种剪贴板拼写保留）。
  迁移时**丢弃**渲染器部分：`gpui_kit::Action` 派生、`KeyBinding`、`App::bind_keys`、全局安装、
  `Keystroke::parse`。`command_for` 按表里声明的拼写匹配，平台解析与绑定安装属于适配层。
- 预设强调色 `PresetPalette`＋`PRESET_PALETTES` 从 `ui-theme::quiet` 迁入
  `domain::settings::appearance`，新增 `ThemePreset::palette()`；对应断言
  （8 个预设顺序、seed == 浅色 primary、取值为不透明 hex、明暗主色不同）随之迁到
  `appearance/tests.rs`。`quiet.rs` 由 222 行降到 125 行，只留两套 27 role 投影表与
  raised/hover，并在模块文档里注明预设属于 client 设置。
- 删除 `crates/octarium-component`（package `octarium-component`，3,252 生产行 / 28 文件）：
  其唯一中立内容（键位策略）已迁出，其余是纯 GPUI 控件（button／input／picker／selector／
  selection／menu／search／overlay／dialog／pane_tabs／clipboard／activity）。同时移除
  root workspace 依赖与 10 个消费者的依赖边，并清掉 `ui-settings`／`ui-terminal`／
  `test-support` feature 列表里的 `dep:octarium-component`。成员数 41 → **39**。
- 类目同步到文档：`settings.rs` 分类表、`crates/domain/README.md` 的 settings 行、
  `crates/ui-theme/README.md`（预设归 domain）、`DESIGN.md`（控件行改指 NSH adapter，
  旧控件条目标注已删除）、`docs/code-index/{README,surfaces/README}.md`、
  `docs/code-index/local-crate-dependencies.md` 的重新生成横幅（现含两个已删 crate）。

#### 验证

- `cargo check -p octarium-domain` / `-p octarium-ui-theme` / `-p octarium-client` 均通过。
- `cargo nextest run -p octarium-domain --lib` **84 通过**（新增 4 项 shortcut + 3 项 preset 断言）；
  `-p octarium-ui-theme --lib` **11 通过**（预设断言迁走，剩投影 role 断言）；
  `-p octarium-client --lib` **167 通过**。
- `clippy -p octarium-domain --all-targets -D warnings` 无问题；`fmt -p … -- --check` 干净。
- `cargo metadata --no-deps`：成员 39，`octarium-component` 不存在。

#### 代价与未做

- 228 处 `octarium_component::…` 死引用：`ui-sessions` 48、`ui-files` 33、`ui-workspace` 33、
  `ui-framework` 30、`ui-subagents` 23、`ui-app` 21、`ui-settings` 15、`ui-shell` 12、
  `ui-terminal` 11、`test-support` 2；另有调用旧 `shortcuts` 路径的分支（ui-app、ui-files、
  ui-terminal 等）。这些 crate 早前已无法编译，本轮不逐个改渲染段，随对应 feature 迁移整体替换。
- 未做：快捷键的用户自定义覆盖（目前只有默认表；将来扩展 `settings::shortcuts`，
  不新建第二个 keymap owner）；主题预设接到 NSH 设置界面；图标迁到 NSH 通道；
  P6 构建／签名／安装门禁。

### 第三个中立转换：ui-files 只留行为内核（2026-11-09）

按同一口径执行上一轮判断里的第 2 项：`ui-files` 从 18,336 行（59 文件）压到
**13 文件 / 1,735 行**，删除约 16k 行 GPUI 视图。

- 保留（并成为全部内容）：`navigator/model.rs`（懒加载树、展开/currentness、加载请求、
  错误态、projection revision、watch 目录集合）、`navigator/projection.rs`（可见行序 +
  renderer 实现的 projection trait）、`client.rs`（file policy、job factory、draft
  store/restore/retirement、editor status/effects、close state）、`ports.rs`（workspace
  service、`list_dir`/`watch`、目录 watch trait）、`git/port.rs`、`copy.rs`（按 `MessageId`
  的本地化文案）+ 其测试（15 项）。
- 删除：`navigator.rs` 视图（877）、`surface.rs` 及其 3.4k 行控件测试、`editor.rs`、
  `git/{changes,details,diff,context,host,model}.rs` 与 `git/tests`、`panel.rs`、`save.rs`、
  `host.rs`、`navigator/{icons,watch,tests}`、`wake.rs`（唯一消费者是已删的 watcher）。
  `navigator.rs`／`git.rs` 改为只声明子模块的薄文件，公开路径 `navigator::model`、
  `git::port` 不变。
- 依赖从 14 条降到 3 条（`octarium-api`、`octarium-domain`、`octarium-i18n`）；同时从根
  `[workspace.dependencies]` 删除只被该 crate 使用的 `mermaid-rs-renderer`，`Cargo.lock` 随之收敛。
- 编译过程中暴露的两处既有腐化，按"记录而不静默修补"处理：`FilePolicyFactory::image_loader`
  返回的 `octarium_ui_text::image::ImageLoader` 在 NSH 迁移里已被删除（该 hook 移除，
  新 surface 自带已验证的读取器）；`WorkspaceService::watch`、`FilesTreeModel::projection_revision`
  与 `watch_directories` 原为 `pub(crate)`/`pub(super)`，唯一调用者是被删的 watcher，
  现提升为 `pub` 并补文档，作为替换 surface 的中立 API（不删行为、不加 `allow(dead_code)`）。
- 验证：`cargo check -p octarium-ui-files` 无 error、无 dead-code/unused-dep 警告；
  `cargo nextest run -p octarium-ui-files --lib` **15 通过**；
  `cargo clippy -p octarium-ui-files --all-targets -D warnings` 通过；`fmt --check` 干净。
- 代价：`ui-app` 44、`octarium-client` 20、`client-daemon-tests` 13、`ui-framework` 4 处
  引用现在都是死引用（共 82 处）。`ui-app` 与客户端的旧 `files/*` 视图仍保留为行为参考。
- 保留的资产：`resources/atom-material-icons/` 的 7 个 SVG 仍在磁盘上（Files 树的文件类型
  图标），但已无代码消费者——图标迁 NSH 时直接取用，不要重新画。

### 用"注释掉 module"消除死引用，工作区恢复可编译（2026-11-09）

用户口径：死引用可以**暂时把 module 注释掉**，优先保证不编译失败；源码保留为参考。

#### 手法（每个 crate 一致）

1. 父模块里 `// mod x;` 注释掉引用被删 API 的模块，并在注释里写明"移除日期 + 恢复需要哪些依赖"。
2. 顶层 `lib.rs` 只声明中立模块，文件保留 `navigator.rs`/`git.rs` 之类薄模块文件，公开路径不变。
3. 集成测试/示例用 `autotests = false` / `autoexamples = false` 停掉自动发现（文件保留在 `tests/`、`examples/`）。
4. 依赖按编译需要裁剪，恢复清单写进 `Cargo.toml` 注释；根 `[workspace.dependencies]` 里已无人使用的条目同样注释掉。
5. 中立模块里因此变成"无人调用"的 API 用**提升可见性**（`pub(crate)`→`pub`、`pub use` 到 `lib.rs`）解决 dead-code，不用 `allow(dead_code)` 掩盖。

#### 逐 crate 结果

| crate | 现状 | 保留编译的中立内容 | 被注释的模块 |
| --- | --- | --- | --- |
| `ui-shell` | 中立 | `ShellPanelPreferences`、`NoticeKind`/`ShellNotice`/`ShellState`（按 `(kind,message)` 去重） | `chrome`、`view`（band/drawer/resize） |
| `ui-settings` | 中立 | `SettingsState`/`SettingsIntent`/`SettingsPreferences`（原 `gpui` feature 已删，`is_closing` 提升为 `pub`） | `view`（桌面设置页） |
| `ui-workspace` | 中立 | `navigation::model`（有序行、disclosure、rename target） | `dock`、`registration`、`snapshot`、`navigation` 视图与 rows |
| `ui-framework` | 中立 | `identity`（`HostScope`/`PanelKey`/`PanelKind`） | `close`、`dock`、`panel`、`registry`、`snapshot`、`window` + 12 个集成测试 |
| `ui-terminal` | 中立 | `frame`、`input_protocol`、`runtime`、`settlement`、`test_support`（12 项测试） | `brand`、`lifecycle`、`host`、`panel`；`native_cell_paint` 测试与 `scroll_latency` 示例停用 |
| `ui-app` | 中立 | `background`、`instrumentation`、`lifecycle`、`logging_shutdown`、`ports`、`startup`（5 项测试） | `app`、`client`、`hosting`、`launch`、`persistence` + `tests/shared_band.rs` |
| `ui-subagents` | **空壳** | —（`subagents/model.rs` 表面中立，但调用 `crate::stream::live_messages`，需先拆 stream） | 全部 |
| `ui-sessions` | **空壳** | —（`controller/` 5,952 行近乎中立，但签名仍引用 `crate::panel::SessionPanel` 与 `crate::resource`） | 全部 + `tests/retained_sessions*` |
| `ui-files` | 中立（上一轮） | 树模型/投影/ports/client/git port/copy | — |
| `ui-theme`、`ui-syntax`、`ui-text`、`ui-message` | 中立（前几轮） | — | — |
| `client-daemon-tests` | **空壳** | —（socket 套件全部驱动已删的 UI 面） | 全部 `tests/*` |
| `test-support` | 部分 | `backend`/`performance`/`pi` | `app`（hosted test app 装了已删的 theme/component 注册） |
| `apps/octarium-client` | 默认只编 NSH | `ipc`、`nsh` | `ui` feature 退役，`app`/`files`/`windows`/`workspaces`/`loader`/… 全部注释；`tests/writers.rs` 移入 `tests/ui-reference/` |

#### 顺带解决的图级冲突

`ui-syntax` 的 `syntect` 由 `default-onig` 改为 `default-fancy`，从而与 `nsh-base`
（fancy-regex）在同一 workspace 图中共存，workspace 级构建不再在 `nsh-base`
（`StateLevel: !Send`）处失败。代价已验证：`nextest -p octarium-ui-syntax --lib`
仍 **10 通过**，但耗时从约 5.6 s 涨到 **102 s**（fancy-regex 更慢）——这是可接受的
构建换性能，但要在恢复高亮性能时重评（onig 与 nsh 不能共存）。

#### 验证（这是迁移以来第一次全绿）

- `cargo check --workspace --all-targets --all-features`：**0 error**。
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`：**0 error**。
- `cargo fmt --all -- --check`：干净。
- `cargo nextest run --workspace --lib`：**2,058 通过、0 失败**。
- 仅剩既有 `nix 0.28` future-incompat 提示（非本次引入）。

#### 覆盖损失（明确记录，不当成通过）

停用后不再被编译的测试：`ui-sessions` 全部测试（含 retained session/authority 断言）、
`client-daemon-tests` 的整套 socket 级 Backend 回归、`ui-files`/`ui-settings`/`ui-shell`/
`ui-subagents`/`ui-app` 的视图测试、`ui-framework` 的 12 个 hosted dock 测试。
这些断言的行为现在只存在于源码里，恢复编译前不得声称已覆盖。

#### 下一步（把空壳填回中立）

1. `ui-sessions`：把 `controller/` 签名里的 `SessionPanel`/`SessionResource` 依赖切断
   （opening、close、commands 三处），即可让 5,952 行客户端权威逻辑回到编译。
2. `ui-subagents`：把 `stream.rs` 的 `live_messages`/`live_projections` 拆到中立模块，
   `subagents/model.rs` 即可独立编译。
3. `client-daemon-tests`：改为 headless 宿主（不经 UI 面）重开 socket 套件——这是
   Backend 唯一的端到端回归，优先级高于视图。

### 骨架回填第一批 + 参考源移出 src（2026-11-09）

#### ui-subagents：model + stream 中立半区恢复编译

- 之前记的"`subagents/model.rs` 只是表面中立"已修好：把 `stream.rs` 里 GPUI 渲染段
  （`render_subagent_stream`/`render_uncaptured_body`/`render_observed_body`、
  `StreamEvidence`/`render_stream`/`TaskEvidence`、GPUI 版 `evidence_tests`、`canonical`
  视图模块）就地注释，保留中立半区（`live_messages`/`live_projections`/
  `coherent_inspection`/`has_unrecovered_content_loss`/`active_history_ids`、
  evidence key 与 `ChildEvidenceCache`）。
- 中立项因失去视图调用方而变成死代码，按既定做法**提升可见性**（`pub(crate)`/私有 →
  `pub`）而非 `allow(dead_code)`。`subagents/model.rs` 同样恢复为 `pub`。
- 结果：`ui-subagents` 从空壳恢复为中立 crate（依赖只剩 `octarium-domain` + `serde_json`，
  测试另需 `octarium-pi`），`nextest -p octarium-ui-subagents --lib` **22 通过**。

#### 参考源码移出 `src/`

- 现象：注释掉 `mod` 后，被禁用的 `.rs` 文件仍留在 `src/` 里，被工具链当作"无关联源文件"
  分析，报出指向已删 crate 的级联错误（例如 `stream/canonical/tests.rs` 找不到
  `gpui_kit`/`octarium_pi`）。构建本身是绿的，但会污染诊断。
- 处理：把每个 crate 里**不可从 `lib.rs`/`main.rs` 到达**的 `.rs` 全部用 `git mv` 移到
  该 crate 根的 `reference/`（保持相对路径）。`src/` 从此只放能编译的模块。
  共移动 **357 个文件**：ui-sessions 154、ui-app 47、octarium-client 44、ui-subagents 26、
  ui-workspace 23、ui-terminal 19、ui-framework 18、ui-settings 15、ui-shell 10、test-support 1。
- 每个受影响 `lib.rs` 的注释里补了一句：参考源码在 `reference/`，因此不参与编译、也不会被
  工具链误判为孤立模块。原先用 `// mod x;` 保留的声明同时保留，作为恢复清单。

#### 验证（仍为全绿，且比上一轮多 22 项）

- `cargo check --workspace --all-targets --all-features`：0 error。
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`：0 error。
- `cargo fmt --all -- --check`：干净。
- `cargo nextest run --workspace --lib`：**2,080 通过**（较上一轮 +22）。

#### 修正一条上轮判断

上一轮把 `ui-sessions` 的"3 处引用"当成可直接切断，实测不成立：`controller.rs` 自身
`use gpui_kit::{AppContext, Entity, Window}`，`OwnedSession` 持有 `Entity<SessionPanel>` 与
`Entity<SessionResource>`，而 12 个子模块统一通过 `super::SessionController` + `AppContext`
回调工作。也就是说 5,952 行"中立"只是**没有直接写 gpui 类型**，其调用约定仍是 GPUI。
要回填必须先做一次设计动作（把 `AppContext`/`Window`/`Entity<SessionPanel>` 换成注入式
host trait + 不透明 panel 槽位），不是机械切断。该决定待定，`ui-sessions` 目前仍是空壳，
源码在 `crates/ui-sessions/reference/`。

### 恢复 socket 级 Backend 回归：client-daemon-tests 回到 headless（2026-11-09）

上一轮把 `client-daemon-tests` 整体停掉（`autotests = false`），代价是 Backend 唯一的端到端回归
消失。本轮确认：这套测试**绝大多数本来就是 headless**（只经 socket + `octarium-client` 的
`ipc` 层），只有两个套件需要 UI：`client_startup`、`client_ui`。

#### 做法

- 恢复原 manifest 的 dev-dependencies（`octarium-client`、`octarium-daemon-manager`、
  `octarium-protocol`、`octarium-transport`、`octarium-wire`、`octarium-store`、
  `alacritty_terminal` 等），删除 `ui-tests` feature 与它的两个 GPUI 依赖
  （`gpui-kit`、`octarium-ui-app`/`-files`/`-terminal`）。根 workspace 恢复
  `octarium-client` 条目（上一轮被注释掉）。
- 两个 UI 套件与 `pty/replay.rs` 里唯一依赖 UI 的用例移出自动发现：
  `tests/reference/{client_startup,client_ui}.rs`；`production_observer_restores_modes_once_and_accepts_live_disables`
  用 `#[cfg(any())]` 停用并注明原因。其余 10 个套件保持原名原位。
- 运行方式沿用仓库既有入口 `scripts/test_client_daemon.py`（它负责构建 daemon/supervisor 并注入
  `OCTARIUM_TEST_DAEMON`/`OCTARIUM_TEST_SUPERVISOR`）。

#### 验证

- `python3 scripts/test_client_daemon.py`（全部套件，`--no-fail-fast`）：
  **69 通过、0 失败、3 skipped**，耗时约 42 s。覆盖 handshake、lifecycle、backend_events
  （含 close/permission/recovery ownership、stop_work）、pty（含 managed agent）、roundtrip、
  workspace_client、management、installed_pi 等。
- `cargo check --workspace --all-targets --all-features`：0 error；
  `cargo clippy … -D warnings`：0 error；`cargo fmt --all -- --check`：干净。

#### 仍需 UI 宿主的两个套件

`client_startup`（启动 worker + `ui_app::client::StartupView`）与 `client_ui`（真实窗口）
现在在 `tests/reference/`。要让它们回到自动发现，需要先给 `ui-app` 的 `client`/`startup`
面重新中立化（它们依赖被注释的 `app`/`hosting` 模块），这属于 P4/P6 范围，不是本轮的
headless 恢复。

#### 更正一条上一轮的记录

上一轮写"`client-daemon-tests` 整套 socket 回归停用"，实际只有 2 个套件真的依赖 UI；
把整包停掉是过度保守，本轮已修正为"只停 UI 套件"。

### 测试口径澄清：octarium-host 必须串行（2026-11-09）

全量验证时发现一个与迁移无关、但会被误判为回归的现象：`cargo test -p octarium-host --lib`
（libtest 默认并行）有 **5 项失败**，全部报 `Busy: registry durable mutation is contended`；
同一棵树用 `cargo test -p octarium-host --lib -- --test-threads=1` 是 **110 通过 / 0 失败**，
`cargo nextest run --workspace --lib` 也全绿。

原因：这些 backend_host 测试共享进程内同一份 durable registry，libtest 把它们跑在**同一进程的
多线程**里会互相抢锁；nextest 默认**每个测试一个进程**，天然隔离。仓库既有的
`scripts/test_client_daemon.py -- cargo test --workspace --all-targets -- --test-threads=1`
已经覆盖这一点。已在 `crates/host/README.md` 的 Checks 段补明这两条命令为何会给出不同结果。

另核对：`cargo test --workspace --all-targets --no-run` 0 error（所有测试目标可编译），
`cargo test --workspace --doc` 3 通过。

### GPUI 完全退出构建图（2026-11-09）

把中性化、注释禁用、参考源移出 `src/` 做完以后，依赖图里已经没有任何 GPUI 包：

- `cargo tree -i gpui-kit` → `package ID specification gpui-kit did not match any packages`。
- `Cargo.lock` 计数：`gpui` 0、`gpui-kit` 0、`gpui-component` 0、`gpui-base` 0、`accesskit` 0、
  `fontdb` 0、`onig` 0、`mermaid-rs-renderer` 0。
- 仍在 lock 里的图形包来自 NSH 一侧（`naga`/`resvg`/`usvg` 由 NSH 渲染器引入）与
  `ui-syntax`（`syntect`/`two-face`，fancy-regex 引擎）。

这是"移除 GPUI crate"这条主线的完成点：**GPUI 不再是本仓库的依赖**，而不是仅从默认 feature 摘掉。

#### 当前全量验证状态

| 检查 | 结果 |
| --- | --- |
| `cargo check --workspace --all-targets --all-features` | 0 error |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | 0 error |
| `cargo fmt --all -- --check` | 干净 |
| `cargo test --workspace --all-targets --no-run` | 0 error（所有测试目标可编译） |
| `cargo nextest run --workspace --lib` | 2,080 通过 |
| `python3 scripts/test_client_daemon.py` | 69 通过 / 3 skipped |
| `cargo test --workspace --doc` | 3 通过 |

#### 还没做完的（都需要设计决定，不是机械动作）

1. `ui-sessions` 空壳（源码在 `reference/`）：回填需要把 `AppContext`/`Window`/
   `Entity<SessionPanel>` 换成注入式 host trait + 不透明 panel 槽位。
2. `client_startup`/`client_ui` 两个套件（源码在 `tests/reference/`）：要回到自动发现，
   需要先中立化 `ui-app` 的 `client`（503 行、10 处 dock/window 类型）与客户端 `app/startup*`
   （17.5K + `remote.rs`）。
3. 中立内核目前**没有消费者**：`ui-files`(1.7K)、`ui-terminal`(1.1K)、`ui-workspace`(240)、
   `ui-subagents`(约 1.3K)、`ui-settings`(154)、`ui-shell`(98)、`ui-framework`(70)、
   `ui-app`(878) 都可编译、有测试，但 NSH 还没接线；下一步价值最高的是让 NSH 真消费其中一块
   （建议 `ui-terminal::input_protocol` 或 `ui-files` 的 tree model），而不是继续拆代码。

### 文档同步、架构守卫修复、ui-sessions 中立核心（2026-11-09）

用户要求：做清理清单里的 1（文档/索引同步）、2（修复架构守卫），并把 `ui-sessions` 的中立状态处理好。

#### 1. 文档/索引同步（已删 crate 的现行描述）

- 仍在"当状态描述"已删 `octarium-component`/`octarium-ui-composer` 的现行文档已改写：
  `DESIGN.md`（控件行 + 失效的高频控件规则 + 6 条旧控件条目注明已删）、
  `docs/code-index/verification.md`、`docs/spec/architecture/directory-structure.md`（表行标删除 +
  不再列出该包）、`docs/spec/ui/ui-module-guidelines.md`（3 处：依赖、实现归属、"共享控件"规则）、
  `docs/spec/ui/ui-style-system.md`、`crates/ui-terminal/README.md`（依赖说明改指
  `octarium-domain::settings::shortcuts`）。
- 三份以该控件包为主题的规范补"已退役"横幅，内容保留为历史：
  `docs/spec/ui/ui-component-foundations-contract.md`、`ui-component-inventory.md`、
  `ui-component-inventory.json`（加 `retired` 字段）。
- 刻意不改：`docs/plans/{11-02,10-29}/*`、`research/*`、`records.md` 属按日期历史回执；
  `local-crate-dependencies*` 是生成物，已有"待重新生成"横幅。

#### 2. 架构守卫修复并重新启用

- `crates/ui-framework/tests/architecture.rs`（std-only，3 项）：`member_dir` 去掉已删包的目录映射；
  framework 允许依赖集改为空；共享路径白名单按现状改为
  `ui-framework` 无依赖、`ui-theme`→`domain`、`ui-syntax`→`syntect`、`ui-sessions`→api/domain/i18n/ui-message。
- `crates/ui-framework/tests/ui_architecture.rs`（22 项生效）：更新 `UI_CRATES`、facade 期望
  （ui-app 现在声明 background/instrumentation/lifecycle/logging_shutdown/ports/startup）、
  `required` 模块清单换成当前 `src/` 布局；两项以已删控件包/已移走的 panel codec 为主题的守卫
  （`shared_components_have_feature_consumers_*`、`shared_panel_codec_has_no_host_dependency_*`）
  连同说明一起注释掉。
- 两者用显式 `[[test]]` 条目重新纳入（`autotests = false` 只管住已移到 `reference/` 的视图测试）。
  结果：`cargo test -p octarium-ui-framework --tests` **3 + 22 全过**。

#### 3. ui-sessions：从空壳恢复出中立核心

- 回填为 `src/`（3,510 行）：`resource.rs`（+ `resource/{client,observation}` 与其测试）、
  `input_policy.rs`、`controller/typed_client.rs`（+ `typed_client/{commands,tests}`）、
  薄 `controller.rs`。这些是"服务端拥有执行、客户端只持有观察/草稿/送达策略"的那半边：
  保留资源状态、typed command/result 相关性、输入投递策略。
- 仍留在 `reference/`：`SessionController`、`AppContext` 驱动的 12 个子模块、全部面板/视图、
  `handle`/`host`/`draft_image`，以及 GPUI 版 test fixture。原因已写进 `controller.rs` 注释：
  这些模块统一以 `super::SessionController` + `gpui_kit::AppContext` 为调用约定，回填需要
  host-trait 设计，不是机械动作。
- 依赖：`api`/`domain`/`i18n`/`ui-message`；dev 需 `pi`/`logging`/`test-support`（根 workspace
  恢复 `octarium-test-support` 条目）。
- 中立项的死代码按既定做法提升可见性；唯一例外是 `typed_client/tests.rs` 里只服务参考测试的
  `CommandBackend` 方法，用带 reason 的 `#[allow(dead_code)]` 标注。
- 验证：`cargo nextest run -p octarium-ui-sessions --lib` **24 通过**；
  `clippy --all-targets -D warnings` 干净；`fmt --check` 干净。

#### 顺带修掉的闸门噪音

- `apps/octarium-client`：`nsh` feature 精简为实际使用的依赖（去掉 ui-files/ui-subagents/ui-workspace，
  保留 ui-settings——`nsh/controller/preferences.rs` 真的用它）；未用的 optional 依赖注释掉。
- NSH 测试代码的 3 处 clippy 错误：`connection.rs` 把 `mod completion_tests` 移到文件末尾、
  `ConversationDrafts::default()` 后赋值改为结构体初始化；`agent_picker/tests.rs` 的复杂静态类型
  提取为 `StepFn` 别名。

#### 全量验证

| 检查 | 结果 |
| --- | --- |
| `cargo check --workspace --all-targets --all-features` | 0 error |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | 0 error |
| `cargo fmt --all -- --check` | 干净 |
| `cargo nextest run --workspace --lib` | **2,140 通过** |
| `cargo test -p octarium-ui-framework --tests` | 3 + 22 通过（守卫恢复） |
| `python3 scripts/test_client_daemon.py` | 69 通过 / 3 skipped |

### 设计草案：host trait 与 startup 接缝（2026-11-09）

按用户要求，为剩下两处"需要设计决定"的项写了设计：
[design-host-trait-and-startup-seam.md](design-host-trait-and-startup-seam.md)。要点：

- `ui-sessions`：耦合的是一个 trait（`AppContext`）而不是运行时；控制器真正的宿主需求只有
  `notify()`×13、`Entity<SessionResource>`×9、`Entity<SessionPanel>`×5、5 个面板端口方法、
  `cx.new`×2、`cx.add_window_view`×1（仅测试），**0 处 `window.`**。设计为
  `SessionHost` + `SessionResourceHandle` + `SessionPanelPort` 三个 trait，6 步迁移，
  收益是 ~2,000 行控制器测试脱离 GPUI。
- `client_startup`：测试本身 **0 处 gpui**；依赖闭包约 3.8k 行，32 处 gpui 引用只属于三类形状
  （`BackgroundExecutor`、`DockAreaState`、dock 目标与 `Window`/`App` sink）。设计为
  `BackgroundTasks` trait + `DockSnapshot` + `client/gpui.rs` 子模块。
- `client_ui`：判定**不中立化**，它是 GPUI 窗口测试，由 NSH 原生验收取代。
- **零开销约束（用户补充要求）**：两处 seam 必须静态派发——`SessionController` 泛型于
  `SessionHost`、句柄 `Copy`、`update` 就地 `&mut`、`BackgroundTasks::spawn` 泛型不装箱；
  trait 有意不做成 object-safe，禁止 seam 退化成运行期插件层。并要求把"零开销"变成可回归断言：
  中立测试宿主加计数分配器（一次 tick 断言 0 分配）+ `cargo asm`/LLVM IR 检查 notify 与面板
  命令处没有间接调用，两项进 implement.md 的 P6 验收项。

本轮只出设计，未改代码；全量门禁状态与上一轮相同（check/clippy 0 error，2,140 项 lib 测试，
69 项 socket 测试）。

### 实施第 1 步：ui-sessions host seam（2026-11-09）

按 [design-host-trait-and-startup-seam.md](design-host-trait-and-startup-seam.md) §2.3 第 1 步落地，
纯增量、不改任何控制器行为。

- 新增 `crates/ui-sessions/src/host.rs`：`SessionHost`（关联类型 `Resource`/`Panel`，泛型
  `create_resource`/`create_panel`，`notify`）、`SessionResourceHandle: Copy`（就地
  `read`/`update`）、`SessionPanelPort: Copy`（5 个面板命令）。三个 trait 均**不是** object-safe，
  从语言层面禁止 seam 退化成运行期插件层。
- 把 `QueueTarget`/`QueueCard`/`QueueAction`/`QueueRestore`/`QueueMode` 从
  `reference/controller/queue.rs` 移进 `host.rs`（面板端口要携带它们，且本就是纯数据）。
- 零开销体现在代码形状：句柄 `Copy`、回调泛型单态化、`update` 走 `&mut` 就地改；测试宿主用
  arena 索引（`TestResource(usize)`/`TestPanel(usize)`）而不是 `Rc<dyn …>`，因此测试里的
  句柄传递与生产里 `Entity` 传递同为寄存器操作。
- 3 项新测试：句柄 `Copy` 且 5 个面板命令都能送达（含 locale）、`notify` 每次调用转发一次、
  `QueueCard` 可移动且不携带渲染类型。
- 验证：`cargo nextest run -p octarium-ui-sessions --lib` **27 通过**（24 → 27）；
  `clippy --all-targets -D warnings` 干净；`fmt --check` 干净。

#### 第 2 步的实测改动面（供下一步直接执行）

对 `reference/controller.rs` + 11 个子模块（不含 `tests.rs`）统计：

| 需要改的东西 | 次数 |
| --- | --- |
| `<C: AppContext>` 泛型参数 | 63 处文本出现（约 40 个签名） |
| `cx.notify()` | 13 |
| `cx.new(...)` | 2（`controller/opening.rs:71,78`） |
| `Entity<…>` 字段/参数 | 9 |
| `panel.update(cx, …)` | 8 个调用点 |
| `window.` 方法调用 | **0**（16 处只是把 `Window` 透传给 `cx.new`/`set_locale`） |
| `VisualTestContext`（测试） | 19（属第 5 步的中立测试宿主） |

结论：第 2 步是机械替换（签名去泛型 → 用 `self.host`，`Entity` → 关联类型，
`panel.update(cx, …)` → 端口调用，`window` 参数删除），没有需要重新设计的借用关系；
风险集中在第 4 步的 notify 时序，已在设计文档里写明用 `RecordingHost` 断言次数。

### 第 2 步尝试与回退（2026-11-09）

尝试把 `reference/controller.rs` + 11 个子模块（4,045 行）一次性迁进 `src/` 并去 GPUI 化。
**结果：回退，工作树保持第 1 步的绿色状态。**

#### 实际进展（可复用的数据）

脚本化机械替换（去 `gpui_kit` import、去 `<C: AppContext>`、`Entity<T>` → `H::*`、
`.read_with(cx, |r, _|` → `.read(|r|`、面板命令去 `cx` 实参、调用点去 `, cx`）：
错误数 **193 → 43**。剩余错误集中在 `authority/close.rs`(94→5) 与 `authority.rs`(63→12)
的 `cx` 残留 notify 站点，以及 `impl` 泛型化。这说明**形状是可机械化的**。

#### 为什么回退

最后一轮为省事用了一条全局正则
`SessionController(?!<) → SessionController<H>`，它同时命中了类型以外的位置，产生
`SessionController<H><H>`、把 `//!` 模块文档挤到非文档注释位（"expected outer doc comment"）
等语法级破坏，错误重新涨到 43 且含 parse error。顺手修比逐个文件重做更不可靠，
于是按"宁可回退也不留半迁移状态"撤回。

#### 结论与下一步的具体做法

- 第 2 步**不要**再用跨文件正则。按文件做，每个文件独立编译验证，顺序（由依赖浅到深）：
  `settings.rs`(13) → `projection.rs`(10) → `commands.rs`(35) → `runtime.rs`(41)
  → `lifecycle.rs`(70) → `opening.rs`(104) → `queue.rs`(115) → `restoration.rs`(153)
  → `inspection.rs`(196) → `drafts.rs`(334) → `authority.rs`(1,634) → `authority/close.rs`(992)
  → `controller.rs`(347)。
- 每个文件的四类改动（已确认模式稳定）：
  1. `fn foo<C: AppContext>(&mut self, …, cx: &mut C)` → `fn foo(&mut self, …)`
  2. `panel.update(cx, |panel, cx| panel.X(…, cx))` → `panel.X(…)`（端口方法取 `&self`）
  3. `resource.update(cx, |r, cx| { …; cx.notify(); })` → `r.update(|r| …); self.host.notify();`
  4. `impl SessionController` → `impl<H: SessionHost> SessionController<H>`
- `OwnedSession`/`SessionController` 的泛型化只改定义处与 `impl` 头，类型位置用
  `SessionController<H>`；不要用"全局替换标识符"。
- `mod tests;` 暂时继续注释（第 5 步配中立测试宿主时再开）。
- 成本估计：12 个文件 × 4 类改动，加上 13 处 notify 提升；按单文件验证应能在一次会话内完成。

第 1 步（`host.rs`）的成果保留：27 项测试、clippy/fmt 干净、`SessionHost`/
`SessionResourceHandle`/`SessionPanelPort` 与 `Queue*` 中立类型都在。

### 第 2 步完成：ui-sessions 控制器脱离 GPUI（2026-11-09）

`reference/controller.rs` + 11 个子模块 + `authority/close.rs` 共 **4,496 行**迁入 `src/`，
**零处 GPUI 引用**（`crates/ui-sessions/src` 内已搜不到 `gpui`/`AppContext`/`Entity<`）。

#### 迁移后形状

- 宿主面 = `host.rs`（276 行，3 个 trait + 2 个关联类型 + `Queue*` 中立类型 + 3 项测试）。
- 控制器侧调用点：`self.host.notify()` **14**、`create_resource`/`create_panel` 各 1、
  资源句柄 `read`/`update` 若干、面板端口方法 8 处（`show_command_failure`/`prepare_queue_restoration`/
  `set_queue_cards`/`set_locale`/`finish_queue_action`）。
- `Entity<SessionResource>`/`Entity<SessionPanel>` → `H::Resource`/`H::Panel`（`Copy` 句柄）；
  `panel.update(cx, |p, cx| p.X())` → `p.X()`；`cx.notify()` → `self.host.notify()`；
  `cx.new(...)` → `self.host.create_*`；`window` 参数全部消失。
- `SessionController<H: SessionHost + 'static>`：`'static` 是唯一的额外约束，来自
  `SubagentInspectionSink` 的 `Rc<dyn Fn>`（该 sink 现在也不再接收 `&mut App`）。
- `ObservationRefreshReceipt` 从 `handle`（reference）迁到 `controller.rs`，`lib.rs` 重导出。

#### 验证

- `cargo check -p octarium-ui-sessions --all-targets`：0 error、0 warning。
- `cargo nextest run -p octarium-ui-sessions --lib`：**28 通过**（第 1 步 27 + 控制器面 1）。
- `cargo clippy -p octarium-ui-sessions --all-targets -D warnings`：干净；`fmt --check` 干净。
- `cargo check/clippy --workspace --all-targets --all-features`：0 error。

#### 仍需处理（第 5 步）

`controller.rs` 里 `mod tests;` 仍注释：控制器测试（`reference/controller/tests/`，
19 处 `VisualTestContext` + 492 行主测试）需要一个中立测试宿主（`TestHost` 已有雏形在
`host.rs` 的测试模块）。届时把 `#[allow(dead_code)]`（现挂在 `pub mod controller;` 上，
理由写的是"等 NSH 接线"）一起移除。

### 第 5 步（第一批）：中性测试夹具入库（2026-11-09）

控制器测试共 **18.8k 行 / 25 个文件**，原夹具完全绑在 `gpui_kit::TestAppContext` +
`VisualTestContext` + 真实 `SessionPanel` 实体上。本轮先把**夹具层**落地：

- `reference/controller/tests/{owner.rs,runtime.rs}`（444 + 221 行，0 处 gpui）迁入
  `src/controller/tests/`：`FixtureOwner`（真实 `LocalBackend` + `LocalBackendWorker` +
  workspace registry + fake runtime）与 `FakeRuntime`（进程传输 fixture）。
- 新增 `src/controller/tests.rs`：`mod owner; mod runtime;` + 夹具共用的
  `Arc/Mutex/Path/Duration/SessionId` 别名。`controller.rs` 的 `mod tests;` 重新启用
  （当前只声明夹具，不含测试体）。
- 依赖补充（dev）：`anyhow`、`octarium-agent-protocol`、`octarium-host`、`octarium-logging`、
  `octarium-pi`（`test-support` feature）、`octarium-service`、`octarium-sessions`、
  `octarium-store`、`octarium-test-support`、`serde_json`、`tempfile`。
- 验证：`cargo check -p octarium-ui-sessions --all-targets` 0 error；lib 测试 **28 通过**；
  clippy `-D warnings` 干净；fmt 干净；工作区 check/clippy 0 error。

#### 剩余：测试体移植配方（22 个文件 / 约 18.6k 行）

每处改动都是固定 6 条（已在本轮逐条核对过原文件）：

| 原写法 | 中立写法 |
| --- | --- |
| `#[gpui_kit::test] fn t(cx: &mut TestAppContext)` | `#[test] fn t()` |
| `let (probe, cx) = probe_with_backend(cx, h, ws)` | `let probe = Probe::with_backend(h, ws)` |
| `probe.root.update_in(cx, \|_, _window, _cx\| …)` | 直接调控制器方法 |
| `open(&probe, cx, "id")` / `drain_all(&probe, cx)` | `open(&probe, "id")` / `drain_all(&probe)` |
| `resource_entity(&probe, &id).read_with(cx, \|r, _\| …)` | `.read(\|r\| …)` |
| `controller.respond_to_extension(&id, ans, cx)` | `controller.respond_to_extension(&id, ans)` |

仍待补的一块基础件：把 `host.rs` 里 `#[cfg(test)] mod tests` 的 `TestHost`/arena
提取成 `#[cfg(test)] pub(crate) mod test_host`，再写 `tests/harness.rs` 的
`Probe { host, controller: Rc<RefCell<SessionController<TestHost>>>, owner, _session_root }`
与 `drain_all`/`open`/`resource_entity`/`summary`。原 `pump_backend` 依赖的
`controller.step()` 在控制器里已不存在，改由 `drain_with_budget` 驱动（语义一致：
先推进后端，再在预算内采用观察）。

### 事故记录：nsh/ui 分层整理中误删 UI 呈现层（2026-11-10）

在把 `apps/octarium-client/src/nsh/ui` 按界面分层搬迁时，为回退一次失败的分层尝试执行了
`git reset` + `rm -rf`，**删除了 16 个 UI 呈现层文件**：`layout.rs`、`style.rs`、`material.rs`、
`navigation.rs`、`session_panel.rs`、`transcript_panel.rs`、`payload_panel.rs`、
`permission_panel.rs`、`attachment_panel.rs`、`editor.rs`、`editor_binding{.rs,/tests.rs}`、
`native_editor{.rs,/platform.rs,/platform/tests.rs,/protocol.rs,/protocol/tests.rs}`、
`completion{.rs,/tests.rs}`、`completion_panel.rs`、`settings_panel{.rs,/tests.rs}`、
`agent_picker{.rs,/tests.rs}`、`navigation/tests/mounted.rs`。

**为什么无法从 git 恢复**：这些文件的最终版本从未 `git add`（迁移一直以工作树形式推进，
最后一次暂存早于后续编辑），`git fsck` 里只有更旧的快照；APFS 无本地快照。

**已保全**：
- 控制器层完整（`nsh/controller/` 19 个文件，已按 connection / draft / queue / session / agent
  分组，可编译）。
- `ui/app.rs`（147 行，根组合，定义了各层必须提供的 API）与 `ui/state.rs`（1,209 行）仍在。
- 从历史会话记录里取回 8 个文件的**旧版本**（行数明显小于最终版，例如 `completion.rs` 251 vs 451），
  已移入 `ui/reference/` 仅作重写参考，不参与编译。

**决定（按用户指示：UI 目标以 Modern preview 为准）**：不再尝试逐字节恢复，改为
**按分层结构用 Modern 目标重写 UI 呈现层**，以 `ui/app.rs` 与 `ui/state.rs` 的需求为契约，
逐层落地并保持可编译：`shell`（layout/style/material/navigation）→ `reading` →
`composer` → `completion` → `settings`。

### 重写 target：ui 分层与 Modern 契约（2026-11-10）

按用户指示（UI 以 Modern preview 为目标、按界面分层）重写 `nsh/ui`。当前进度与契约：

**已重写（Modern 目标，可编译）**
- `ui/shell/style.rs`：Modern 唯一入口。`color(role)`/`tint(role, opacity)` 取自
  `octarium_ui_theme::design::color()`；`tokens()` 把 28 个 shadcn token 名绑到 Modern 角色
  （background/foreground/card/popover/primary/secondary/muted/accent/destructive/border/
  input/ring/selection/sidebar*），`radius = shape::CONTROL`；`ModernStyled` 提供
  `modern_type(TypeRole)`/`modern_secondary`/`modern_pane`/`modern_inset`/`modern_reading`；
  配方 `action()`/`row()`/`primary_action()`；re-export `design::{ColorRole, TypeRole,
  breakpoint, dimension, material, shape, space, state, typography}`。
- `ui/shell/layout.rs`：`Mode::{Compact,Medium,Expanded,Wide}` 由 Modern 断点决定；
  安全区尺寸、`measured(&Bounds<Points>)`、`desktop/short/navigation_visible/
  conversation_visible/navigation_width/inset/gap/reading_width`。
- `ui/shell/material.rs`：`register()`（AppKit 宿主待接）+ `mount()`（`SHELL_TINT` 实底回退）。
- `ui/shell/navigation.rs`：按 `ProjectRow.id` 分组 `WorkspaceRow`（`project_id` 身份），
  `style::row()` + `select_workspace()`，宽窄只切样式（不重建子树）。
- `ui.rs` 已改为分层门面；`app.rs`/`state.rs`/`nsh.rs` 的路径已指向新分层。

**待重写（下列契约由未损坏的 `state.rs` 精确给出）**
| 模块 | 必须提供 |
| --- | --- |
| `completion/menu.rs` | `Completion::{default, policy, rows, is_blocked, retry_scope}`、`Scope{}`、`Intent`、`Insertion`（作为 trait 导入） |
| `composer/binding.rs` | `Binding::{new, latest_adopted_snapshot}`、`Effects{adopted}`、`Proposal{}`、`Source` |
| `composer/native.rs` | `register(&Components)`、`EditorEvent`、`EditorRequest`、`CompletionEvent`、`CompletionPolicy`、`EventKind::{Rejected,…}` |
| `reading/session_panel.rs` | `session_panel(state, layout)` |
| `settings/panel.rs` | `SettingsPanel::{new, trigger, panel}` |
| `settings/agent_picker.rs` | `agent_picker(..)`、`Selection::default()` |

当前 `cargo check -p octarium-client`：约 20 errors，全部是这些未重写模块 + 少量路径引用，
没有结构性设计问题。

### 重写契约提取（由未损坏的 state.rs 反推，2026-11-10）

`ui/state.rs`（1,209 行，未损坏）逐项调用下列模块，构成重写的精确契约：

**`completion/menu.rs`**
- `Completion`：`Default`、`Signal<Completion>`、方法 `policy(&self) -> Option<CompletionPolicy>`、
  `rows(&self) -> Vec<Intent>`、`is_blocked(&self) -> bool`、`retry_scope(&self) -> Option<Scope>`、
  `selected(&self, &Intent) -> bool`、字段 `status: String`、
  `retry_matches(&self, &Scope) -> bool`、`discovery(&self) -> Option<(Request, Intent)>`、
  `refuse_admission(&mut self, String)`、`key(&mut self, &CompletionEvent) -> Option<Insertion>`、
  `accept(&mut self, &Intent) -> Option<Insertion>`、字段 `retry: bool`、`refusal: Option<String>`
- `Scope { request: u64, source: Source, snapshot: <adopted snapshot>, adopted: bool, target: <row.completion.target> }`
- `Intent`、`Insertion`（`insert_completion(&self, Insertion)` 使用）、`impl Insertion` 的插入语义

**`composer/binding.rs`**
- `Binding::new() -> Binding`、字段 `output: EditorRequest`、
  `Binding::latest_adopted_snapshot(&self) -> Option<(Source, Snapshot, bool)>`
- `Proposal { request: EditorRequest, source: Source, authority_request: u64 }`
- `Effects`：`Effects::adopted`（字段或方法）、`propose_ordinary(&mut Binding, Proposal, &Completion, &edits, &acks) -> Result<(), String>`
- `Source`：字段 `key: Option<SessionKey>`、`slot: DraftMode`、`binding: u64`、`restoration: u64`

**`composer/native.rs`**
- `register(&nsh_platform_macos::Components)`
- `EditorRequest`：字段 `text: String`、`selection: Option<..>`、`completion_precondition: Option<..>`、
  `editable: bool`、`status: String`、`accessibility_label: SharedString`、`request_id: u64`；`Clone`
- `EditorEvent`、`CompletionEvent`、`CompletionPolicy`、`EventKind::{Rejected,..}`、`CompletionEvent` 的 `key` 处理

**`settings/agent_picker.rs`**
- `Selection`（`Default`）、`choice_enabled(&<agent>, &SettingChoice) -> bool`、picker 视图

**`reading/session_panel.rs`** 已用生产投影 `controller::session::transcript::TranscriptRow`
（`id/title/status/summary/error/sections/group/nested/…`）与 `Section`
（`key/presentation/label/text/kind/language/formatted/markdown_context/image`）渲染。

下一步按 `completion → binding → native → 面板接线` 顺序重写，每层以本文契约为准并保持可编译。

#### composer/binding + completion 的完整契约（从 state.rs 逐行提取）

**`Binding`**（`composer/binding.rs`）
- `new() -> Binding`；字段 `output: EditorRequest`
- `propose(&mut self, Proposal, coordination_pending: bool) -> Result<(), String>`
- `propose_completion(&mut self, Proposal, adopted: &(Source, Snapshot, bool), guards: bool) -> Result<Option<u64>, String>`
- `receive(&mut self, &EditorEvent) -> Effects`
- `ready(&self, &Source) -> bool`、`retire_completion(&mut self, u64)`
- `latest_adopted_snapshot(&self) -> Option<(Source, Snapshot, bool)>`

**`Effects`**：字段 `adopted: Option<Proposal>`、`edit: Option<(Source, String)>`（`take()` 消费）

**`Source`**：`key: Option<SessionKey>`、`slot: DraftMode`、`binding: u64`、`restoration: u64`；`PartialEq`（与 `row.composer` 逐项比对）

**`Proposal`**：`request: EditorRequest`、`source: Source`、`authority_request: u64`；`Clone`（进入 acks）

**`EditorEvent`**：`kind: EventKind`、`current: <adopted current snapshot>`、`request_id: Option<u64>`，
以及捕获编辑所需的 text/selection；`EventKind::{Rejected, Adopted, …}`

**`EditorRequest`**：`request_id`、`text`、`selection: Option<..>`、`completion_precondition: Option<..>`、
`editable: bool`、`status: String`、`accessibility_label`；`Clone`

**`Completion`**（`completion/menu.rs`）
- 字段：`insertion: Option<Insertion>`、`status: String`、`retry: bool`、`refusal: Option<String>`
- 方法：`policy`、`rows`、`is_blocked`、`retry_scope`、`retry_matches`、`discovery`、`refuse_admission`、
  `key(&CompletionEvent) -> Option<Insertion>`、`accept(&Intent) -> Option<Insertion>`、
  `selected(&Intent) -> bool`、`adopted_scope(Source, current, u64)`
- `Scope { request: u64, source: Source, snapshot: Snapshot, adopted: bool, target }`

**`Insertion`**：`text: String`、`selection: ..`、`scope: Scope`、`proposal: Option<u64>`、
`confirmed: bool`、`version: u64`

**`Snapshot`**：至少 `editable: bool`（`state.rs` 会 `snapshot.editable &= row.composer.editable`），
并 `Clone`。

实现顺序建议：`native`（类型 + `register`）→ `binding`（propose/receive/ready/retire + Effects）→
`completion`（scope 同步、key/accept、adopted_scope）→ 面板接线（composer 输入区）。

## Files/Subagents：控制层合入、client UI 留作 Modern 恢复参考

用户要求在并行误删恢复期间继续合并，并明确仅本批 client UI 放入参考目录。
`controller/files.rs`、Connection 接线、`Model.files` 与测试正常注册；它们直接复用
共享 FilesTreeModel/projection 和已获取的 RemoteFiles，不另建 Backend 或树策略。
子代理事实投影保留在 `controller/session/subagents.rs`。两条 UI 候选及旧 App/session
挂载快照位于 `apps/octarium-client/reference/nsh-neutral-surfaces/`，避开再次被恢复工程
替换的生产 UI 目录，未覆盖恢复中的 Modern 页面。

候选 r1 各自通过独立复审；最终限定集成复审
`60a90e64-c023-4a4b-843a-f6f5fd352c36` ACCEPT。最终实际主树 ck、ckt、headless、
library Clippy `-D warnings` 通过，定向 nextest **91 passed / 30 skipped**，其中包括
7 项 Files actor、3 项原 Connection 与 1 项新增 passive-mirror 回归；共享 Files 15 项、
Subagents 22 项分别通过。186/182 候选结果重叠，旧 173 项 UI 控制不代表当前全部保留。
恢复中的主 UI/原生几何、IME、accessibility 与完整功能验收仍独立；LSP 对 state.rs 的
6 项 Scope-field 报错与 Cargo 通过不一致，记录为工具诊断分歧而非伪称已清除。

详见 [Files/Subagents 交接](handoffs/files-subagents-handoff.md)。证据与完整候选源码归档到 Git
common directory 的 `octarium-cleanup-archives/nsh-surfaces-20261110-034408/`；SHA-256
验证与完成工作树清理以其中 cleanup receipt 为准。未完成终端候选保留；本批未 stage、
commit 或 push，主树已有的外部暂存改动未被撤销。

### UI 分层再调整：reading → sessions，composer 归入其下，消息样式落地（2026-11-10）

按用户指示调整归属与命名，并补上原先缺失的消息渲染。

**命名与归属**
- `ui/reading/` 更名为 **`ui/sessions/`**：这一层的职责是"看会话"，`reading` 只描述了其中一面。
- 子模块按读者动作拆开，消除原先 `session_panel` / `sessions_panel` 的重名：
  - `sessions/list.rs` — 选中工作区的 retained 会话列表（`fn list(state, layout)`）
  - `sessions/conversation.rs` — 阅读列：会话头 + transcript + 输入框（`fn conversation`）
  - `sessions/message.rs` — 单条消息的容器与内容（`fn message_row`）
- **`composer` 纳入 `sessions/` 之下**（用户指定归属）：`sessions/composer.rs` +
  `sessions/composer/{binding,native,completion/{menu}}.rs`；原顶层 `ui/composer`、`ui/completion`
  不再存在。`ui.rs` 里保留 `native_editor` 的历史别名指向 `sessions::composer::native`。

**消息样式渲染（此前确实未实现）**
- `sessions/message.rs` 按生产投影的 `RowPresentation` 分容器：
  `User`（右对齐、`UserMessage` 底、`shape::MESSAGE` 圆角、无 section 时回退到 summary 文本）、
  `Assistant`（无卡片、阅读列直排）、`Inset`（工具结果，`Inset` 底 + `shape::INPUT`）、
  `Notice`（静默行）。`row.group`/`row.nested` 走 `group_row`：真实 title/status + `Danger` 错误色。
- 内容不再用裸 `text()`：Markdown / Code / Terminal / Plain 全部交给
  `octarium_ui_text::{TextDocument, native::{reading, ReadingKind}}`，因此强调、代码块、表格与
  原 transcript 投影一致；`SectionPresentation::{Code,Inset}` 额外包一层 `shape::CODE` inset 面。
- 输入框由 `message::composer_frame()` 统一（当前写明 composer 重建中，不假装可输入）。

**接线**
- `app.rs` 现在组合：`navigation` + `sessions::list` + `sessions::conversation` +
  `files::panel::files_panel` + `subagents::panel::subagents_panel`，可见性仍由各自 `style_when` 决定。
- `files::panel` 读的是**worker 发布**的 `FilesView`（`Connection::take_files`，由
  `FileBrowser::latest()` 非消费式读取，保留原有 `take()` 语义与其测试）；
  展开/收起提交 `FilesIntent`，scope 取自视图本身，不再向 worker 内部取。
- `subagents::panel` 读 `SessionRow.subagents`（`SubagentsView.inventory.runs`），
  按层级缩进渲染 label + `Debug` 状态；不授予 inspection/steering 权限。

**验证**：`cargo check --workspace --all-targets --all-features` 0 error；
`clippy --workspace --all-targets --all-features -D warnings` 0 error；`fmt --check` 干净；
NSH `nextest -p octarium-client --lib` **121 通过**。

### Files/Subagents 当前结构接入收口

随后按用户“参考目录基本迁移完，在现有结构处理”的要求，仅在现有
`ui/files/panel.rs`、`ui/subagents/panel.rs` 及相邻测试补齐接入，不恢复旧 App/session
或参考模块树。两份 Modern pane shell、宽度、标题、可见性保持不变；Files 改为响应
`Model.files`、exact scope/key 控件和手动刷新，呈现 loading/error/即时拒绝；Subagents
改为共享 `inventory_rows`，不再直接递归 raw inventory runs，保留实际 selected、完整
scope/target/generation、collapse 与 coverage/omission/disconnected/error 事实。

独立 current-structure review `9af7f516-b60b-4742-b3f9-ef151a1fb620` ACCEPT，7 个源码
哈希匹配；新增 1 Files + 8 Subagents Core 控制。复审检查点 100/100；最终收口实际
主树 **102 passed / 30 filtered**，100 个原名全部保留，另两项为并行 draft-persistence
owner 新增控制，不扩大本次 panel 源码接受范围。ck、ckt、headless、library Clippy
`-D warnings`、owned fmt 通过，normal/build 图无 GPUI。以上不包含原生OS/IME/
accessibility/geometry 或完整功能验收。

重复出现的 4 项缺模块与 6 项 Scope 字段 LSP 诊断已对照实际文件、错误 definition
解析及 Cargo 结果登记 false-positive；没有为缓存错误添加 dummy 模块/字段或源码
ignore。参考与所有中间证据仅归档，不继续恢复或移动它们。清理以
`octarium-cleanup-archives/nsh-surfaces-20261110-034408/cleanup-receipt.json` 为准。

### Modern 外观设置：生产接线，测试暂停

当前 `ui/settings/panel.rs` 由 App 持续持有，使用既有 Selection/中立 SettingsState
及原 Preferences worker/store；Light/Dark/System 通过 NSH 原生 color-scheme API 应用。
早期显式选择合并晚到验证加载，只有匹配 submission 的持久化结果清除未保存状态；显式
Retry 区分已接纳失败写入的 Flush 与未接纳选择的再次提交。没有新建配置 schema/存储。
设置是独立目的页，工作区 subtree 仅隐藏、不重建；会话或文件 IME 组合输入期间不能切入。

按用户指令，视觉以 `docs/previews/modern.html` 为最高依据，DESIGN.md 已明确冲突优先级。
本次采用完整滚动表面、48rem 内列、主题预览卡片、选中勾选、窄屏缩进与返回路径；没有
伪装字体/材质等尚未接入的控制。原生几何、像素一致性、键盘/焦点/accessibility 未验收。

生产四文件 review `5c638e48-906d-4f6d-a44d-0a2f93bce201` ACCEPT，复核哈希匹配。
仅运行生产 binary ck、library Clippy `-D warnings` 和生产文件定向格式/诊断；均通过，
既有 unused workspace dependency 警告未在本批修复。用户已暂停测试工作：暂停前创建的
scaffold 保留未验证，之后未修改/运行/修复测试，也未因自动测试提示扩展范围。源码评审
不等于运行时、原生或关闭前 flush 保证，Drop finalization 仍是 best-effort。

本批生产证据归档到 Git common directory 的
`octarium-cleanup-archives/nsh-settings-modern-20261110-122201/`；SHA-256 验证及临时
目录清理以其中 cleanup receipt 为准。没有创建工作树、stage、commit 或 push。

### 并发接入收口：会话输入、共享导航与统一字体

用户授权三条互不冲突的生产接入线，继续以 Modern preview 为最高视觉依据，在当前结构
内处理，测试工作保持暂停。字体候选先 ACCEPT 并合入；输入和导航各经原 owner R1
返修及独立复审后合入。最终 combined review
`38510321-0c86-4eb1-8c16-7a0e57d9db62` ACCEPT，原 1890 文件 dirty baseline 到当前
1894 文件仅十九个声明的生产改动，四文件 raw-font handoff 与 state 缩进适配单独留证。

- 会话输入挂载真实单一 NSTextView host，完整 Source/authority/request 与实际 native
  readback 才能产生 adoption/Bound。撤权 stale-reject 后可从确认源重建；setter 后失败
  在 callback suppression 解除前终止隔离、禁写，不产生候选字节伪编辑或自动重试循环。
  原 FIFO/EditAck、显式 frozen Send、exact Stop lease 保留；补全仍未启用。
- 导航直接复用共享 NavigationModel。真实 control bootstrap 发布 registry_service/request，
  与 workspace observation service 分离；首次选择可用。行回调捕获完整 service/request/key，
  拒绝覆盖更新选择的旧事件，普通 revision 保留共享 disclosure；双 IME guard 不放宽。
- 统一字体通过原 SettingsState/FontPreferences 与同一 Preferences coordinator.schedule_fonts；
  appearance/fonts 的 submission/revision/反馈独立。App Ui 与 File 分别解析，editor 只增加
  已实现的 Styled return bound、不改正文；raw Ui 字体经 App/conversation/panel 传现有
  native fontFamily prop，marked 时延后，无新全局状态或字体列表假声明。

最终仅生产 binary ck、library Clippy `-D warnings`、owned fmt 检查通过。测试/兼容性、
完整 LSP、原生 IME/focus/AX/几何及真实字体 fallback/face 等仍未验证。LSP 五项 host 类型
报错与实际显式本地类型及 Cargo 通过不一致，保留为诊断分歧，不为缓存添加 dummy 字段。
附件导入、补全安全接入、终端仍是独立后续任务，不把本批宣称完整 composer/native parity。

详见 [并发生产接入交接](handoffs/parallel-current-handoff.md)。证据、源码全量快照及原 REWORK
归档到 Git common directory 的
`octarium-cleanup-archives/nsh-parallel-current-20261110-140125/`；SHA-256 验证和三个完成
工作树/临时目录清理以 cleanup receipt 为准。未完成终端候选保留。外部 index/staged 改动
只记录不回滚；本批未 stage、commit、push 或修复索引。

### 六模块功能表面：并发实现、返修与最终组合收口

按用户模块划分并发接入：Sessions/Layout、Reading、Composer-controls、Subagents、
File-Editor、Settings，基于同一 exact 1901 文件 dirty snapshot，未恢复旧参考 renderer。
Modern preview 保持最高视觉依据。三条初始执行触及 30 分钟编排上限，先确认终止并保存
半成品，再由原 owner 各恢复一次完成证据与报告；恢复没有增加源码，不能当应用验收。
随后四条源码 REWORK 均交原 owner 修复并重新独立评审，原失败和修复证据保留。

最终 combined review `8152befe-9cef-44a4-9568-c6a629d4406d` PASS/ACCEPT，范围仅
24 个生产路径及批准的两文件可见性适配。Settings3 原已合入，余21经检查过的增量和6个
新文件接入；24项哈希匹配，最终22项保留候选原字节。App移除临时Layout clone/alias，
Subagents wrapper同批直接读取subagents_visible；单一编辑器与字体/权限/持久化原owner不变。

- 会话列表与转录改为实际 keyed reactive 更新，窄窗一个 principal、显式辅助区/Back，
  双IMＥ保持原编辑器可见。Reading有原始身份/children/disclosure、图片/Markdown context、
  follow/pause/Latest；Copy捕获canonical key+不可变raw，只提交未确认剪贴板写入，无成功check。
  没有pixel/anchor恢复声明。
- 权限控件真实呈现Select/Cancel、完整当前source/target校验；Proposal observed_context使
  epoch-only变化走真实重新adoption。处理watermark只释放本地门禁，原Permissions保管未知结果，
  无新queue mutation或自动批准。
- 子代理精确Inspect/Refresh、原handle/off-session quiet poll、三类Busy分开；bounded evidence
  使用cache.live，不因未渲染canonical hydration消失。history错误/损失单列，local generation
  隔离旧反馈；不是完整canonical child conversation，也没有steering。
- 文件编辑器预览同一local pending文本，Plain/Markdown/Code无虚假内建copy-check，原input/
  EditAck/save/conflict/draft/Styled/Filefont不重建。Settings补齐分区字体/继承/重置，同一writer，
  Terminal未挂载，未伪称installed-font inventory。

父会话最终复核生产binary ck、library Clippy -D warnings、24文件owned fmt通过，13处
生产文件主动LSP诊断干净。测试继续PAUSED，自动旧运行提示不作为新授权；无测试分析/
新增/修改/运行，也无native/provider/daemon/user-store运行。原生IME/focus/AX/几何、复制
receipt、锚点恢复、实际权限/inspection结果、字体face/fallback和持久化屏障仍开放。

并行root Cargo/lock/QUIC/local/transport/IPC改动分别归因并保留，在更新输入上重复同一生产
检查通过，不要求全仓干净、不回滚外部源码或索引。详见
[六模块交接](handoffs/six-module-current-handoff.md)。完整源码/基线/timeout partial/REWORK/修复/日志
归档到Git common directory的
`octarium-cleanup-archives/nsh-surfaces-modules-20261110-164547/`；SHA-256验证和六个完成
工作树/临时目录清理以cleanup receipt为准，未完成终端候选保留。本批未stage、commit或push。

最终收口又对当前生产依赖输入重复binary ck/library Clippy，均通过且检查窗口零漂移，
24项复审源码未变。外部path/bootstrap/schema-import变化的存储路径、socket/token及兼容
语义不因本批编译通过获得验收。最后只读依赖scout报告意外遇到生产文件内联测试片段，
属约束偏差，未用于诊断或修改/运行/修复测试；不作“从未看到测试内容”的笼统声明。

### Composer／只读 Git：四模块当前结构合入与生产收口（2026-11-10）

用户授权四模块隔离并发，在同一1925文件dirty baseline上实现Selectors、agent slash补全、
已有图片metadata／逐occurrence移除tray及只读Git。候选各自返修／补证并独立ACCEPT后，
唯一主树写入者组合19个既有文件的124条增量hunk及6个精确新增文件，共25个生产路径；
Connection／Model／ViewState／Composer重叠按功能增量合并，不整份恢复共享文件。
原native adoption、observed_context、permission_source、readback／FIFO／EditAck／Bound、
冻结Send／Stop、fonts／reading／file-editor／settings／subagents及one-aux布局保留。

Agent仍走原create＋project-default原子动作与精确receipt／Conversation／导航serial；
Model／Thinking消费原广告action，完整RuntimeAttached判定不误拒Applied revision0。
补全保留original未知／禁止重放，同时允许当前versioned catalog独立可用，精确UTF16替换
和真实测量selected reveal／AX；tray不授权import／paste／drop；Git仅Observe／CommitChanges／
CommitDiff，typed row identity排除read generation，回调复验后捕获generation并固定意图。
不存在physical-press-time token、真实Git／native geometry或全产品parity验收声明。

原Completion清单漂移、非纯空白brace规范化、fmt exit1、R2修复及所有旧失败／超时保留，
不追认PASS。用户另行授权清理精确2个分析器与11个Cargo检查；有身份／SIGTERM／退出收据，
不扩大为全局kill／共享cache或锁删除。packaging断言失败准确归类为freeze前index漂移，
现有staged／unstaged工作保留且不修index；旧client manifest6015字节缺失不伪造等价证明。
并发外部Rex→Modern接口命名使8文件出现严格限定替换、17文件不变，显式重新绑定并复审，
不回滚外部样式／theme／transport／daemon／store工作。

最终当前输入由19a44c21-58a9-4451-acbe-78d744c7b3a2串行运行binary ck、library Clippy
及exact25 fmt-check，均exit0且退出确认；25源码、7依赖、3764 build inputs、4039 opaque
paths及47份critical完整输入在各窗口一致。最终独立复审
3cc90019-22b1-41ca-8002-eb55a011c738对当前源码组合及生产交付ACCEPT；不批准外部业务语义。
测试仍PAUSED，无测试／all-targets／workspace／native／真实Backend／Git运行验收。
自动测试通知不是本批测试修复授权。详见[Composer／Git交接](handoffs/composer-git-current-handoff.md)。

完整源码／基线／被拒版本／补证／清理／生产日志／当前输入归档到Git common directory的
`octarium-cleanup-archives/nsh-composer-git-current-20261110-214418/`；entry及payload SHA256
验证、四个完成worktree及临时root移除以archive-verification／cleanup receipt为准。
未完成Terminal候选、主树及外部index工作保留。本批未stage、commit或push；tests／native／
IME／focus／AX／实际字体／painted reveal／短窗geometry／真实provider／Backend／Git／持久化
持续OPEN，不作完整迁移或发布许可。






### Client／UI 边界收敛：浅层 crate 删除与 Session 单一 owner（2026-11-11）

按[最简边界设计](../design/client-ui-ownership-boundary.md) §8 第 1 步与第 3 步的删除部分执行。
用户同时要求去掉 `native_` 模块前缀；对 legacy 层选择“删除，行为记入账本”，
命名上选择“按 §5.2 合并为一个 handle”。

- 删除 `ui-app`、`ui-shell`、`ui-workspace`、`ui-framework`。被生产代码使用的
  selection、layout projection、navigation disclosure 改由 client App 持有；
  `HostSlots` 改成具名字段。client 的 `ui/shell/style.rs` 移到 `ui-theme::style`。
  源码守卫迁到 `apps/octarium-client/tests/ui_architecture.rs`，新增“已退休 crate 不得复活”。
- `SessionController` 去掉 host 泛型。legacy retained-resource 层、`host.rs`、
  `resource/`、`input_policy.rs` 与 `TypedSessionClient` 的命令一侧全部删除；
  生产代码原本只调用 native 路径，这一层靠 `#[allow(dead_code)]` 掩盖。
  `NativeDrafts/NativeQueue/NativeSessionActions` 合并为一个弱引用 `SessionHandle`，
  模块改名为 `drafts/`、`queue/`、`actions/`、`custody.rs`、`workspace/client.rs`。
  `ui-sessions` 的生产依赖只剩 `api` 与 `domain`。
- 未挂载行为（opening/history、close、restore、queue-item 编辑、rename、
  extension reply、input policy、inspection）及其原文件见
  [行为账本](../../../../.archive/nsh-client-ui-boundary/README.md)；原文件和 SHA256SUMS
  保存在 `.git/octarium-cleanup-archives/nsh-client-ui-boundary-20261111/`。

验证：`cargo ck -p octarium-ui-sessions -p octarium-client` 通过（只有原有的
`syntax.rs:455` 警告）；`ui-sessions` 单测 28/28；`ui_architecture` 守卫 24/24。
`cargo ckt -p octarium-client` 仍有 7 个错误，开工前就有，原因相同：未暂存改动中已删除的
`agent/picker/tests.rs`、`connection/support.rs`。没有运行原生窗口、真实 Backend、PTY、
持久化或 workspace 全量验证。第 2、4–6 步，以及 client 中的 feature worker／view 下沉，仍未实施。

### 边界收敛第 2 步：Message 与 Subagents 展示下沉（2026-11-11）

用户要求“继续推进”。按设计 §8 第 2 步执行：

- `ui-message` 新增 `rows`（唯一行 DTO 与 `rows::project`）、`transcripts`（父会话按 session
  的投影器）和 `view`（唯一 `message_row` 渲染器，`RowStyle::{Session, Child}`）。
- `ui-subagents` 新增 `reading`（子代理 `Reader`，改为产出共用 `TranscriptRow`）、`evidence`、
  `view_model` 和 `view`（pane、details、子代理阅读区）。原来 client 中第二套
  `ReadingRow/ReadingSection/ReadingKey` DTO、重复的行投影和第二个行渲染器全部删除。
- client 删除 `controller/session/{transcript,subagents}.rs`、`child_inspection/reading.rs`、
  `ui/sessions/message.rs` 与 `ui/subagents/`；`child_inspection.rs` 只剩原始请求 custody。
  `ui/app.rs` 的 `subagents()` 从 `Model` 推导 `Source`，把 Inspect 接到 `Connection::inspect_child`。
- `ui-subagents` 不依赖 `ui-sessions`，依赖守卫已加上这条约束。

验证：`ui-message`、`ui-subagents` 编译通过，`ui-subagents` 单测 24/24；client 编译只剩
一条未使用 import（已修）与原有警告。修复之后会话的 Bash 被权限拦截，修复后的编译、
`ui_architecture` 守卫与 client 测试编译都没有重跑；LSP 诊断只显示原有的 6 个测试错误。
用户随后报告已自行验证通过。
详情和归档位置见[账本](../../../../.archive/nsh-client-ui-boundary/README.md#3-第-2-步message-与-subagents-展示下沉)。

### 边界收敛第 3 步续：child inspection 并入 SessionController（2026-11-11）

client 的 `ChildInspections` 原样移为 `ui-sessions` 的 `controller/inspections.rs`，成为
`Custody` 的一个字段；`SessionHandle` 增加 inspect／feedback／view／poll 四个入口，
withdraw 与 settled 由 `Custody` 统一处理。未终结的 inspection receipt 随 `inherit_custody`
整体移交。client 删除 `controller/session.rs` 与 `session/child_inspection{.rs,/tests.rs}`。
原本编译不过的 inspection 测试改用 crate 内 fixture 迁回，并新增一项 withdraw 测试。
`ui-sessions` 新增依赖 `ui-subagents`（反向禁止），守卫同步。

验证：本节 `cargo` 被权限拦截，没有编译或运行测试；只有 LSP 诊断与 hover 检查，未见新错误。
需运行的命令见[账本 §4](../../../../.archive/nsh-client-ui-boundary/README.md#4-第-3-步续child-inspection-并入-sessioncontroller)。
用户随后报告结果没有问题。

### 边界收敛第 3 步续：composer 协议下沉（2026-11-11）

按设计 §2 拆 `ui/state.rs` 的第一部分：`ui-sessions` 新增 `composer` 模块（`protocol`、
`binding`、`edits`、`completion`），收纳原 client 的 native 协议类型、adoption binding、
`LocalEdit` FIFO 与 14 个协调函数、`EditAck` 和 slash completion 状态。`binding.rs`、
`completion/{menu,query}.rs` 用 `mv` 原样移动；`SessionHandle::edit` 换成 `apply_edit(EditAck)`。
`native_editor` 别名删除，调用方直接导入。新增 4 项 edit FIFO 单测（原本没有）。
响应式接线、composer 视图和 macOS host 仍在 client，等 `Connection` 会话意图通道的
注入接口设计好后再迁。

验证：`cargo` 仍被拦截，只做了 LSP 检查，未见新错误。需运行的命令见
[账本 §5](../../../../.archive/nsh-client-ui-boundary/README.md#5-第-3-步续composer-协议下沉到-ui-sessions)。
用户随后报告结果没有问题。

### 边界收敛第 3 步续：SessionRow 与转发模块（2026-11-11）

`SessionRow` 移到 `ui-sessions::row`；client 中 10 个只转发 `ui-sessions` 记录的
controller 模块删除，调用方直接导入。剩余 composer 接线、视图和 host 的注入接口
（`SessionPort` + `Composer`）草案写入设计 §5.5，未实施。LSP 未见本节引入的错误；
同时发现 client `ipc/pty.rs`、`ipc/backend.rs` 因并行的 wire PTY 签名修改而编译失败，
与本节无关、未改动。详见[账本 §6](../../../../.archive/nsh-client-ui-boundary/README.md#6-第-3-步续sessionrow-归-ui-sessions删除-client-转发模块)。
用户随后报告 cargo 结果没有问题。

### 边界收敛第 3 步续：SessionPort（2026-11-11）

设计 §5.5 第一步：`ui-sessions` 定义 `SessionPort`（11 个只做准入的 composer 意图）；
client `Connection` 的同名固有方法改写为该 trait 的实现，方法体不变；`ViewState` 新增
指向同一 worker 的 `port`，composer 意图调用和权限视图的 `decide` 全部改走 `port`。
App 的 take／focus／select／reconnect／stop 仍走 `Connection`。行为与顺序不变。
验证：`cargo` 被拦截，仅 LSP 检查与 hover 确认，未见新错误。命令见
[账本 §7](../../../../.archive/nsh-client-ui-boundary/README.md#7-第-3-步续sessionport设计-55-第一步)。
用户随后报告结果符合预期。

### 边界收敛第 3 步续：Composer 从 ViewState 拆出（2026-11-11）

设计 §5.5 第二步：`ViewState` 的 composer 一半（19 个信号、2 个 memo、约 30 个方法）
移为 `ui-sessions::composer::state::Composer<M>`；client `ViewState` 只剩页面、选择、
发布的 model、新建会话导航和轮询，约 360 行。`Composer` 通过 `ComposerModel` 读取同一个
`Signal<Model>`，保留原有 tracked／untracked 语义；组合结束的选择协调改为 App 注入回调。
每帧顺序和 effect 注册顺序不变；`composition_target`（只写不读）删除。composer 视图改为
`state.composer.…`。验证：`cargo` 被拦截，LSP 无诊断；IME／Bound／EditAck 时序需原生验证。
详见[账本 §8](../../../../.archive/nsh-client-ui-boundary/README.md#8-第-3-步续composer-从-viewstate-拆出设计-55-第二步)。
用户随后报告 cargo 结果符合预期；补了 `impl Default for Binding`（clippy），并删除
`settings/syntax.rs` 中开工前就有的不可达分支。

### 边界收敛第 3 步续：macOS composer host 移入 ui-sessions（2026-11-11）

`native/host.rs` 原样移为 `ui-sessions::composer::macos`（仅 macOS 编译），client 的转发模块
`native.rs` 删除，注册与挂载名直接引用 `macos::{register, NAME}`。`ui-sessions` 仅在 macOS 目标
新增 `nsh-platform-macos`、`serde_json`。验证：`cargo` 被拦截，LSP 无诊断。composer 视图未移。
详见[账本 §9](../../../../.archive/nsh-client-ui-boundary/README.md#9-第-3-步续macos-composer-host-移入-ui-sessions55-第三步的一半)。

### 边界收敛第 3 步收尾：composer 视图移入 ui-sessions（2026-11-11）

用户选择方案 A。panel、controls、selectors（原 `settings/session_controls.rs`）、permissions、
queue、attachments、completion 七个视图原样移为 `ui-sessions::composer::view`（仅 macOS），
参数从 `ViewState` 改为 `Composer<M>`。agent 选择器与 Model/Thinking 共用一个菜单组件，
因此 App 注入 `AgentActions { disabled, create }` 两个行为，而不是另造元素；新建会话与
跳转仍归 App。client 只剩 `conversation.rs` 挂载 `view::panel`。§5.5 完成。验证：`cargo` 被拦截，
LSP 无诊断；需原生验证挂载、菜单、新建会话跳转与 Stop／Send。
详见[账本 §10](../../../../.archive/nsh-client-ui-boundary/README.md#10-第-3-步收尾composer-视图移入-ui-sessions55-完成)。

### 边界收敛第 4 步：Syntax、Settings、Files／Editor／Git 按功能切换（2026-11-11）

第 5 步（Terminal）有并行修改，本步不碰 terminal 与 `ipc/{pty,backend}.rs`。
Syntax service 与 NSH highlighter 移入 `ui-syntax::{service, editor}`（client 中本就无调用者）。
Settings 的 worker、逐 category custody 与全部页面移入 `ui-settings::{preferences, selection, view}`；
worker 不再自建连接，`Preferences::start(open)` 只接收 client `ipc/preferences.rs` 提供的 opener，
coordinator 仍是唯一 writer。`agent_picker` 的创建会话导航按方案 A 留 App（`ui/state/agent.rs`），
无调用者的触发器视图删除。Files 的目录 actor、editor、Git reader 与三个面板移入
`ui-files::{browser, editor, git::reader, view}`；Wire 编解码剥离为 client 的
`ipc/files/{tree,source}.rs` 与 `ipc/git/service.rs`，分别实现已有的 `WorkspaceService`/`DirectoryWatch`、
新增的窄 `SourceFiles` 与已有的 `GitService`。视图经 `FilesModel` 读 App model，打开文件与准入由
App 注入。闲置的 `ui-files::client::{FilePolicy, FilePolicyFactory}` 全族删除。
未做：Settings 与 App 共用 coordinator scheduling（App 尚无写入者，记为开放项）。
验证：`cargo` 被拦截，LSP 解析通过；需运行 scoped check／clippy／nextest 及原生验证。
详见[账本 §11](../../../../.archive/nsh-client-ui-boundary/README.md#11-第-4-步syntaxsettingsfileseditorgit-按功能切换2026-11-11)。

### 边界收敛第 5–6 步：会话 mailbox、Terminal 与 ui-syntax 接入（2026-11-11）

会话 worker 逻辑（编辑 FIFO、EditAck、指令分发、水位、行投影）整对下沉为
`ui-sessions::controller::mailbox::{SessionMailbox, SessionInbox}`，client `Connection` 不再实现
`SessionPort`，`Business` 只剩 Files/Git pane 指令。Terminal 的 controller/runtime 与 leaf/AppKit 网格
移入 `ui-terminal::{controller, view}`，经新增的 `pty::{Pty, PtyOpen}` 单一 seam 访问 PTY，Wire
转换留 client `ipc/pty/terminal.rs`；通用 `TerminalFactory`/`TerminalRuntime` 宿主层未拆，记为开放项。
`ui-files` 编辑器开始消费 `ui-syntax`：注册 NSH 高亮器并为 Code 预览检测语言，client 启动并注入
`SyntaxService`。验证：`cargo` 被拦截，LSP 解析通过；需运行 scoped check／clippy／nextest 与原生验证。
详见[账本 §12–§14](../../../../.archive/nsh-client-ui-boundary/README.md#12-第-6-步会话-worker-逻辑整对下沉为-mailbox2026-11-11)。

### Modern 外壳框架 C01–C11（2026-11-11）

用户选择先做外壳。改动：
- `ui-theme::style` 新增 `icon(name)`（产品图标族经 NSH `svg(ImageSrc::svg_markup)` 绘制，
  `currentColor` 跟随文字色，`dimension::ICON = 16`）、`icon_action(name)`（C03 方形图标命令）与
  `label_action(name)`；`ui-theme` 的 `nsh-core` 显式开启 `svg` feature。守卫
  `style_icon_names_have_product_drawings` 要求字面量图标名都有绘制。此前 NSH 视图没有任何图标。
- 标题栏（C01/C02，`ui/shell/titlebar.rs`）：品牌区与侧栏同宽；桌面端侧栏收起/展开（布局新增
  `navigation_collapsed`，不影响窄屏的导航页），窄屏为 Back；`项目 / 工作区` 弱化面包屑；
  会话、编辑器、辅助面板开关为图标按钮；设置入口移到侧栏底部，侧栏隐藏时才出现在标题栏。
- 侧栏（C04–C06）：项目行文件夹图标＋箭头，工作区行分支图标；选中＝正文色、半粗、悬停底与预留的
  2px 强调色竖条（不位移）；底部为连接状态＋显式重连＋设置。原底部状态栏删除。
- 辅助卡片（C09/C10，`ui/shell/inspector.rs`）：Files／子代理／Git 合为一张卡片，头部为分段选择；
  `ui-files` 的 `files_panel`/`git_panel` 与 `ui-subagents` 的 `subagents_panel` 不再自带宽度、底色
  和标题，只填充卡片（`view::Pane` 删除）；Git 工具行改为"只读"＋刷新图标。原标题栏四个
  Files/Subagents/Git/Back 切换按钮由一个开关＋分段替代，Editor 内选 Files 仍走原 browse 标志。
- 工作区容器（C07）只负责布局与 6pt 间隙。

未做：侧栏搜索（产品无会话搜索功能，不放假入口）、平铺视图切换（预览新增）、工作区运行状态点
（模型尚无按工作区的运行聚合）、窗口材质入口与主题切换（材质设置未产品化）、会话标签（C12，下一刀）。
验证：`cargo` 被拦截；LSP 核实 `svg_markup`、`font_weight`、`border_l`、选中态样式可用且无新诊断。
需原生检查：深浅色、900/1200/1600pt 宽度下标题栏对齐、侧栏收起、辅助卡片三段切换与 Editor 内 Files。

### 外壳续：单一标题栏、空状态与添加项目（2026-11-12）

根据用户运行截图（原生标题栏叠在产品标题栏上、空侧栏、会话区只有一行提示）：
- 运行期 panic「a signal always holds a value」：`ViewState` 轮询在 `Signal::update` 闭包外写信号时
  同步触发 effect，重入同一信号。轮询改为在 `batch` 中执行。
- 单一标题栏（C01）：`titlebar` 调用 `desktop::set_title_bar(Hidden, WINDOW_HEADER)`，整行
  `window_drag(true)`；左右内边距取 `max(gap, title_bar().left/right)`，品牌区宽度扣除交通灯占位；
  读取 `title_bar()` 留在样式闭包内，全屏时随之归零。
- 空状态（C11）：`ui-theme::style::empty_state(icon, title, detail)`。会话列表按「未连接／未选工作区／
  无会话」三种原因显示，空时隐藏滚动区；侧栏在本连接的 registry 到达后才显示「No projects」，
  未连接显示「Not connected」，加载中不显示。
- 添加项目：侧栏标题右侧 `plus` 图标与空状态中的「Add project…」调用 `ViewState::add_project()`：
  系统文件夹面板 → `Connection::add_project` → worker 依次 `validate_project`、`register_project`、
  以项目名 `register_workspace`、刷新 registry。取消面板不做任何事，错误写入 `model.error`。
  组合输入期间与未连接时禁用。

未确认：`App` 根的 `p_safe_area()` 在隐藏标题栏后是否再加一次顶部 inset（若截图顶部多一条空白即是）；
同目录重复添加的 daemon 回执文案。验证：Bash 被拦截，只做了 LSP 诊断，未见新错误。

用户截图确认：单一标题栏、交通灯位置、添加项目与选中工作区均正常。守卫
`style_icon_names_have_product_drawings` 原用 `'"'` 字符字面量，源码遮蔽器不识别字符字面量，
把后续测试当成代码，误报 `{` 图标；改为 `'\u{22}'`。

### 外壳续：新建会话与外壳文案 i18n（2026-11-12）

- 新建会话：会话列表标题的 `plus` 与「还没有会话」空状态中的「创建会话」发送
  `Command::CreateSession { workspace }`。worker 同时只持有一个原始请求，只发给当前观测、且与 App
  当前 request 一致的工作区；回执关联到工作区才发布 `Model::created`，其他结果报告错误且不重放。
  `Model::creation_settled` 是已处理提交的水位，App 据此结束等待；等到会话出现在列表中才经
  `select_session` 打开。重连或切换工作区结束等待，原请求仍由 worker 收尾。
- i18n：标题栏、侧栏、会话列表、辅助卡片分段、文件夹面板的全部文案与无障碍名改用 `MessageId`；
  新增 15 个 key（`shell-not-connected` 等，中英两份）。`ui-files` Git 视图里的 "Read only"
  与 worker 的状态文本（如 "Observing · 0 retained sessions"）仍是英文，前者交给 Git 页 agent。
- 子页面派发：设置、编辑器、Git、子代理、终端五份计划及共同规则在
  [dispatch/](../dispatch/README.md)，`dispatch.sh` 每页启动一个 pi agent。客户端集成文件与
  会话标签（C12–C13）留主会话；i18n 每页有独立 block。

验证：Bash 被拦截，只做了 LSP 诊断，未见新错误；未编译、未运行。

后续：用户报告 step 1 只剩链接器警告 `__eh_frame section too large (max 16MB)`（未优化的 debug
二进制）。新增 `apps/octarium-client/build.rs`，仅在 macOS 且 `PROFILE=debug` 时传
`-Wl,-no_compact_unwind`：ld64 本就对这些函数退回 DWARF unwind，提前声明即消除警告；release／dist
不受影响，也不改动其他 crate 的指纹。连接状态改为类型化的 `model::Status`，侧栏底部按当前语言
渲染（新增 8 个 `status-*` key），观测中的会话数从模型实时读取，不再停留在选中工作区时的数量。

### 第 2 波页面集成（2026-11-12）

- 开工门禁确认八个第 1 波页面均不在 running，八份报告齐全。接入 Settings `set_copy`、
  Git／Subagents 本地化 API 与 Editor 的 active-file／composition 投影；活动文件以完整 FilesScope
  校验，避免工作区替换时读取旧 editor。设置仍隐藏、而不重建工作区子树。
- 新增 `Page::Terminal`、标题栏入口与 retained terminal page。connection 只在真实 acquired workspace
  上准备 controller／scope／实际 PTY opener；挂载不 Start，不伪造 daemon terminal id，切页／设置／
  字体变化不重建 grid。撤回观察 dispose，不隐式 close 或 replay。
- 外壳、session tabs／列表、sidebar／Back／创建会话复用单一 navigation guard。增加 Terminal
  宽度投影与本地化 receipt 的客户端回归测试。未新增 catalog key、manifest 或公共主题配方。
- 仍开放：terminal 页内的私有 native composition 无 shell observer API，预留 pin 尚未接通，不能
  宣称终端 IME 外壳隔离完成；transcript projector 仍固定 EnUs，需要 ui-message owner 的 locale
  更新 seam；跨 workspace／重连的 terminal identity／实际 daemon id 重附着也未实现。
- 完整验证进行中，结果以 [集成报告](dispatch-waves-1-2/reports/integration.md) 补录的实际回执为准；
  原生深浅色、900／1200／1600pt、窄窗、焦点／IME 与保留性均未据编译结果推定验收。

### Modern 第 3–5 波 R5 集成检查点（2026-11-12，非最终交互／原生验收）

- R5 在实际 dirty input 上接入 Settings 的 `sidebar/page/title`、`editor_body`／canonical
  `editor_tab_label`、`terminal_body/actions/tab_state` 与 acquired workspace 的真实 PTY opener。
  清理客户端旧 `Page` 导航、`editor_panel`／`terminal_page` 公共入口和无消费者文案；
  终端关闭标签仅 detach，进程 Close 必须保留 feature confirmation。设置隐藏而不重建工作区。
- 统一 composer/file/terminal composition admission；终端 confirmation 优先于 shell Escape。
  文件使用 owner-liveness composition lease，旧 document retire 不得清新 document pin；终端先
  标记 retired，再 best-effort `try_set(false)`、停止 host，不因已释放 pin 中断 retirement。
  实际 `Owner.dispose` panic-hook 回归在 NSH 0.4 上先得 2 RED、修后 4 GREEN，0.5 上亦 GREEN。
  NSH 内部 cleanup 会 catch panic，不能只以外层测试没有 unwind 当作已通过。
- 用户升级 NSH 0.5 后，修复 `KeyOptions::pass_through=false` 和捕获实际 `WindowRef` 后的
  `set(WindowAttributes)` 标题栏 API；仅为现有 `ui-syntax` 用途打开 root `nsh-base` 的
  `editor` feature。官方 0.5 CLI 重新生成 `.nsh/rust/**`，generated lock 中 NSH crates
  全为 registry 0.5.0；生成依赖补缓存未改 root manifest/lock。
- Files 内容按另行批准的历史 GPUI navigator 参照：24.5pt 行、13/20pt 字体、14pt 图标与
  每级 14pt 缩进，复用 Modern palette/shared recipe；7 个 core 原始 SVG 不重着色，未恢复
  全量图标关联／GPUI renderer。Retina 2× mounted tests 验证半点几何与组合选中／焦点态。
- 移除 debug `-no_compact_unwind` 后，`ui_architecture` 从真实 25 PASS + SIGABRT 恢复为
  26/26 PASS；保留正常 debug linker `__eh_frame section too large` 警告，不以关掉 unwind
  掩盖异常。富文本 H2／引用和输入区样式修正仍受 native selection／IME 实测门槛约束。
- 本轮 NSH0.5 root fmt/check/clippy、workspace nextest 2419 PASS（11 skipped）、独立 i18n
  21/21 与 ui_architecture 26/26 均通过；root wrapper 的最终回执、完整文件绑定和所有失败
  历史原引用 `dispatch/reports/r-integration.md`（R5 报告当前缺失；保留引用身份，
  不以其他批次报告替代，也不据此扩展本条验收结论）。官方 build、generated macOS test-host
  和 UI／daemon／supervisor build 均成功，未启动 GUI，也不据 build 宣称视觉接受。
- 父代理接管后续新授权交互：真正 pane-local 多会话 composer split、左右 drawer resize、
  compact Settings 分类可重新打开、docked Inspector 与 narrow overlay 意图分离，随后重新
  build／全矩阵／浏览器与实际 native multimodal acceptance。本检查点不关闭这些事项。


