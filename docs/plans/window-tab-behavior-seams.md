# Window/tab 行为分层改造

把 window/tab 的通用行为（close、rename、resize、呈现）收进 `octarium-ui-surface`
定义与编排，功能 crate 在自己模块内实现所需 trait，`octarium-client` 只做对象注入与
窗口状态结算。本文是任务计划与边界记录，不是当前契约；落地后由代码、crate
`README.md` 与 `docs/architecture/` 承担权威描述。

## 问题

1. **文案与策略在 client**：`nsh/window/closing/policy.rs` 约 496 行、32 处
   `MessageId`，为 session / file / terminal 各拼一份 `ClosePrompt`，并拼窗口级
   汇总项。功能 crate 只提供执行 actor，不拥有自己的关闭文案。
2. **编排层按资源分支**：`nsh/window/closing.rs` 的 `poll_close_jobs` 直接
   `match ResourceIdentity` 调 `close_session` / `editor.close_retained` /
   `terminal.controller.close`，顺序不变式（先问文件、再停进程）藏在一处
   `sort_by_key(matches!(..File))` 里。
3. **呈现数据含准入身份**：`nsh/ui/dock/tabs/resource.rs` 的 `Menu` 携带
   `Identity { key, request, service, incarnation }`，`Presentation` 携带具体标记
   枚举；`tabs/marks.rs` 在 client 里重新解释文件图标、状态灯、终端字形。
4. **表单与回执在 client 复刻**：`nsh/window/files/create.rs`（含 `report`/`receipts`）
   与 `ui/files` 已有的 `NewFilePhase`、`OriginalReceipt`、`can_confirm` 重复；
   `nsh/window/files/mutate.rs` 自带重命名/删除表单。
5. **窗口持久化承载布局编解码**：`nsh/window/persistence.rs` 约 1108 行，含 27 处
   `PaneItem::Session/File/Terminal` 匹配，对布局载荷做资源级分派。

## 概念边界

| 概念 | 归属 | 说明 |
| --- | --- | --- |
| **window** | client | 唯一窗口实例（`ViewState`）；拥有 leaf、pane、selection、focus、持久化与关闭 custody |
| **tab** | window 的子实体 | 身份为 `(window, leaf, PaneItem)`；不能脱离 window 存在，不另建注册表 |
| **resource** | workspace 归属 | 身份为 `(workspace, ResourceIdentity)`；寿命由 close 显式终止，以 workspace lease 为上限 |
| **行为契约** | surface | close / rename / resize / 呈现；不出现任何资源种类、文案或 `ViewState` |
| **行为实现** | 功能 crate | 是否要确认、文案、图标、状态灯、以及真正的关闭动作 |

`Placements.resources: HashMap<ResourcePlacementId, LeafId>` 与 `canonical` 保证同一
资源只有一个宿主位置，因此“资源身份 ≠ tab 身份”：拖到别的 leaf 是换 tab，不是换资源；
workspace 归档/删除是 lane 级静默 teardown，不走逐个资源的 close 序列。

## 目标结构

```
ui/surface/src/window/       窗口作用域契约与编排
  close.rs    CloseKind / CloseOrder / ClosePrompt / CloseDecision / CloseProgress
              trait Closeable / CloseJob
              CloseTarget / CloseJob（唯一动态擦除点）
              CloseQueue<C> / CloseRequest<C> / ClosePhase
              summary()（窗口级汇总确认）
  rename.rs   RenameError / RenameLabel / RenameTarget / trait Renamable
  resize.rs   ResizeLimits / trait Resizable
  tab.rs      trait Tab（title / close_title / accessibility / dirty / decoration）
ui/surface/src/dock/
  splitter.rs marks.rs tiling.rs drag.rs   绘制与交互原语，不再是契约层

ui/sessions/src/tab.rs                  impl Tab / Closeable / Renamable
ui/files/src/view/files/tab.rs          impl Tab / Closeable / Renamable
ui/files/src/view/files/mutate.rs       重命名/删除表单驱动（复用 surface naming）
ui/terminal/src/view/tab.rs             impl Tab / Closeable，TabProjection 同址

apps/octarium-client/src/nsh/
  window/{closing,pane,persistence,focus}.rs   custody、结算、持久化
  ui/dock/tabs/{dispatch,tabs,commands}.rs     注入 + 通用渲染
```

依赖方向：`ui/surface` ← 功能 crate ← client。`ui/sessions` 与 `ui/terminal` 需新增
`octarium-ui-surface` 依赖；`ui/surface` 不新增依赖（复用 `nsh-core`、`ui-theme`、
`ui-i18n`）。

## 契约要点

### close

```rust
pub enum CloseOrder { Decision, Process }
pub enum CloseKind { Direct, Confirm(ClosePrompt), Decide(ClosePrompt) }
pub enum CloseDecision { Save, Discard, KeepOpen }
pub enum CloseProgress { Pending, Closed, Cancelled, Failed { error: String, unknown: bool } }

pub trait Closeable {
    fn close_kind(&self) -> CloseKind;
    fn start(&self) -> Option<CloseJob>;
}
pub trait CloseJob: 'static {
    fn poll(&self) -> CloseProgress;
    fn decide(&self, decision: CloseDecision) -> Result<(), String>;
}
```

`CloseOrder` 把“先问文件、再停进程”从 client 的
`sort_by_key(matches!(ResourceIdentity::File))` 提升为 surface 的通用不变式。

### rename

```rust
pub enum RenameError { Empty, TooLong, Invalid, Duplicate, Unavailable }
pub trait Renamable {
    fn label(&self) -> RenameLabel;
    fn validate(&self, candidate: &str) -> Result<(), RenameError>;
    fn commit(&self, candidate: &str) -> Result<(), UiText>;
}
```

surface 现有 `naming_dialog` / `inline_naming` 继续承担对话框编排
（`NamingForm` 的 value / composing / current / confirm / dismiss / status），
client 不再实现 `Target::validate` 与 `NameError`。

`FileTab` 同样实现 `Renamable`，不新造规则：校验复用文件树已有的
`octarium_store::files::valid_entry_name` 与“新名不得等于原名”，提交复用文件树
现有的改名链路（`admit_tree_mutation` 的准入、`RemoteFiles::rename_entry_async`
的 wire 调用、成功后的父目录刷新与受影响文档 `CheckDisk`）。文件树的
`ResourceMutators::rename` 就是该 crate 内的注入端口，`Renamable::commit` 走它，
因此 `TabOptions::rename` 对文件 tab 是 `Enabled`，不需要第二套实现。

### tab 呈现

```rust
pub trait Tab {
    fn title(&self) -> String;
    fn close_title(&self) -> String;
    fn accessibility(&self) -> String;
    fn dirty(&self) -> bool;
    fn decoration(&self) -> AnyElement;
}
```

契约里没有 `AgentMark`、`ImageSrc`、`StatusLight` 或标记枚举：装饰由功能 crate 自绘。
状态灯与 agent 由 client 作为构造入参注入；`surface::dock::marks` 保持“只画”原语，
供功能 crate 组合。

### resize

```rust
pub struct ResizeLimits { pub min: f32, pub max: f32 }
pub trait Resizable { fn limits(&self) -> ResizeLimits; fn apply(&self, size: f32); }
```

`dock::splitter` 保留指针/键盘/可达性交互，消费 `Resizable` 提供的边界，替掉
`NAVIGATION_MIN` / `NAVIGATION_MAX` 这类 client 硬编码。

## 动态分发规则

| 规则 | 内容 |
| --- | --- |
| 静态优先 | 每帧与 `computed` 路径不用 `dyn`。tab 分派用 client 内部 `enum`，`TabRow` 只存 `TabPresentation` / `TabOptions` 等纯数据并保持 `Clone + PartialEq` |
| 擦除单点 | `dyn` 只出现在 surface 的 `CloseTarget` / `RenameTarget` / `CloseJob` 字段内；client 与功能 crate 不写 `Box<dyn Closeable>` |
| 生命周期分层 | `Closeable` 可借用（`+ 'a`），`CloseTarget::into_kind_and_job(self)` 消费句柄后借用结束；`CloseJob: 'static` 拥有 editor / binding / receipt |
| 轮询零分配 | `Box<dyn CloseJob>` 在 client 的 `Job.active` 存一次，每帧只 `&self` 轮询 |
| 对象安全 | `Closeable` / `CloseJob` / `Renamable` / `Tab` 保持对象安全；用编译期断言固定，禁止后来追加泛型方法或 `-> impl Trait` |

`CloseQueue<C>` 纯泛型（`C = CloseCapture`），不含 `dyn`。

## 不变式与验收基线

| # | 不变式 | 现有落点 |
| --- | --- | --- |
| I1 | 同一资源同时只有一个 close 在飞，重复请求合流 | `closing/queue.rs` |
| I2 | capture 准入时冻结（incarnation / generation / service），unknown 不可重放 | `Pane::request_close` |
| I3 | 先问文件（Save/Discard/Keep），再停进程 | `closing.rs` 排序 |
| I4 | 关闭完成才改 `Placements` / leaf 选中 / topology / checkpoint | `settle_close_resource`、`resolve_close` |
| I5 | 确认框窗口级单实例、Escape 顺序、焦点回退、occlusion | `ui/dock/confirmation.rs` |
| I6 | 表单信号绑定长寿命 owner，不在瞬态弹层 owner 下创建 | `window/files/mutate.rs` 的 `Fields` |
| I7 | tab 身份 `(window, leaf, PaneItem)`；资源身份 `(workspace, ResourceIdentity)`；workspace lease 是资源寿命上限 | `Placements`、`ResourcePlacementId` |

## 落地顺序

| 阶段 | 内容 | 验证 |
| --- | --- | --- |
| S1 | surface 新增 `window::{close,rename,resize,tab}`；`CloseQueue<C>` 泛型化迁入；`CloseTarget`/`CloseJob` 擦除点与对象安全断言；client `Operation` 枚举改为 `Job.active: Option<CloseJob>` | `cargo ck -p octarium-ui-surface -p octarium-client`；`cargo nextest run -p octarium-ui-surface --lib`；client `nsh::ui::dock`、`nsh::window::closing` 行为零变化 |
| S2 | `TabProjection` 迁入 `ui/terminal`；实现 `Tab` / `Closeable`；client 删除终端关闭分支与 `terminal_prompt` | `cargo ck -p octarium-ui-terminal`；`cargo nextest run -p octarium-ui-terminal --lib` |
| S3 | `ui/files` 实现 `Tab` / `Closeable`（`Decide` 路径）与 `Renamable`（复用文件树改名链路）；`mime_for_image_path`、`resolve_image_file_id` 下移 | `cargo ck -p octarium-ui-files`；`cargo nextest run -p octarium-ui-files --lib` |
| S4 | `ui/sessions` 实现 `Tab` / `Closeable` / `Renamable`；`session_tab_label` 合并逻辑迁入；client 删除 session 关闭分支与 `rename.rs` 的校验 | `cargo ck -p octarium-ui-sessions`；`cargo nextest run -p octarium-ui-sessions --lib`；`nsh::ui::shell::naming` |
| S5 | 删除 `closing/policy.rs`、`closing/queue.rs`、`tabs/resource.rs`、`tabs/marks.rs`、`Menu`、`Presentation`；`TabRef` 单点分派；`commands.rs` 身份从 `PaneItem` + model 推导 | `cargo nextest run -p octarium-client --lib nsh::ui::dock`、`nsh::app`、`nsh::window` |
| S6 | create / rename / mutate 表单驱动迁入 `ui/files`，保持 I6；补右键链路回归 | `cargo nextest run -p octarium-client --lib nsh::ui::shell::naming` |

每阶段独立提交、可单独回滚。S1–S2 无行为变化，S5 为删除与收敛，S6 才动表单归属。

## 测试计划

- 沿用基线：`ui/dock/tabs/tests/{activity,metadata,geometry,commands*}`、
  `window/closing/tests`、`nsh/ui/shell/naming/tests/file_mutate.rs`。
- 新增：`ui/sessions/tab.rs`（Untitled 回退、running → `Confirm`、dormant → `Direct`）、
  `ui/files/tab.rs`（dirty / connected → `Decide`、`unopened` → `Direct`、`Renamable` 复用文件树改名）、
  `ui/terminal/tab.rs`（`NotStarted` → `Direct`、running → `Confirm`）、
  `ui/surface/window/close.rs`（`summary` 聚合、`CloseOrder` 排序、队列去重/取消/unknown、
  `CloseTarget` 单次启动、`poll` 不分配）。
- 需要真实 daemon 的用例通过 `python3 scripts/test_client_daemon.py -- cargo nextest run ...`
  执行，裸跑会按设计失败。

## 风险与取舍

1. **执行权**：本计划让 `Closeable::start()` 返回 `CloseJob`，编排层不认识资源种类；
   若改为 client 独占执行，则 `Closeable` 只出 `CloseKind`，client 保留一处
   `match ResourceIdentity`。
2. **`Tab::decoration` 返回 `AnyElement`**：唯一让功能 crate 完全自绘的形态；代价是
   `TabRow` 不能持有元素，装饰在行渲染时按需构造。
3. **跨 crate 迁移**：`TabProjection`、`session_tab_label`、表单驱动分阶段移动，避免
   单次大改；每阶段保持可编译。
4. **`CloseQueue<C>` 泛型化**：capture 仍是 client 类型（workspace、leaf、resource
   identity），surface 只做簿记。
5. **I6 推广**：所有表单信号必须由 window 持有的字段创建，trait 只接收句柄；这是
   “弹层 owner 销毁导致表单信号失效”这一已修复缺陷的硬约束。

## 完成定义

- `apps/octarium-client/src/nsh/window/` 内不再构造资源关闭文案；`closing.rs` 无按资源
  种类的执行分支。
- client 只剩一处 `match PaneItem` 注入点（`tabs/dispatch.rs`），`rg "dyn Closeable|dyn CloseJob|dyn Renamable"`
  只命中 surface 内的擦除点。
- `cargo ck`：`octarium-ui-surface`、`octarium-ui-files`、`octarium-ui-sessions`、
  `octarium-ui-terminal`、`octarium-client` 全绿。
- `nextest`：上述 crate `--lib` 全绿；`nsh::ui::dock`、`nsh::window::closing`、
  `nsh::ui::shell::naming` 全绿；需 daemon 的用例经脚本复跑全绿。
- I1–I7 均有对应测试；`TabRow` 仍为 `Clone + PartialEq`；表单信号 owner 为 window。

## 追加：daemon 持久化会话名称（方案 B）

用户改名不依赖 agent：名称由 daemon 存储，native/history 观察只能 seed，不能覆盖用户命名。
`RenameSession`（agent intent）只保留给 agent 自己的外部改名路径，UI 改名改走
`Command::SetSessionTitle`。

### 存储（crates/store）

- `BackendStateV6` 更名 `BackendStateV7`，`BACKEND_STATE_VERSION = 7`，保留
  `BackendStateV2..=V6` 别名指向新结构。
- 新字段 `session_titles: HashMap<SessionId, String>`，`#[serde(default, skip_serializing_if = "HashMap::is_empty")]`。
- `codec.rs` 增加 `6 =>` 升级分支（v6 文档按新结构解析、置为新版本），否则既有
  v6 文档会被判 `UnsupportedVersion`。
- `validate()` 增加 `validate_session_titles`：会话必须仍在 `session_epochs` 中、标题
  trim 后非空、≤256 字节、无控制字符；`mutate` 归一化时随 membership 变化 prune。
- API（`crates/store/src/workspaces/api/sessions.rs`）：
  `set_session_title(&self, id, Option<String>) -> Result<CommandResult>`（`mutate_inner`，
  相同值走 `RegistryMutation::Unchanged`）与 `session_title(&self, id) -> Result<Option<String>>`。
  新增 `BackendStateError::InvalidSessionTitle` 并映射到 `InvalidInput`。

### 服务（crates/service）

- `backend/session.rs::set_session_title`：删除 “dormant + 无 pending history” 前置条件，
  允许任意 retained 会话；先 `registry.set_session_title(...)` 持久化，再
  `resource.set_user_title(name)`、更新 catalog summary、`publish_session`，返回 registry revision。
- `SessionResource` 增加 `user_title: Option<String>`：
  `set_user_title` 同时写 summary；`set_observed_name` 仅在 `user_title.is_none()` 时生效。
  历史效果（`opening/complete.rs` 的 `HistoryEffect::SessionName`）与 live
  `SessionInfoChanged`（`crates/sessions/src/resource/routing.rs`）改调 `set_observed_name`。
- 打开/准入（`session/admission.rs::retain_session_initialized`）先查 durable title，
  有则覆盖 summary 并 `set_user_title`，保证重启后用户命名优先。
- 发现合并（`lifecycle/opening/start.rs::merge_catalog_sessions`）同样用 durable title
  覆盖 `saved.summary.name`。

### 客户端（apps/octarium-client）

- `runtime/session/naming.rs::SessionCapture`：删除 `agent` 字段与
  `matches!(agent, "pi" | "codex" | "claude")` / `settings_agent` 门禁；`rename()` 改为
  `Command::SetSessionTitle { session, name: Some(name) }`，校验复用
  `octarium_ui_sessions::tab::validate_session_title`。
- `nsh/window/rename.rs::session_current`、`nsh/ui/dock/tabs/commands.rs` 的 capture 构造同步去掉 agent。
- `runtime/rename.rs` 的 ticket 轮询复用现有 `CommandResult` 路径；`session_phase` 需覆盖
  `Applied`/`Rejected`/`Unknown`。
- 同步 `runtime/rename/tests.rs` 构造函数与 daemon 侧 `set_session_title` 测试
  （dormant-only 断言改为任意 retained）。

### 验收

- `cargo ck -p octarium-store -p octarium-service -p octarium-client`。
- `cargo nextest run -p octarium-store --lib`（编解码/迁移/标题校验）、
  `-p octarium-service --lib rename`、`-p octarium-client --lib nsh::ui::shell::naming`。
- 手工：ACP 会话改名、运行中会话改名、daemon 重启后标题保留、native 标题更新不覆盖用户命名。
