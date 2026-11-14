# Client／UI 边界收敛：退休的 owner 与行为账本

日期：2026-11-11。范围：[最简边界设计](../../docs/plans/11-06-nsh-ui-migration/design/client-ui-ownership-boundary.md)
§8 第 1 步（四个浅层 crate）与第 3 步的 Session owner 收敛（只做删除，不新增功能）。
本记录只确认被删代码在当前生产路径中没有调用方，以及删掉的行为在哪里能找回来；
不表示 native、provider、持久化或完整会话验收通过。

## 原文件保存位置

删除前这些文件都已在 index 中（基准 HEAD `d9a9b17f`，外加当时已暂存的改动）。
原文件按原相对路径保存在 Git common directory：

```text
.git/octarium-cleanup-archives/nsh-client-ui-boundary-20261111/
  ui-sessions/…        # 已删除的 ui-sessions legacy 源码与原测试
  shallow-crates/…     # ui-app / ui-shell / ui-workspace / ui-framework（不含 reference/）
  session_host.rs      # client WorkerSessionHost
  client-shell-style.rs
  SHA256SUMS           # 75 个文件
```

第 4 步（§11）删除的 `ui-files::client` 未另存档：它在删除前已提交且未改动，
用 `git show c4c3f018:crates/ui-files/src/client.rs`（及 `client/tests*`）恢复。

本记录形成时，四个浅层 crate 的 `reference/`、README、`docs/` 及 GPUI 时期测试
改放到 `apps/octarium-client/reference/ui-{app,shell,workspace,framework}/`，
不参与编译，只用于核对遗漏的行为。该历史目录后来已删除，不是当前实现入口。

## 1. 四个浅层 crate

| 删除 | 被生产代码使用的部分与去向 | 其余 |
| --- | --- | --- |
| `ui-app` | `selection::{WorkspaceSelection, WorkspaceSelectionPort, SelectionPublication}` → [`nsh/selection.rs`](../../apps/octarium-client/src/nsh/selection.rs)；从来没被读取的 `SelectionStatus`、`WorkspaceObservation`、`publish(failed)` 一并删除 | `background`、`instrumentation`、`lifecycle`、`logging_shutdown`、`ports`、`startup` 都没有调用方；日志基础能力仍归 `octarium-logging` |
| `ui-shell` | `Mode`、`ShellInput`、`ShellLayout`、`project_layout` → [`ui/shell/layout/projection.rs`](../../apps/octarium-client/src/nsh/ui/shell/layout/projection.rs)；`HostSlots` 改成具名字段 `principal`/`auxiliary` | `ShellPanelPreferences`、`notices` 没有调用方 |
| `ui-workspace` | `NavigationModel` 中实际用到的 hydrate/is_active/is_expanded/toggle → `apps/octarium-client/src/nsh/ui/shell/navigation/model.rs`（历史路径，现已迁移） | `NavigationIntent`、rename 状态机没有调用方；create/search/rename/remove 仍是待迁移行为（见 `reference/ui-app`） |
| `ui-framework` | 只有 `HostSlots` 被 `ui-shell` 用到，现已改成具名字段 | `PanelKey`/`PanelKind`/`HostScope` 没有调用方；Dock close/restore 仍是待迁移行为 |

client 的 `ui/shell/style.rs` 移到 [`ui-theme::style`](../../crates/ui-theme/src/style.rs)，
各个 feature 视图不再反向依赖 client 的 shell。`ui-theme` 因此新增 `nsh-base`/`nsh-core` 依赖。

两项源码守卫（依赖方向、include/path/目录结构、图标、共享配方等，原本
`ui-framework/tests/{architecture,ui_architecture}.rs`）合并到
`apps/octarium-client/tests/ui_architecture.rs`（历史路径，现已迁移），
新增 `retired_shallow_ui_crates_stay_gone`；24 项，全部只用 std。

## 2. Session：从双路径收敛为一个具体 owner

当前生产路径只调用 `observe_workspace`、`poll` 和 `native_*` 系列（见当时
`lib.rs` 上的 `#[allow(dead_code)]`）。去掉这个 allow 后，编译器把 legacy 层的
20 组入口报为未使用。按用户 2026-11-11 的决定，**直接删除，行为记入账本**，
等 UI 实际挂载时再在单一 owner 上实现，不新增暂时没有调用方的移植代码。

### 删除的抽象

- `SessionController<H>` 的 `H`；`host.rs`：`SessionHost`、`OwnedSessionHost`、
  `SessionResourceHandle`、`SessionPanelPort`、`QueueCard/QueueTarget/QueueAction`；
  client 的 `WorkerSessionHost/Resource/Panel`。
- `resource.rs`、`resource/{client,observation}.rs`：legacy retained `SessionResource`。
- `input_policy.rs`：没有 crate 外调用方。
- `TypedSessionClient` 的命令一侧（`typed_client/commands.rs`、catalog/discovery、
  close-request、recovery consumer）。只保留 subscription 与 permission consumer，
  改名为 [`workspace/client.rs`](../../crates/ui-sessions/src/controller/workspace/client.rs)
  中的 `WorkspaceClient`。
- `native_` 前缀和三个对外端口：`NativeDrafts`、`NativeQueue`、`NativeSessionActions`
  合并成一个弱引用 [`SessionHandle`](../../crates/ui-sessions/src/controller/custody.rs)；
  `NativeCustody` 改成私有的 `Custody`；`NativeDraftFactory` 改为 `DraftFactory`；
  模块改名为 `drafts/`、`queue/`、`actions/`。
- 依赖：`ui-sessions` 去掉 `octarium-ui-message`、`octarium-i18n`，`octarium-logging`
  只保留在 dev 依赖；删除 `test-support` feature。

### 行为账本（删除了什么，以后落到哪里）

下表每一行都是**未挂载**的行为。删除不等于取消承诺，挂载时在 `SessionController`
上实现，并以原文件为语义参考，不恢复 host 泛型或 legacy resource。

| 行为 | 原实现（归档路径 `ui-sessions/controller/…`） | 挂载时的目标 owner |
| --- | --- | --- |
| retained session 打开、history 分页加载、opening incarnation／restore 打开回执 | `opening.rs`、`restoration.rs`、`authority.rs::open_backend_session` | `SessionController` 新增 opening 模块，消费 `SessionSnapshot.opening` |
| 关闭准备／决定／取消／提交与原始 close 回执（B01） | `authority/close.rs`、`lifecycle.rs` | 同上；不靠视图 Drop 完成 |
| legacy prompt／stop／extension reply 提交 | `commands.rs`、`authority.rs::submit_backend_prompt/respond_backend_extension` | 现有 `drafts::send` 与 `queue::stop` 已承担 prompt／stop；extension reply 尚未在产品中挂载 |
| 队列项编辑／删除与归还 | `queue.rs`、`authority.rs::backend_queue_item` | `queue/` |
| legacy draft 持久化与导入凭证 | `drafts.rs` | 已由 `drafts/composer.rs` 的现行 custody 取代，不再迁移 |
| legacy late-recovery claim／import／ACK | `authority.rs::{drive_recovery_claims,adopt_late_recoveries,drive_recovery_acks}` | 已由 `queue/recovery.rs` 取代 |
| 子代理 inspection 派发 | `inspection.rs` | **已完成（见 §4）**：原 client `ChildInspections` 已并入 `SessionController` 的 [`inspections.rs`](../../crates/ui-sessions/src/controller/inspections.rs) |
| 子代理 steering 派发 | `authority.rs::child_control_*` | 产品未挂载；挂载时放进同一 `inspections` 模块 |
| session rename／title | `authority.rs::{rename_session,set_session_title}` | 导航 rename 挂载时实现 |
| 设置意图（legacy） | `settings.rs` | 已由 `actions/settings.rs` 取代 |
| 输入投递策略（B04） | `input_policy.rs` | 挂载 mode 切换时放进 `drafts/` |

### 测试

`ui-sessions` 剩余 28 项单测（drafts/composer、Stop/recovery、subscription 与
permission consumer 生命周期）全部通过。`typed_client/tests.rs` 中 12 项只覆盖已删除
的 legacy 命令回执，随代码一起删除；原文件保存在归档目录。迁过来的
`queue/{control,recovery}.rs` 测试改用 crate 内的 `test_snapshot`，不再引用 client。

## 本次验证

```sh
cargo ck -p octarium-ui-sessions -p octarium-client                 # 通过，只有一条原有的 syntax.rs:455 警告
cargo nextest run -p octarium-ui-sessions --lib                      # 28/28
cargo nextest run -p octarium-client --test ui_architecture          # 24/24
cargo ckt -p octarium-client                                         # 7 个错误，开工前就有，原因相同
```

`cargo ckt -p octarium-client` 的 7 个错误都来自同一批之前未暂存的删除
（`agent/picker/tests.rs`、`connection/support.rs`）。本次只同步了 fixture 里的命名，
没有恢复这两个文件。没有运行原生窗口、真实 Backend、PTY 或持久化验证。

## 3. 第 2 步：Message 与 Subagents 展示下沉

行 DTO、行投影和渲染器各只保留一份，父会话与子代理共用。

| 原位置（client `nsh/`） | 新 owner |
| --- | --- |
| `controller/session/transcript.rs` 的 `TranscriptRow/Section/RowId/…` 与 `native_row/native_content` | [`ui-message::rows`](../../crates/ui-message/src/rows.rs)：唯一行 DTO，`rows::project` 同时供父会话与子代理使用；只写不读的 `nested` 字段删除 |
| 同文件的 `Transcripts` 按 session 缓存的投影器 | [`ui-message::transcripts`](../../crates/ui-message/src/transcripts.rs) |
| `ui/sessions/message.rs`（父会话行渲染） | [`ui-message::view::message_row`](../../crates/ui-message/src/view.rs)，增加 `RowStyle::{Session, Child}` |
| `controller/session/child_inspection/reading.rs` 的 `Reader` 与另一套 `ReadingRow/ReadingSection/ReadingKey` | [`ui-subagents::reading`](../../crates/ui-subagents/src/reading.rs)；改为产出共用的 `TranscriptRow`，第二套 DTO 与重复投影代码删除 |
| `child_inspection.rs` 的 `project_evidence` / `ChildEvidence` | [`ui-subagents::evidence`](../../crates/ui-subagents/src/evidence.rs) |
| `InspectionScope/Intent/View`、`controller/session/subagents.rs` 的 `SubagentsView/project` | [`ui-subagents::view_model`](../../crates/ui-subagents/src/view_model.rs) |
| `ui/subagents/{panel,details,reading}.rs` | [`ui-subagents::view`](../../crates/ui-subagents/src/view.rs)；子代理阅读区改用共用 `message_row`（`RowStyle::Child`），第二套行渲染器删除 |

`ui-subagents` 不依赖 `ui-sessions`：pane 只接收 `view::Source`、composition 冻结信号和
`Inspect` 回调，发出的只是精确的 `InspectionIntent`。原始请求、handle 与 no-replay
custody 仍由 client 的 `controller/session/child_inspection.rs` 保管；按设计 §5.3，
它下一步应移入 `SessionController`，本步没有移动。

两条有意的展示差异由 `RowStyle` 表达，没有混成一套：父会话里用户消息靠右、限宽，
每个 section 有 “Copy source”；子代理阅读区全宽，不提供复制操作。

被删除的 client 文件与 `ui/subagents/panel/tests{,/scope_callbacks}.rs` 原文保存在
`.git/octarium-cleanup-archives/nsh-client-ui-boundary-20261111/step2/`（14 个文件，SHA256SUMS）。
这两个挂载测试原本依赖已删除的 client fixture（`AgentFixture` 的 `support`、`picker::tests::fixture`），
开工前就编译不过；本步归档，没有移植。子代理 `Reader` 的 2 项单测随代码迁到 `ui-subagents`。

依赖守卫 `shared_production_paths_cannot_point_back_to_features` 新增 `ui-subagents`、
`ui-message` 的允许清单，`ui-sessions` 收紧为 `api`、`domain`。

### 第 2 步验证

```sh
cargo ck -p octarium-ui-message                         # 通过
cargo ck -p octarium-ui-subagents                       # 通过
cargo nextest run -p octarium-ui-subagents --lib        # 24/24
cargo ck -p octarium-client                             # 通过（剩一条未使用 import 已修，见下）
```

最后一次 `cargo ck -p octarium-client` 只报出 `child_inspection.rs` 中一条未使用的
`RuntimeLease` import 和原有的 `syntax.rs:455` 警告。这条 import 已用编辑修掉，但之后
会话的 Bash 执行被权限拦截，**修改后的编译、`ui_architecture` 守卫和
`cargo ckt -p octarium-client` 都没有重跑**。修改后的 LSP 诊断只显示原有的 6 个测试
错误（`picker::tests`、`support`）与 `syntax.rs:455` 警告。用户随后报告已自行验证通过。

## 4. 第 3 步续：child inspection 并入 SessionController

按设计 §5.3，inspection 的原始请求、admission 占用、原 receipt、request-target 对应与
未知结果处理只能有一个 owner。

- 原 client `controller/session/child_inspection.rs` 的 `ChildInspections` 原样移为
  [`ui-sessions/src/controller/inspections.rs`](../../crates/ui-sessions/src/controller/inspections.rs)
  的私有 `Inspections`，作为 `Custody` 的一个字段，与 drafts／queue／actions 同一分配。
  逻辑（scope/generation/target 复验、256 上限、refresh 时 reader 移交、`reading_retired`、
  只认本请求自己的 correlated reply、Busy 后保留未知结果）逐行保留。
- `SessionHandle` 新增 `inspect_child`、`inspection_feedback`、`inspection_view`、
  `poll_inspections`（先 tick 原 receipt，再 reconcile 快照）。`Custody::withdraw` 一并撤销
  inspection 的 adoption，`Custody::is_settled` 也要求所有 inspection 原始请求已终结；
  因此 client 不再单独调用 `child_inspections.withdraw()/is_settled()`。
- custody 随 `inherit_custody` 整体移交，未终结的 inspection receipt 也随之移交给新的
  controller，而不是留在 client worker 的一个独立字段里。
- client 删除 `controller/session.rs`、`session/child_inspection.rs` 及其测试；
  `connection.rs` 只剩把 `Business::InspectChild` 交给 `SessionHandle` 的分发。
- `ui-sessions` 新增生产依赖 `octarium-ui-subagents`，依赖守卫同步；反向边仍被禁止。

测试：原 client 测试 `inherited_baseline_is_not_received_current_and_retired_reply_cannot_rebuild_reading`
依赖已删除的 `picker::tests::fixture`，原本编译不过。现迁到
`ui-sessions/src/controller/inspections/tests.rs`，改用 crate 内的 `test_snapshot` 和本地
`ServiceId`，并新增 `withdrawal_revokes_adoption_but_keeps_unsettled_originals`。

### 第 3 步续的验证

Bash 中的 `cargo` 仍被权限拦截，本节**没有运行编译或测试**。用编辑后的 LSP 诊断和
hover 检查：`ui-sessions` 新文件没有诊断；client 中 `inspection_view`、`poll_inspections`
能解析到 `octarium_ui_sessions::controller::inspections::SessionHandle`；旧 client 模块在
撤除声明前被报告为“never constructed”，说明已无调用方；client 只剩原有的测试 fixture
错误。需要运行：

```sh
cargo ck -p octarium-ui-sessions -p octarium-client
cargo nextest run -p octarium-ui-sessions --lib          # 预期 28 + 2 = 30
cargo nextest run -p octarium-client --test ui_architecture
cargo ckt -p octarium-client                              # 预期只剩原有的 picker::tests / support 错误
```

用户随后报告上述命令结果没有问题。

## 5. 第 3 步续：composer 协议下沉到 ui-sessions

设计 §2 要求拆开 `ui/state.rs`：Page／WorkspaceSelection 留 App，composer 的
LocalEdit、Proposal/readback/FIFO/EditAck/Bound 等移入 sessions。本节只移协议层，
即纯 UI 线程状态，不依赖 `Connection`：

| 原位置（client `nsh/ui/`） | 新位置（`crates/ui-sessions/src/`） | 方式 |
| --- | --- | --- |
| `sessions/composer/binding.rs` | `composer/binding.rs` | `mv`，只改导入和可见性 |
| `sessions/composer/completion/menu.rs` | `composer/completion.rs` | `mv`；`Intent.menu` 保持私有，新增只读 `menu()` 供视图使用 |
| `sessions/composer/completion/query.rs` | `composer/completion/query.rs` | `mv` |
| `sessions/composer/native.rs` 的协议类型 | `composer/protocol.rs` | 原样复制；client `native.rs` 只剩 `mod host` 和 `register` |
| `state.rs` 的 `LocalEdit` 与 14 个自由函数 | `composer/edits.rs` | 原样移动；`retire_applied_edits`／`confirm_local_edits` 改为接收 `edit_version` 查询闭包，不再依赖 client 的 `Model` |
| `controller/connection.rs` 的 `EditAck` 与 `apply_edit_ack` | `composer/edits.rs::EditAck`、`SessionHandle::apply_edit` | 原 `SessionHandle::edit` 换成以 `EditAck` 为参数、返回同一证明的 `apply_edit`，编辑入口只有一个 |

`state.rs` 中 `editor_value` 原来直接读 `LocalEdit` 的私有字段，改为调用
`edits::pending_text`；`LocalEdit` 字段在 crate 外不可见。`native_editor` 别名删除，
所有调用方直接从 `octarium_ui_sessions::composer` 导入，不留转发层。
`ui-sessions` 新增生产依赖 `nsh-core`（协议里的 `SharedString`）和 `serde`
（native host 序列化协议值），依赖守卫同步。

仍在 client、尚未移动的：`ui/state.rs` 里的响应式接线（Signal、轮询 `Connection`）、
composer 视图（panel／controls／permissions／queue／attachments／completion 面板）
和 macOS NSTextView host。它们要随 client `Connection` 的会话意图通道一起迁移，
需要先在 `ui-sessions` 定义一个注入接口，属于下一批。

测试：这组协议函数在 client 中原本没有单测。`composer/edits/tests.rs` 新增 4 项：
同源未提交编辑合并、只提交 FIFO 头、精确 ACK 且行已追上才退休（含外来 binding、
会话未被观察）、Adopted proof 等所有编辑送达后才放行。

### 第 5 节验证

本节 `cargo` 仍被权限拦截，没有编译或运行测试。LSP 诊断：`ui-sessions` 新文件
无错误；`protocol.rs` 中 `SharedString` 解析到 `nsh_core`，`state.rs` 中 `Insertion`
解析到 `octarium_ui_sessions::composer::completion`；client 只剩原有的测试 fixture 错误。
需要运行：

```sh
cargo ck -p octarium-ui-sessions -p octarium-client
cargo nextest run -p octarium-ui-sessions --lib          # 预期 30 + 4 = 34
cargo nextest run -p octarium-client --test ui_architecture
cargo ckt -p octarium-client                              # 预期只剩原有的 picker::tests / support 错误
```

用户随后报告结果没有问题。

## 6. 第 3 步续：SessionRow 归 ui-sessions，删除 client 转发模块

- `SessionRow`（及 `from_snapshot`）从 client `model.rs` 移到
  [`ui-sessions::row`](../../crates/ui-sessions/src/row.rs)，字段改为 `pub`，内容不变。
  对应设计 §2“不在 client 重定义 SessionRow”。`ui-sessions` 新增生产依赖
  `octarium-ui-message`（`TranscriptRow`），守卫同步。
- client 的 `controller/{agent.rs, agent/picker.rs, agent/settings.rs, completion.rs,
  draft.rs, draft/attachment_draft.rs, draft/composer.rs, permissions.rs, queue.rs,
  queue/control.rs}` 全是一行转发 `octarium_ui_sessions::controller` 记录的模块，已删除。
  `connection.rs`、`state.rs`、`agent_picker.rs`、`session_controls.rs`、composer 的
  `permissions.rs`／`attachments.rs` 改为直接导入。`draft/composer.rs` 里只剩一个只被注释
  代码引用的 `#[cfg(test)] test_snapshot`，随文件删除；crate 内已有同名 fixture。
- 剩余 composer 接线／视图／host 的注入接口草案写在设计
  [§5.5](../../docs/plans/11-06-nsh-ui-migration/design/client-ui-ownership-boundary.md#55-composer-注入接口草案2026-11-11)，
  未实施。

原有的已损坏测试引用（`files/panel/tests.rs`、`connection.rs` 的 `AgentFixture` 引用
`agent::picker::tests` 和 `support`）仍然损坏，只是报错从“picker 下找不到 tests”变成
“controller 下找不到 agent”，处数不变。

验证：`cargo` 仍被权限拦截。LSP 对本节改过的文件没有报告诊断。另外，LSP 报告了
client `ipc/pty.rs`、`ipc/backend.rs` 的新错误：`octarium-wire` 的 PTY 构造函数新增了
`ServiceId` 和 `Option<WirePtyAgent>` 参数，调用方未同步。这来自同时进行的
wire／daemon／ipc 修改，不是本节造成的，本节没有改动这两个文件；在它们修好之前，
`cargo ck -p octarium-client` 会失败。

用户随后报告 cargo 结果没有问题。

## 7. 第 3 步续：SessionPort（设计 §5.5 第一步）

- 新增 [`ui-sessions::composer::port::SessionPort`](../../crates/ui-sessions/src/composer/port.rs)：
  composer 提交给 session worker 的 11 个意图，只做准入。
- client `Connection` 原有的 `edit`、`take_applied_edits`、`acknowledge_binding`、
  `composing`、`send`、`stop_work`、`remove_attachment`、`discover_commands`、`decide`、
  `new_agent_session`、`session_settings` 从固有方法改写为 `impl SessionPort for Connection`，
  方法体逐字不变，没有新增转发层。`focus`、`take`、`take_created_sessions`、`select`、
  `reconnect`、`stop`、`inspect_child` 仍是 App 用的固有方法。
- `ViewState` 新增 `port: Option<Rc<dyn SessionPort>>`，与 `connection` 指向同一 worker。
  composer 的全部意图调用（`poll_connection` 中的 edit／Bound 重试／EditAck，
  以及 agent、settings、composition、discovery、stop、附件移除、send）和权限视图的
  `decide` 改走 `port`。`retry_binding_acks` 改为接收 `&dyn SessionPort`。
  行为与调用顺序不变。

验证：`cargo` 仍被拦截。LSP 对改动文件无新诊断；hover 确认 `state.rs` 的 `port.send`、
权限视图的 `port.decide` 解析到 `dyn SessionPort`。需要运行：

```sh
cargo ck -p octarium-ui-sessions -p octarium-client
cargo nextest run -p octarium-ui-sessions --lib          # 预期仍为 34
cargo nextest run -p octarium-client --test ui_architecture
cargo ckt -p octarium-client                              # 预期只剩原有的测试 fixture 错误
```

用户随后报告结果符合预期。

## 8. 第 3 步续：Composer 从 ViewState 拆出（设计 §5.5 第二步）

`ViewState`（client `ui/state.rs`，约 1140 行）拆成两半：

| 归属 | 内容 |
| --- | --- |
| [`ui-sessions::composer::state::Composer<M>`](../../crates/ui-sessions/src/composer/state.rs) | 19 个 composer 信号与 2 个 memo（`current`、`editor_value`），以及 `desired_source`、`sync_editor`、`editor_*`、`permission_source`、`editor_event`、`composition_from_source`、全部 `completion_*`、`insert_completion`、`handoff_pending`、`stop_*`、附件移除、`send*`、`session_settings*`、`retry_binding_acks`。方法体逐个照搬 |
| client `ViewState`（约 360 行） | `Page`、工作区／会话选择、发布的 `Model`、新建 agent 会话的导航（`agent_selection`、`agent_sequence`、`agent_awaiting`、`new_agent_session`、`agent_disabled`）、`reconcile_selection`、`select_session_with`、16 ms 轮询 |

接口与语义：

- `Composer` 通过 `ComposerModel` trait 读取 App 的 `Signal<Model>`（request、connected、
  workspace、service、sessions、error／set_error），读的是同一个 signal，原来的
  tracked 与 untracked 读取逐处保留。§5.5 草案里的 `ComposerInputs`（复制成 Memo）
  没有采用：复制成 Memo 会改变 effect 的触发条件，也会为每次发布克隆全部行。
  `ComposerModel` 的唯一实现是 client `Model`。
- `selected` 与另一个 IME guard（`file_composing`，在 composer 内叫 `other_composition`）
  由 App 拥有，composer 只读。组合结束时原来直接调用 `reconcile_selection`，现在改为
  App 注入的 `on_composition_end` 回调，回调里仍在 `model.with` 之内调用。
- 每帧顺序不变：`submit_pending`（提交 FIFO 头，重试 Bound）→ App 采纳 model →
  `observe_watermarks`（settings／submission／stop）→ App 的 agent 水位与选择协调 →
  新建会话导航 → `retire_applied`（取 EditAck、退休编辑）。唯一的次序变化是：
  agent 水位原来夹在 settings 与 submission 之间清除，现在在三者之后清除；
  这四个是互不依赖的信号。
- effect 注册顺序保持：App 先注册轮询定时器和导航 effect，再调用 `composer.start()`
  注册 editor／completion 同步 effect。
- `composition_target` 原本只写不读，删除。没有调用方的 `fixture_composition` 删除。
- `ViewState.composing`／`current`／`editor_value` 保留为 composer 信号的句柄（同一
  signal，不是第二份状态），因为 layout 和导航读取它们。composer 视图（panel、
  completion、attachments、permissions、session_controls）的调用改为 `state.composer.…`。

验证：`cargo` 被权限拦截。LSP 检查：移走方法后，按 LSP 报出的旧调用点逐一改为
`state.composer.…`，包括两处跨行调用；之后再无诊断。hover 确认 `Composer::new`
解析为 `M = Model`，panel 中的 `composer.editor_proposal()` 类型为 `Option<Proposal>`。
需要运行：

```sh
cargo ck -p octarium-ui-sessions -p octarium-client
cargo clippy -p octarium-ui-sessions --lib -- -D warnings   # 新模块不再有 allow(dead_code) 掩护
cargo nextest run -p octarium-ui-sessions --lib             # 预期仍为 34
cargo nextest run -p octarium-client --test ui_architecture
cargo ckt -p octarium-client                                 # 预期只剩原有的测试 fixture 错误
```

原生验证：这一步碰到了 IME pin、Bound 重试、EditAck 退休和组合结束时的选择协调。
编译通过不能证明时序正确，需要在原生窗口里至少验证：中文输入法组合期间切换会话被
阻止；组合结束后，若所选会话已消失，选择会回退；连续输入后发送，草稿不丢；
slash 补全插入后继续输入。

用户随后报告 cargo 结果符合预期，另贴出两条输出，均已处理：

- `clippy::new_without_default`：`Binding::new` 移入 crate 后变为 `pub`，补 `impl Default for Binding`。
- client `ui/settings/syntax.rs:455` 的 `unreachable_patterns`（开工前就有）：本地枚举
  `SyntaxOperationState` 三个变体已全部匹配，删除末尾的 `_ => None`。
- 链接器的 `__eh_frame section too large` 是 debug 二进制体积提示，与代码无关，未处理。

## 9. 第 3 步续：macOS composer host 移入 ui-sessions（§5.5 第三步的一半）

- client `ui/sessions/composer/native/host.rs` 用 `mv` 原样移为
  [`ui-sessions::composer::macos`](../../crates/ui-sessions/src/composer/macos.rs)，
  `#[cfg(target_os = "macos")]`。只改了导入路径（`super::{binding, protocol}`）和可见性：
  `NAME`、`register` 改为 `pub`。模块按用户此前要求不叫 `native`，叫 `macos`。
- client `ui/sessions/composer/native.rs`（只剩 `mod host` 和一个转发的 `register`）删除；
  `nsh.rs::register_components` 直接调用 `octarium_ui_sessions::composer::macos::register`；
  panel 挂载 host 时改用 `macos::NAME`，名字只有一处定义。
- `ui-sessions` 仅在 macOS 目标新增 `nsh-platform-macos`、`serde_json`；objc2 通过
  `nsh_platform_macos` 的再导出使用，不需要直接依赖。守卫的依赖白名单同步。

验证：`cargo` 被权限拦截。LSP：`macos.rs` 中 `nsh_platform_macos` 解析正确，
`define_class!` 生成的 `Delegate` 类型可见；`nsh.rs` 的注册调用解析到
`composer::macos::register`；无新诊断。需要运行：

```sh
cargo ck -p octarium-ui-sessions -p octarium-client
cargo clippy -p octarium-ui-sessions --lib -- -D warnings
cargo nextest run -p octarium-ui-sessions --lib             # 预期仍为 34
cargo nextest run -p octarium-client --test ui_architecture
```

原生验证：host 代码未改动，但所在 crate 变了，需确认 composer 仍能挂载（注册名一致）、
输入／IME／readback 正常。

剩余：composer 视图（panel、controls、permissions、queue、attachments、completion 面板）
仍在 client。它们拿的是整个 `ViewState`，并且 controls 里嵌着 App 拥有的 agent picker
（新建会话后的导航），迁移前需要先决定视图如何拿到 App 的这部分。

用户选择方案 A：视图移入 `ui-sessions`，只拿 `Composer`；新建 agent 会话与导航留在 App。

## 10. 第 3 步收尾：composer 视图移入 ui-sessions（§5.5 完成）

| 原位置（client） | 新位置（`ui-sessions::composer::view`，仅 macOS） |
| --- | --- |
| `ui/sessions/composer/panel.rs` | `view/panel.rs`（`pub fn panel`，唯一对外入口） |
| `ui/sessions/composer/controls.rs` | `view/controls.rs` |
| `ui/settings/session_controls.rs` | `view/selectors.rs` |
| `ui/sessions/composer/{permissions,queue,attachments,completion}.rs` | `view/` 同名文件 |

- 全部用 `mv` 原样移动，再做机械替换：参数 `ViewState` → `Composer<M>`（视图函数和
  `Choices` 带 `M: ComposerModel` 泛型）；`.current`／`.model` 字段读取 → `current()`／`model()`；
  `.composer.方法` → 直接调用；`Model` 字段读取 → `ComposerModel` 访问器（新增
  `permission_submission()`）；`state.port` → `port()`。`row.composer.…` 是 `SessionRow`
  的字段，按方法名逐个替换，没有误改。
- **方案 A 的一处调整**：agent 选择器和 Model/Thinking 共用 `selectors.rs` 里同一个菜单组件，
  只有提交与禁用判断不同。如果由 App 构造一个独立的 agent 元素传入，就要复制整个菜单组件。
  所以 App 注入的是 `AgentActions { disabled, create }` 两个行为：`ViewState::agent_actions()`
  包装原有的 `agent_disabled` 与 `new_agent_session`。新建会话、`agent_selection` 和跳转
  仍全部归 App。
- panel 挂载 host 用 `macos::NAME`；`Composer` 新增只读 `model()`。
- client 删除 `ui/sessions/composer.rs` 和该目录、`settings::session_controls` 的声明；
  `conversation.rs` 改为挂载 `octarium_ui_sessions::composer::view::panel(state.composer.clone(),
  state.agent_actions(), …)`。
- `ui-sessions` 在 macOS 目标新增 `nsh-base`、`octarium-i18n`、`octarium-ui-theme`；守卫同步。
- 至此 §5.5 完成：client 不再定义 composer 的状态、协议、视图或 host。`ui-sessions`
  中没有任何 `ViewState` 引用。

验证：`cargo` 被权限拦截。LSP：按报错逐个修完后无诊断；hover 确认 client 的 `panel(...)`
解析为 `ui-sessions::composer::view::panel` 且 `M = Model`，`selectors.rs` 中
`press_actions` 为 `AgentActions`，`permissions.rs` 的 `model.service()` 解析到
`ComposerModel::service`（`Self = M`）。需要运行：

```sh
cargo ck -p octarium-ui-sessions -p octarium-client
cargo clippy -p octarium-ui-sessions --lib -- -D warnings
cargo clippy -p octarium-client --lib -- -D warnings
cargo nextest run -p octarium-ui-sessions --lib             # 预期仍为 34
cargo nextest run -p octarium-client --test ui_architecture
```

原生验证：视图代码逻辑未改，但挂载路径、泛型和 agent 行为注入都变了。需在原生窗口
验证：composer 正常挂载与输入；Agent／Model／Thinking 菜单可打开，选择 Agent 后会
新建会话并跳转；权限按钮可响应；附件移除、slash 菜单、Stop／Send 正常。

## 11. 第 4 步：Syntax、Settings、Files／Editor／Git 按功能切换（2026-11-11）

第 5 步（Terminal）有并行修改在推进，本步不碰 `controller/terminal*`、`ui/terminal*`、
`ipc/pty.rs`、`ipc/backend.rs` 和 `crates/ui-terminal`。全部用 `mv` 原样移动，再改路径与可见性；
下表之外没有改动业务逻辑。被删文件均在 git 中（`c4c3f018`／`d9a9b17f`），可从历史恢复。

### Syntax → `ui-syntax`

| 原位置（client） | 新位置 |
| --- | --- |
| `nsh/controller/syntax.rs`、`syntax/tests.rs` | `ui-syntax/src/service.rs`、`service/tests.rs` |
| `nsh/ui/syntax.rs` | `ui-syntax/src/editor.rs`（NSH `EditorHighlighter`，`pub fn register`） |

- 两者在 client 里都没有生产调用者（原来靠 `#![allow(dead_code)]`），所以 client 只删模块声明。
  `pub(crate)` 改为 `pub` 后删掉整模块的 dead_code 豁免；三个只为 Drop 持有的 lease 字段改为
  逐字段 `#[expect(dead_code, reason = …)]`。
- `ui-syntax` 新增 `nsh-base`（`nsh_base::editor` 不受 feature 门控），守卫白名单同步。
- 仍未挂载：Files 接入 configured syntax 时，由 client 启动 `SyntaxService` 并在 engine setup
  里 `editor::register`。

### Settings → `ui-settings`

| 原位置（client） | 新位置 |
| --- | --- |
| `nsh/controller/preferences.rs`、`preferences/tests.rs`、`tests/categories.rs` | `ui-settings/src/preferences.rs` 及同名测试 |
| `nsh/ui/settings/selection.rs` | `ui-settings/src/selection.rs` |
| `nsh/ui/settings/{panel,fonts,locale,preset,syntax}.rs` 及 `panel/tests.rs`、`syntax/tests.rs` | `ui-settings/src/view/` 同名文件 |
| `nsh/ui/settings/agent_picker.rs` | `nsh/ui/state/agent.rs`（不属于设置语义，见下） |

- **删除的自建连接路径**：`Preferences::start(LocalProfile, PathBuf)` 在 worker 内部
  `ClientControl::connect_profile` 再 `open_remote_preferences`。现在 `Preferences::start(open)`
  （原 `start_with`）只接收 opener；client 的 `ipc/preferences.rs::open_profile_preferences`
  提供这段连接/引导代码，原样搬过去。`SettingsPanel::new(worker)`（原 `bind`）由 `ui/app.rs`
  注入。`ClientPreferenceCoordinator` 仍只在 worker 线程里创建一次，是唯一物理 writer。
- `SettingsPanel` 的 client 调用面改为 `pub`；`attach_syntax_resources`／`publish_syntax_operation`
  及其 syntax 类型保持 `pub(crate)`（未挂载，`view.rs` 保留原来的 dead_code 豁免与理由）。
- `agent_picker.rs`：按此前选定的方案 A，agent 创建／导航归 App，所以 `Selection`
  （pending intent、created receipt、`destination`／`commit`）移入 `ui/state/agent.rs`。
  **删除**：没有调用者的 `agent_picker()` 触发器视图、`label()` 与只服务它的 `agent`／`open`
  字段，以及一层转发 `choice_enabled`（`state.rs` 直接调用
  `octarium_ui_sessions::controller::advertised`）。真实的 Agent 选择器在
  `ui-sessions::composer::view::selectors`。
- **未做（记为开放项）**：设计 §8 第 4 步的"Settings 与 App 共用原 coordinator scheduling"。
  App 目前没有任何经 coordinator 写入的调用者（workspace／Dock snapshot 与 restore 都未挂载），
  现在补一个共享 handle 就是为"未来通用"预留。接入时在 store 的 coordinator 上补非拥有型的
  窄 scheduling handle 交给 App，不另开 coordinator。

### Files／Editor／Git → `ui-files`

| 原位置（client） | 新位置 |
| --- | --- |
| `nsh/controller/files.rs`、`files/tests.rs` | `ui-files/src/browser.rs`、`browser/tests.rs` |
| `nsh/controller/editor.rs`、`editor/{access,document,tests}.rs`、`editor/tests/*` | `ui-files/src/editor.rs`、`editor/` 同名文件 |
| `nsh/controller/git.rs` | `ui-files/src/git/reader.rs` |
| `nsh/ui/files/panel.rs`、`panel/tests.rs`、`panel/tests/open.rs` | `ui-files/src/view/files.rs`、`view/files/tests.rs`、`tests/open.rs` |
| `nsh/ui/editor.rs`、`editor/{preview,tests}.rs` | `ui-files/src/view/editor.rs`、`view/editor/` |
| `nsh/ui/git.rs` | `ui-files/src/view/git.rs` |

Remote／Wire 剥离到 client IPC（nsh feature 门控），每个 seam 都用已有的接口：

| 原来在 worker 里直接做的事 | 现在的 seam（ui-files） | client adapter |
| --- | --- | --- |
| `FileBrowser::start` 用 `RemoteFiles` 发 `WireFileOperation::List`，自建 `DaemonDirectoryWatch` | 已有 `ports::WorkspaceService`（`list_dir` + `with_watch`）；`FileBrowser::start(scope, root, service, request)` | `ipc/files/tree.rs`：`RemoteFiles::workspace_service()`，Wire 列目录与整段 daemon watch worker 原样移入 |
| `editor/access.rs::remote(RemoteWorkspace)` 发 Wire Resolve/Load/Save/Stat 并翻译失败 | 新增窄 `editor::source::SourceFiles`（resolve/load/save/stat，类型全是 store/domain 原类型）；`access::execute(source)` 保留"先查草稿再读源"的恢复顺序 | `ipc/files/source.rs`：`impl SourceFiles for RemoteWorkspace`，路径／值／失败编解码原样移入 |
| `GitReader` 持有 `RemoteGit`，自己把 `GitAction` 分派成 `RemoteGitOperation` | 已有 `git::port::GitService`／`GitJob`／`GitReadJob`；reader 在调用线程 `prepare`（纯内存），执行线程 `run`；本地 `Cancel` 标志 + service 的取消闭包，至多派发一次 | `ipc/git/service.rs`：`impl GitService for RemoteGit`，每个 job 各持一个 `GitCancellation` |

- 行为保持：读目录 Root ↔ 空相对路径（与 watch 目录约定相同）；`files.workspace() == scope.workspace`
  的完整 key 检查保留在 `connection.rs`，`FileBrowser` 另查 workspace id；Git 结果仍按 scope、
  generation、repository 权威与 revision 验证；传输错误以同样的 `to_string` 呈现。
  一处顺序差异：reader 先 `prepare` 再取消上一读，prepare 失败时保留当前读与视图（remote
  adapter 的 prepare 不会失败）。
- 视图：`files`／`git` 通过新增的 `view::FilesModel`（`request`／`connected`／`selected`／`files`／`git`，
  与 `ComposerModel` 同法）在 App 自己的信号上读，追踪语义不变；`view::Pane` 承载 App layout
  给的可见性／desktop／宽度。打开文件（composition 守卫、查 editor、切到 Editor 页）、
  连接上的 intent 准入、"当前工作区的 editor"都由 `ui/app.rs` 以闭包注入；视图不再看到
  `ViewState` 或 `Connection`。`Model` 实现 `FilesModel`。
- **删除**：`ui-files::client::{FilePolicy, FilePolicyFactory}` 及其 job／ticket／effect／draft-store
  trait 全族（`client.rs`、`client/tests*`），只有 `reference/` 引用。恢复：
  `git show c4c3f018:crates/ui-files/src/client.rs`。
- 顺带修复：`view/files/tests.rs` 原来依赖已不存在的 `controller::agent::picker::tests::fixture`
  （此前就编不过），现在用本地实现 `FilesModel` 的测试 model。
- `ui-files` 依赖：`nsh-base`、`nsh-core`、`octarium-api`、`octarium-domain`、`octarium-i18n`、
  `octarium-store`、`octarium-ui-text`、`octarium-ui-theme`；无 `octarium-wire`。守卫新增 ui-files／
  ui-settings 白名单，以及 `moved_feature_owners_stay_in_their_crates`（client 不得再出现上述路径、
  ui-files 不得再出现 `client.rs`）。

### 第 4 步验证

`cargo` 被权限拦截。LSP：client 的 `files_panel` 解析为 `ui-files::view::files::files_panel` 且
`M = Model`；`impl GitService for RemoteGit`、`impl SourceFiles for RemoteWorkspace`、
`RemoteFiles::workspace_service`、`SettingsPanel`、`preferences::Category` 均解析到新 crate；
`Memo` 为 `Copy`（`Pane` 的 derive 成立）。需要运行：

```sh
cargo ck -p octarium-ui-syntax -p octarium-ui-settings -p octarium-ui-files -p octarium-client
cargo ckt -p octarium-ui-syntax -p octarium-ui-settings -p octarium-ui-files
cargo clippy -p octarium-ui-syntax -p octarium-ui-settings -p octarium-ui-files --all-targets -- -D warnings
cargo clippy -p octarium-client --lib -- -D warnings
cargo nextest run -p octarium-ui-syntax -p octarium-ui-settings -p octarium-ui-files --lib
cargo nextest run -p octarium-client --test ui_architecture
```

原生验证：Files 树展开／刷新／watch 失效；打开文件、编辑、Save／Check disk／冲突／Recreate／
关闭与草稿恢复；Git 刷新、历史、提交文件与 diff；设置页外观／预设／字体／语言／syntax 主题的
保存、Retry 与重启后 hydration。

## 12. 第 6 步：会话 worker 逻辑整对下沉为 mailbox（2026-11-11）

用户选择"整对邮箱下沉"。`ui-sessions::controller::mailbox` 新增一对具体类型：

| 原位置（client `controller/connection.rs`） | 新位置 |
| --- | --- |
| `Edit`、编辑邮箱、`applied_edits`、`edit_sequence`、`composing`、`created_sessions`、`impl SessionPort for Connection`、`Connection::{focus, inspect_child, take_created_sessions}` | `SessionMailbox`（UI 侧，实现 `SessionPort`，另有 `focus`／`inspect_child`／`take_created`／`close`） |
| `Worker::{apply_edits, dispatch_commands 的会话部分, poll_agent_results, project_sessions}`、`retained_edits`、5 个提交水位 | `SessionInbox::{apply_edits, dispatch, deliver_created, project, watermarks, pinned, settled}` |
| `Business` 会话变体 | `mailbox::Command`（私有）；client 只剩 `PaneIntent::{Files, Git}` |
| `fail()` 里逐行禁用会话动作 | `SessionRow::withdraw()` |

- 逐行翻译，顺序不变：先记水位（含导航/EOF 后的拒绝），本地附件移除不过连接栅栏，其余命令
  过 `request == fence == published` 且 Backend 存在才派发，派发前先应用编辑；composition 门控、
  快照查找、拒绝文案原样保留。App 级错误经 `Outcome::error` 回到 Model（最后一个生效，与原来
  逐次覆盖 `model.error` 相同）。worker 只提供 request 栅栏、已发布 request、Backend、观察中的
  `SessionController`、snapshot 缓存和工作区→项目查找。
- `Model` 的 5 个水位字段合并为 `watermarks: Watermarks`；`Composer::observe_watermarks` 改收
  `Watermarks`；`ViewState` 的 port 改为 `connection.sessions()`。
- **删除**：无调用者的 `Connection::take_files` 及其 `files_view` 镜像；`connection.rs` 末尾的
  `AgentFixture`／`NoDisk` 与注释掉的测试——它们依赖已不存在的 `support` 模块和
  `agent::picker::tests`，此前就编不过，且直接操作已删除的 worker 字段。等价覆盖应改在
  `ui-sessions` 针对 `SessionInbox` 写，尚未补。
- `connection.rs` 从 1640 行降到约 900 行，去掉了整模块的 `#![allow(dead_code)]`。

## 13. 第 5 步：Terminal 移入 ui-terminal（2026-11-11）

并行的 terminal 工作完成后进行。

| 原位置（client） | 新位置（`ui-terminal`） |
| --- | --- |
| `nsh/controller/terminal.rs`、`terminal/{operation,pointer,runtime,wait}.rs` 及测试 | `controller.rs`、`controller/` 同名文件 |
| `nsh/ui/terminal.rs`、`terminal/{agent,host,platform,protocol}.rs` | `view.rs`、`view/` 同名文件（整个 `view` 仅 macOS 编译） |

- **一处 PTY I/O seam**：新增 `ui-terminal::pty::{Pty, PtyOpen, PtyRead, PtyStatus, PtyOpener}`。
  运行时不再见到 `RemotePty`／`PtySize`／Wire 状态：client 的 `ipc/pty/terminal.rs` 为
  `RemotePty` 实现 `Pty`、为 `PtyOpener` 实现 `PtyOpen`，尺寸换算（原 `wire_size`）、状态映射和
  agent 快照 `to_api` 转换都在这里；流校验和 agent 栅栏仍在 `RemotePty::read`。错误文本与原来
  `to_string` 相同。
- client 删除 `alacritty_terminal`、`objc2` 依赖（只剩 terminal 使用）；`ui-terminal` 新增
  `octarium-domain`，macOS 目标新增 `nsh-core`、`nsh-platform-macos`、`objc2`、`octarium-ui-theme`、
  `serde`、`serde_json`。`nsh.rs` 改为注册 `octarium_ui_terminal::view::register`。
- **未做（开放项）**：设计 §6.2 要把通用 `TerminalFactory`／`TerminalRuntime` 宿主层并入具体
  runtime。它们仍被 `StartSettlement<R>`、`test_support`、`frame` 测试和 `scroll_latency` 示例使用，
  拆掉需要一起改 settlement 泛型和测试夹具，留作后续。leaf 仍未被 App 挂载。

## 14. ui-syntax 接入 Files editor（2026-11-11）

第 4 步移入后 `ui-syntax` 没有任何消费者（client 里它原本就是未挂载的死代码）。现在：

- `ui-files` 依赖 `ui-syntax`（设计 §4 的 `ui-files ── ui-syntax` 边）。`view::editor::editor_panel`
  新增 `syntax: Option<SyntaxService>`：每帧读 `catalog_state()`，grammar 代际变化时调用
  `ui_syntax::editor::register`（本 engine 的 NSH Editor／DiffView 从此用已接受的 grammar 高亮），
  并发布 catalog；每个文档用 `CatalogSnapshot::detect(path, first_line)` 得到语言名，Code 预览的
  `CodeBlock` language 由 `None` 改为该名字（Plain Text 仍为 `None`）。
- client `ui/app.rs` 启动唯一的 `SyntaxService`（目录 `client_directory()/syntax-resources`，与
  service 文档所说的生产子目录一致）并注入；启动失败写入 `Model.error`，编辑与保存不依赖 syntax。
  client 重新依赖 `octarium-ui-syntax`（这次是注入用）。
- 未做：原生源文件输入本身不高亮（它是 NSH 原生多行 input，不是 `Editor`）；逐文档
  `SyntaxBinding`、预览的主题投影、Settings 的资源目录/导入动作（`attach_syntax_resources`）都未接。

### 第 12–14 节验证

`cargo` 被权限拦截。LSP：`SessionInbox::dispatch`、`connection.sessions()` 的 port 强转、
`octarium_ui_terminal::view::register`、`TerminalController::launch(.., PtyOpener)`、
`impl PtyOpen for PtyOpener`、`impl Pty for RemotePty`、ui-files 中的 `octarium_ui_syntax` 均解析通过，
未报新诊断。需要运行：

```sh
cargo ck -p octarium-ui-sessions -p octarium-ui-terminal -p octarium-ui-files -p octarium-client
cargo ckt -p octarium-ui-sessions -p octarium-ui-terminal -p octarium-ui-files
cargo clippy -p octarium-ui-sessions -p octarium-ui-terminal -p octarium-ui-files --all-targets -- -D warnings
cargo clippy -p octarium-client --lib -- -D warnings
cargo nextest run -p octarium-ui-sessions -p octarium-ui-terminal -p octarium-ui-files --lib
cargo nextest run -p octarium-client --test ui_architecture
```

原生验证：composer 输入、Send／Stop／权限／附件移除、选择 Agent 新建会话跳转、子代理 Inspect；
编辑器 Code 预览的语言高亮；Terminal 若临时挂载，验证 Start／输入／resize／Close。
