# Client 与 UI crates：单一所有者与最简边界

日期：2026-11-11。状态：**提案**。本文记录当时的目标与删除清单，不逐条认证 2026-11-13 的实施进度；当前边界须对 owner README 和源码复核。

用户本轮要求：先不考虑实际可运行性，先整理 client 与对应 UI crate 的边界，
不保留两边重复的抽象，并按最简原则整理 session 及其他 crate。
本文先确定终态与删除清单，不以旧入口兼容、逐步可编译或现有文件位置倒推架构。
本轮仅修改设计文档，不移动生产代码，不恢复测试或运行验收。

本文取代旧 [host/startup seam 草案](../history/design-host-trait-and-startup-seam.md) 中
“保留多 renderer host、用 app/lifecycle 泛化接缝恢复旧结构”的目标选择。
[现行 UI 模块契约](../../../spec/ui/ui-module-guidelines.md)、crate README 和源码仍描述当前实现；
执行迁移时必须一并更新，不能用本文把未完成的移动宣称为现状。
[implement.md](../implement.md) 仍是功能、原生、平台及发布门禁的唯一入口。
本设计不改变数据、命令权限、持久化和 unknown receipt 契约，也不新增功能承诺。

## 1. 总体决定

1. **client 是 application/composition root，不是全部 UI 功能的实现仓库。**
   保留启动、daemon/连接管理、IPC 适配、应用导航、窗口和跨功能装配。
2. **功能 crate 同时拥有该功能的状态、worker、投影和 NSH 视图。**
   不再形成“UI crate 放纯类型，client 再写一套功能 controller/view”的平行层。
3. **只有一个 NSH 产品。** 允许 UI crate 依赖 NSH；worker 模块仍不操作原生控件或响应式信号。
   不为 GPUI、假想 renderer、尚无实现的平台或测试宿主保留生产 host 泛型。
4. **先减少所有者和接口，再减少文件。** 复用同一底层状态机不算重复；
   两层一对一包装、互斥 native/legacy 状态机、没有生产消费者的 facade 才是删除对象。
5. **不新增总 UI crate、通用 Feature/Runtime/Host 框架或服务定位器。**
   现有具体类型、闭包和 typed channel 能表达的边界，不再套 trait。

目标保留 9 个现有 UI crates，删除 4 个浅层 crate；不新建 crate。
这不是“9 个永远不能变”的数量目标，而是当前生产职责核对后的最小可解释划分。

## 2. Client 的正面边界与禁止事项

| 留在 `octarium-client` | 不再留在 `octarium-client` |
| --- | --- |
| CLI、profile、daemon manager、认证、registry bootstrap | composer/draft/queue/permission 的功能状态机 |
| `ClientControl`、`RemoteWorkspace` 的 acquire/reconnect/release 与 transport lifetime | session/subagent 原始请求的功能级 custody 与结果判定 |
| `ipc/` 中 Remote/Wire 到已有 API、功能 I/O seam 的适配 | transcript 匹配、行投影、工具配对、消息 renderer |
| App/WindowRoot、页面与工作区选择、根布局、窗口材质、根级 overlay 调度 | Files/Editor/Git/Terminal/Settings/Syntax 功能 worker 与视图 |
| 组合功能 handle；传入 theme/locale/fonts 和带身份的上下文 | 一套 client 自定义的 feature DTO、Business 命令大枚举 |
| 全局菜单/快捷键路由、平台能力注册、应用退出的统一协调 | 再建 draft、偏好、文件 buffer 或恢复凭证仓库 |

`App` 决定“显示哪个功能”；feature 决定“这个功能接受什么动作，动作如何完成”。
根菜单 Cmd-S 路由到当前 Files handle，不自己实现保存；系统剪贴板能力在入口注入，
消息视图决定复制哪份原文；窗口 close 收集各 owner 的准备结果，不替它们宣布持久化成功。

`Connection` 只管理连接与 workspace admission，不再做所有 feature 的轮询调度器。
保留工作区 request fence、`WorkspaceKey`、`ServiceId`、registry authority 与连接状态；
不能把 registry request/service 与 workspace observation epoch 合成一个可互换的 generation。
功能自己负责 session incarnation、edit revision、原 request/receipt 等内部栅栏。

现有 `model.rs` 最终只组合各 crate 导出的不可变 read model，或直接由 App 分别订阅；
不在 client 重定义 `SessionRow`、`DocumentView`、Git/Terminal 状态。
现有 `ui/state.rs` 必须拆分：Page/WorkspaceSelection 留 App，composer 的 LocalEdit、
composition、Proposal/readback/FIFO/EditAck/Bound 等移入 sessions，不能整包贴上 App-global 标签。

## 3. Crate 去留与唯一职责

| 当前 crate | 决定 | 终态职责／去向 |
| --- | --- | --- |
| `ui-app` | 删除 | 当前用到的 WorkspaceSelection 与绑定进入 client 的 App 模块；未接入的 Residency/WorkspacePort/StartupPublication 等泛化生命周期接口删除，不为恢复它们重写当前入口 |
| `ui-shell` | 删除 | 已消费的 Mode/ShellInput/ShellLayout/project_layout 就地归 client 的 shell/layout；未用 notices/preferences 状态删除 |
| `ui-workspace` | 删除 | 已消费的 NavigationModel/ProjectRow/WorkspaceRow 归 client 的 navigation；workspace 本身的身份与执行不移出 domain/api/服务端 |
| `ui-framework` | 删除 | HostSlots 两槽值就地归 shell，或被具名字段消掉；未消费的 HostScope/PanelKey/PanelKind 不迁为新框架 |
| `ui-sessions` | 保留、收敛 | 单一 SessionController、workspace session observation、会话命令/草稿/恢复/inspection custody、composer 与会话视图 |
| `ui-subagents` | 保留、补齐 | 子代理 inventory/detail、证据与 child reading、对应 NSH 视图；不再持有第二份 session command owner |
| `ui-message` | 保留、补齐 | source/display correspondence、tool pairing、消息/streaming 投影、消息行 DTO、NSH 消息与 transcript 阅读组件 |
| `ui-text` | 保留 | 文本/Markdown/ANSI/image presentation 与原生 selectable rich text；无 session 身份或执行权 |
| `ui-files` | 保留、补齐 | tree/watch reconciliation、canonical editor/document、preview、Git read surface，连同各自 worker 与 NSH 视图 |
| `ui-terminal` | 保留、补齐 | emulator、frame/input、terminal worker/view、启动/关闭 settlement；PTY transport 注入 |
| `ui-settings` | 保留、补齐 | 应用偏好选择、late adoption、各 category 保存反馈与 scheduling、Settings NSH 视图 |
| `ui-syntax` | 保留、补齐 | resource registry、解析/高亮、异步 service、binding 与 NSH span 适配；不是第二个编辑器 |
| `ui-theme` | 保留、补齐 | 唯一 tokens/fonts/icons，以及真正跨 feature 复用的 NSH style/recipe；无窗口或业务状态 |

不单独拆 `ui-git`、`ui-editor`、`ui-composer`。Files 内 tree/editor/git 是并列内聚模块，
不是要求它们共享一个万能 actor；Sessions 内的职责也可分模块，不能因此各养一个 authority。

`ui-app` 的 logging/background 等未接入模块不因名称通用就全量搬入 client；
对照实际产品需求保留必要机制，日志基础能力归现有 logging，应用退出编排留 client。
未挂载的旧 Dock/close/restore 行为仍需迁移，但不必恢复旧 panel/framework 类型才能实现。
未知 panel/slot 的持久格式不得随删除 crate 一起丢弃。

## 4. 依赖方向与最小公开面

```text
client App / bootstrap / IPC adapters
  ├─ ui-sessions ── ui-subagents ── ui-message ── ui-text
  │       └──────────────────────── ui-message
  ├─ ui-files ── ui-syntax
  │       └───── ui-text
  ├─ ui-terminal
  ├─ ui-settings
  └─ ui-theme

各 UI 视图 ── ui-theme
各功能 owner ── 现有 api / domain / store 的适用契约
client IPC adapters ── wire / protocol / transport
服务端执行 ── 现有 service / sessions / host / store
```

- `ui-subagents` 不反向依赖 `ui-sessions`；它产生带 exact target 的意图，由上层 SessionController 接纳。
  子代理消息阅读通过 `ui-message`，不为复用父会话 renderer 引入环。
- feature 间不互相读取内部 actor/可变字段。Files 或 message 消费 syntax 服务；
  settings 发出配置变化，client 做 live fan-out，settings 不直接控制每个 feature 的内部状态。
- NSH 共用配方从 `ui-theme` 获取，不得让 feature 回调 client 的 `shell::style`。
  只搬已有多处实际复用的配方，不建按钮全集或新的 components facade。
- 不把平台 adapter 的每个方法都提升进 api。Session 已有 `BackendHandle`，直接用；
  Files/Git/PTY 的现有专用 seam 按下文收敛，watch 不能冒充已有 Backend query 的能力。
- view 与 worker 可以各有“原生 UI 适配”和“业务投影”，但不得各自解释 command outcome。
  不变快照、原始持久 payload 与 native pending text 也不是要强行合为同一可变对象的重复。

每个 feature 的公开面只保留：构造所需的明确依赖、非阻塞 typed handle、只读 projection、
NSH 挂载入口和确有调用者的生命周期操作。内部 request map、writer、cache、worker 与 view 子树私有。
不为了 client 原有调用方便，把整个 `controller/`、`model/`、`ui/` 目录公开。

## 5. Session：从双路径收敛为一个具体 owner

### 5.1 现状与终态的区别

当前并不是 client 和 UI crate 同时运行两套完整 session 执行系统：

- client 的 `SessionOwner = SessionController<WorkerSessionHost>` 已使用原控制器；
  observation、permissions、native draft/action/queue 的主要 custody 已进入 `ui-sessions`。
- 重复主要是 `ui-sessions` 内 native/legacy 互斥状态机，以及留在 client 的 feature worker、
  UI 协议状态与 `ChildInspections` 原始请求所有权。
- `ui-message` 的 Presentation/ActivityGroups 已被 client transcript adapter 复用；
  这里应迁移 adapter 和 renderer，而非重新实现匹配算法。

终态保留名字 `SessionController`，去掉宿主泛型：

```text
ui-sessions
  SessionController（一个 workspace 的功能 owner，运行在功能 worker）
    ├─ workspace observation / permission responding interest
    ├─ retained session state / opening / close continuation
    ├─ composers / draft transactions / send receipts
    ├─ Stop / queue restoration / recovery import proofs
    ├─ settings / agent creation / completion requests
    └─ inspection / refresh 原始请求与 retired continuation
  typed handle + readonly view     # channel/快照，不是第二个 controller
  NSH session/composer views      # UI 线程，只有原生交互和暂态
```

一个 worker 管理多个 retained session，不按 tab 再造 controller。
retired connection 的原始 pending receipts 继续由该功能保管；client 只交接新上下文，
不再在 `Connection` 里逐类 drain 旧 session。

### 5.2 明确删除的抽象

- 删除 `SessionController<H>` 的 `H`、`SessionHost`、`OwnedSessionHost` blanket adapter、
  `SessionResourceHandle` 和 `SessionPanelPort`。删除 client 的 `WorkerSessionHost/Resource/Panel`。
- 资源直接由 controller/内部 session entry 所有；确实需要共享身份时使用私有具体 handle，
  不为模拟旧 Entity 保留通用资源容器。PanelState 的 failure/cards/locale 是 projection，不是 host 资源。
- 以当前 native composer/queue/actions 的实际语义作为收敛基线，将 legacy 中仍有产品价值的
  opening/history/close/restore 行为接入同一 entry。完成接管后删除对应 legacy 状态机和 resource 副本，
  不保留 native 开关，也不把 native/legacy 两份代码改名后继续并存。
- `NativeCustody` 收入 controller 的私有状态；NativeDrafts/NativeQueue/NativeSessionActions
  不再作为三层对外 facade。原 weak lifetime 语义由一个非拥有型 typed handle 保留；
  模块内部仍可分 composer/queue/actions，不需要为“一个 owner”写成一个大文件。
- `TypedSessionClient` 若只做一对一 Backend 转发则消掉；确实承担 request retention 的部分
  内聚到对应请求模块，不再对外形成第二套 Backend API。

删除旧实现前，按“行为 → 新入口 → 唯一状态/receipt owner”对照，不以旧函数名或旧测试宿主为保留理由。
未挂载的 close/restore 能力不能因为旧实现被删除就从功能账本消失。

### 5.3 Session 与 Subagents、Message、Text 的界线

| 事项 | 唯一 owner |
| --- | --- |
| Open/Send/Stop/settings/permission/recovery 等 command admission 与原始回执 | SessionController；实际执行仍属 Backend |
| inspection 请求、admission 占用、原 receipt、request-target 对应与未知结果处理 | SessionController 的 inspection 模块；合并当前 client 与 legacy inspection 路径 |
| child inventory、证据缓存/缺失判定、ancestry replay、child reading 与 disclosure | ui-subagents；只接收带身份的已接纳结果与 facts |
| 消息 source/display 匹配、tool pairing、streaming handoff、行 DTO/行投影 | ui-message；父/child 共用 |
| 会话选择/焦点、composer 暂态、发送/权限/queue 按钮 | ui-sessions 的 view 与 typed handle |
| 文字、Markdown、ANSI、图片展示/选择复制机制 | ui-text；不知道 SessionKey |

同一 workspace 的 session observation 从 SessionController 分发 facts，不让 child pane 再建一份父会话订阅。
`ui-message` 的阅读组件不接 `SessionController`；需要 session/child 动作时发出窄、类型化事件，
由实际功能 owner 处理，不让消息 crate 获得通用命令权限。

### 5.4 合并不得破坏的顺序和生命周期

1. 保留 connection/service/opening incarnation、request、source revision、occurrence 等完整身份；
   不能用一个全局递增 revision 代替不同权限域。
2. 原生输入暂态与 worker canonical draft 分离，但属于同一 feature。
   两处 IME guard、Proposal/readback/FIFO、Bound/EditAck 独立排水仍在，拒绝旧投影不吞掉有效 ACK。
3. 接纳后只观察原 `RequestHandle`；结果 unknown 或 view 消失不新建 mutation 重发。
4. Stop → clear/restoration → discover → claim/import → durable proof → ACK 次序不变。
   payload 与导入凭证同事务持久化，只有真实成功才 ACK；`prepare_queue_restoration()` 不能作为成功证明。
5. 新 workspace acquisition 成功后才交接整包 custody；旧 owner 的撤权与 pending continuation 分开。
   新连接不得继承旧响应 grant，旧 receipt 不因 handle 失效或断开观察而被当作成功。
6. 不依赖视图 Drop 完成命令/保存/cleanup。功能 owner 负责排水；App 统一给退出期限，
   Backend 保留执行权。不能从 BEST EFFORT cleanup 推出原生窗口已有 pre-close barrier。

### 5.5 Composer 注入接口（草案，2026-11-11）

截至 2026-11-11 已下沉到 `ui-sessions`：`SessionRow`（`row`）、composer 协议
（`composer::{protocol, binding, edits, completion}`）和 `SessionHandle::apply_edit`。
client 中剩下的是 `ui/state.rs` 里约 900 行的 composer 响应式接线、composer 视图
（panel／controls／permissions／queue／attachments／completion 面板）以及 macOS
NSTextView host。它们是 UI 线程状态，原来通过 client 的 `Connection` 交意图，并直接
读写 client 的 `Model`。终态如下（尚未实施）：

```rust
// ui-sessions::composer::port —— client 用 worker 邮箱实现；所有方法只做准入
pub trait SessionPort {
    fn edit(&self, key: SessionKey, slot: DraftMode, binding: u64,
            restoration: u64, text: String) -> Result<u64, String>;   // 版本号只是准入
    fn take_applied_edits(&self) -> Vec<EditAck>;                     // 唯一的应用证明
    fn acknowledge_binding(&self, request: u64, key: SessionKey,
                           binding: u64, restoration: u64) -> Result<(), String>;
    fn composing(&self, active: bool);                                // IME pin 通知 worker
    fn send(&self, request: u64, intent: SendIntent) -> Result<(), String>;
    fn stop_work(&self, request: u64, intent: StopIntent) -> Result<(), String>;
    fn remove_attachment(&self, intent: RemoveAttachment) -> Result<(), String>;
    fn discover_commands(&self, request: u64, intent: DiscoveryIntent) -> Result<(), String>;
    fn decide(&self, request: u64, intent: DecisionIntent) -> Result<(), String>;
    fn new_agent_session(&self, request: u64, intent: AgentIntent) -> Result<(), String>;
    fn session_settings(&self, intent: SettingsSubmission) -> Result<(), String>;
}

// ui-sessions::composer::Composer —— 从 ViewState 拆出的 composer 一半
pub struct ComposerInputs {          // App 拥有、composer 只读
    pub request: Memo<u64>,          // 当前连接请求栅栏
    pub connected: Memo<bool>,
    pub service: Memo<Option<ServiceId>>,
    pub workspace: Memo<Option<WorkspaceKey>>,
    pub sessions: Memo<Vec<SessionRow>>,
    pub selected: ReadSignal<Option<SessionKey>>,
    pub watermarks: Memo<Watermarks>, // submission/stop/settings/agent 处理水位
    pub other_composition: ReadSignal<bool>, // 文件编辑器的 IME guard
    pub report: Rc<dyn Fn(String)>,  // 错误出口，写回 App 的 model.error
}
pub struct Composer { /* edits, applied_edits, binding, native_request, binding_acks,
                         adopted_row, editor_rows, completion, composition_*,
                         awaiting_*/sequence 信号 —— 全部私有 */ }
impl Composer {
    pub fn new(inputs: ComposerInputs, port: Rc<dyn SessionPort>) -> Self;
    pub fn poll(&self);                       // App 的 16ms 定时器调用
    pub fn composing(&self) -> ReadSignal<bool>;
    pub fn current(&self) -> Memo<Option<SessionRow>>; // 组合期间钉住
    pub fn on_composition_end(&self, f: impl Fn() + 'static); // App 在此 reconcile 选择
    // 视图使用的其余方法（send_disabled、permission_source、completion_* …）原样迁移
}
```

切分规则：

- 留在 App（client）：`Page`、`WorkspaceSelection`、`selected` 的写入、`select_session`
  的 focus 与页面切换、`reconcile_selection`、新建会话后的导航（`agent_selection`）、
  `Connection` 的 take／select／reconnect／stop 以及 16ms 定时器本身。
- 移入 `Composer`：`ViewState` 中 composer 的全部信号与方法；`current` 在组合期间钉住
  `composition_row` 的规则；两处 IME guard（`composing` 与 `other_composition`）。
- 视图与 host 随 `Composer` 一起移入 `ui-sessions::composer::view`。macOS host 放在
  `#[cfg(target_os = "macos")]` 下，`ui-sessions` 只在 macOS 目标上依赖
  `nsh-platform-macos`/`objc2`；注册入口由 client 的 `register_components` 调用。

必须保持的时序（迁移前后逐条对照，不靠测试宿主推断）：

1. 每帧先提交 FIFO 头，再重试 Adopted proof，再采纳 worker 发布的 model，最后用
   `take_applied_edits` 退休编辑；四步顺序不变。
2. 拒绝旧 model 发布时仍要处理 `EditAck` 和创建回执，二者不随 observation 丢弃。
3. `composing` 与 `other_composition` 任一为真时：不切换选择、不提交 Send/Stop/权限/
   附件移除、不重新 propose。
4. 采纳行（`adopted_row`）只能来自与 proposal `request_id` 精确对应的 `editor_rows` 记录。

实施顺序：先提供 `impl SessionPort for Connection` 并让 `ViewState` 的 composer 方法
改走 `port`，行为不变，可单独验证（2026-11-11 已完成：`Connection` 原有的 11 个意图方法
直接改写为该 trait 的实现，不另设转发；`ViewState.port` 与 `connection` 指向同一 worker）；
再整体移出 `Composer`（2026-11-11 已完成：`ui-sessions::composer::state::Composer<M>`，
App 模型通过 `ComposerModel` 在同一 signal 上只读访问，未复制成 Memo，以保持原有
tracked／untracked 读取语义；`ComposerInputs` 未采用）；最后移视图和 host（2026-11-11 均已完成：
host 为 `ui-sessions::composer::macos`，视图为 `ui-sessions::composer::view`，均 `cfg(target_os = "macos")`。
按用户选择的方案 A，新建 agent 会话与导航留在 App；由于 agent 选择器与 Model/Thinking 共用同一菜单组件，
App 注入的是 `AgentActions { disabled, create }` 两个行为，而不是一个独立构造的元素，以免复制菜单组件）。
§5.5 至此完成：client 不再定义任何 composer 状态、协议、视图或 host。
每一步都要求 `cargo ck`、`ui-sessions` 单测和 client 守卫通过后再进行下一步；
IME／焦点／host 读回行为另需原生验证，不能用编译通过替代。

## 6. 其他 feature 的收敛方案

### 6.1 Files / Editor / Git

**选择现有真实 NSH editor，而不是恢复闲置的旧 FilePolicy facade。**

- tree actor、editor actor、Document/native input/preview 和 Git actor/view 整体归 `ui-files`。
  tree、canonical file buffer、Git observation 各有自己的内聚 owner，不为了 crate 合并而共用一个状态机。
- `store::FileResource` 继续是已有 load/save/conflict/recreate/close 转移的唯一 owner；
  ui-files 的 Document 持有一个实例、canonical buffer 和有序 draft writer，不再复制其转移表。
- 删除未被当前生产 NSH 使用的 `ui-files::client::{FilePolicy,FilePolicyFactory}` 旧适配体系，
  相关 job/ticket/effect 类型按真实引用清理，不另造“统一 FilePolicy”包住现有 Document。
- 当前 `editor::Execute` 闭包及 `access::{Operation,Reply}` 是实际 I/O seam；
  将其中语义化 request/result 移到 ui-files 的窄 I/O 模块。
  `RemoteWorkspace/RemoteFiles`、WireFileOperation/Value/Failure/Path 编解码留 client adapter。
  Source I/O 与本地 draft 恢复/保存策略分开：后者由 ui-files 直接使用已有 FilesClientPersistence。
- 目录加载使用已有 `WorkspaceService` 闭包与 `DirectoryWatch`；结构 watch 不等于 editor 内容订阅。
  不再留一份直接解释 wire 的 FileBrowser。完整 watch 功能不伪装成已有 Backend query。
- Git 使用现有 `GitService/GitJob/GitReadJob` seam，client adapter 转换 RemoteGit；
  删除 GitReader 的另一套 remote 操作分派。Git DTO 用 api 原类型，不再复制一组 UI wire 值。

保持 resolve 后 canonical alias 去重，再建/绑定 buffer；启动恢复不依赖树点击，删除源文件的稿仍可恢复。
保留 save-inflight 新编辑、FileResource generation、draft baseline/fingerprint/line ending/source state，
保留逐 Document 有序 Store/Remove、retirement operation/revision 检查与失败不关 buffer。
preview 读取同一 pending source，不建第二份 draft/编辑器；关闭 UI 不等于已准入 Save 消失。

### 6.2 Terminal

terminal worker/view、emulator、input protocol、frame、selection/scroll 与 lifecycle settlement 归 `ui-terminal`；
`PtyOpener/RemotePty`、wire/status 转换、输出读取 cursor 和传输 I/O pump 留 client adapter。

终态不再保留面向 renderer 的通用 `TerminalFactory/TerminalRuntime` 宿主层：
将现有运行时实现收进 ui-terminal 的具体 runtime，以当前 `Input::{Write,Resize}` 有界通道、
输出/状态/cleanup completion 和 wake 收敛为**一处 PTY I/O seam**。
client 构造 adapter，注入已有 handle/通道；不另外新增 TerminalHost、TerminalBackend，
也不让 NSH view 看到 RemotePty。旧 trait 承载的操作随具体 runtime 保留，删除的是多余宿主接口。
`StartSettlement` 等原始启动结果的独立 custody 继续保留，不因删 factory 把结果交给 view Drop。

emulator worker 和 transport pump 各司其职：前者解析/产出 frame，后者只搬字节与确认远端操作。
保持 gap/parser reset、fresh prelude、不让合成字节推进远端 cursor、回复有界且锁外排空、
远端 resize 成功后才采用尺寸、sync deadline/EOF flush、detach ≠ close、原 close 回执至多一次。
当前 Terminal 尚未 App 挂载是实现缺口，不是把功能 owner 留在 client 的架构理由。

### 6.3 Settings 与共享 client writer

应用偏好统一进 `ui-settings`：现有 SettingsState、Selection、逐 category Custody、
preferences scheduling/hydration worker、保存反馈及所有应用 Settings NSH 页面。
位于当前 `ui/settings/` 的 agent/session controls 按语义进 ui-sessions，不随目录一起误迁。

- client 负责路径/profile/namespace、bootstrap、import/remote-store 建立，并注入真实 store/coordinator。
  删除功能 worker 内部 `Preferences::start(LocalProfile, PathBuf)` 式自建连接路径。
- `store::ClientPreferenceCoordinator` 仍是唯一物理 writer。ui-settings 拥有偏好 category 的
  调度与 receipt custody；不再包一层自定义持久化 schema，不另开 writer。
- App 的 workspace/Dock snapshot、退出协调也要用同一 coordinator。把现有 coordinator 的
  非拥有型 typed scheduling 能力分给实际调用者；若需补窄 handle，在 store 的原 owner 上补，
  不为 Settings、App 各创建 coordinator，不造新的 UiPersistenceService。
- 未挂载的 restore 接入时同样复用该 writer；未知字段、workspace snapshot 与其他 category patch 保留。
  draft 的独立协议与有序 writer 不强行并入偏好队列。
- early explicit choice 覆盖 late hydration；System/inherit/reset 是显式意图；
  只有匹配持久 revision 的成功可清 unsaved。明确拒绝的当前选择与已接纳 revision 的 Flush 分开。
- client 只订阅 effective preference projection 做跨功能 fan-out；font/locale/theme 不在 App 再养一份选择策略。

### 6.4 Syntax / Theme / Text

- `SyntaxService/SyntaxBinding`、取消/结果栅栏与 native token adapter 随既有 parsing/highlight
  移入 ui-syntax；不把 feature worker 留 client，不重写 parser。
- ui-theme 保持唯一 design token/font/icon owner；把当前跨 feature 共用的 NSH style/recipe 移入，
  App shell 的页面几何与窗口材质仍留 client。不是把 shell 全部改名塞进 theme。
- ui-text 保留可复用文本准备、富文本和 image presentation；读取源的授权/containment、导入 payload、
  写文件/剪贴板等实际能力由使用方的功能 owner 经注入平台能力完成，不由 text 新建资源服务。

## 7. 源码迁移路由

下列是当前源根到目标 owner，不要求逐文件原样保留目录；移动时直接 `mod foo;` 注册，
不使用生产 `#[path]`、`include!`、跨 crate 路径引用或长期开旧 re-export 兼容门面。

| 当前源根（相对仓库根） | 目标 owner／处理 |
| --- | --- |
| `apps/octarium-client/src/nsh/controller/connection.rs` | 留连接/选择/acquire；移出 feature custody、各 submission 与 retired session drain |
| `apps/octarium-client/src/nsh/controller/session/`、`controller/draft.rs`、`controller/draft/`、`controller/{agent,completion,permissions,queue}.rs` | 会话语义进 ui-sessions；transcript/child 展示部分按下两行分流 |
| `apps/octarium-client/src/nsh/ui/sessions/` | composer/conversation controls 进 ui-sessions；纯消息部分进 ui-message |
| `apps/octarium-client/src/nsh/controller/session/transcript.rs`、`ui/sessions/message.rs` | 消息投影/行 DTO/纯消息 renderer 进 ui-message；session 开关/动作不随之下沉 |
| `apps/octarium-client/src/nsh/controller/session/{subagents,child_inspection}.rs`、`controller/session/child_inspection/`、`ui/subagents.rs`、`ui/subagents/` | 原始 inspection 请求进 ui-sessions；证据/reading/view 进 ui-subagents |
| `apps/octarium-client/src/nsh/controller/{files,editor,git}.rs`、`controller/editor/`、`ui/files.rs`、`ui/files/`、`ui/editor.rs`、`ui/editor/`、`ui/git.rs` | 功能实现进 ui-files；Remote/Wire 操作分离到 client IPC adapter |
| `apps/octarium-client/src/nsh/controller/terminal.rs`、`controller/terminal/`、`ui/terminal.rs`、`ui/terminal/` | 功能进 ui-terminal；平台呈现 adapter 随 view，PTY transport adapter 留 client |
| `apps/octarium-client/src/nsh/controller/preferences.rs`、`ui/settings.rs`、`ui/settings/` | 应用偏好功能进 ui-settings；连接 bootstrap 留 client；session 设置语义进 ui-sessions |
| `apps/octarium-client/src/nsh/controller/syntax.rs`、`ui/syntax.rs` | ui-syntax |
| `apps/octarium-client/src/nsh/ui/shell/style.rs` | 真实共用样式/配方进 ui-theme，App 特有 chrome 留 client |
| `apps/octarium-client/src/nsh/model.rs`、`ui/state.rs` | 功能 DTO/交互状态就近迁移；client 只留 App selection/layout/composition |
| `crates/ui-{app,shell,workspace,framework}/` | 已用值移入 client 就近模块；删无消费者抽象与 crate 外壳，不整棵搬入一个新 app 框架 |

`reference/` 仅作遗漏行为核对，不成为生产依赖，不批量恢复旧宿主树。
移除只为 reference 服务的公开接口时，保留行为差距清单；持久格式迁移另按有效契约处理。

## 8. 实施顺序：按完整 owner 切换，不双写

本节是后续实施建议，本轮不执行。允许中间工作树暂时不可运行；不能把暂态作为完成交付。
每一批结束必须解释新 owner、被删除的旧 owner、唯一入口及尚未验证项。

1. **清组合层和共用依赖。** 搬入实际使用的 selection/navigation/layout 值，删除四个浅层 crate；
   将共用 NSH 配方移 ui-theme。先消除 feature 对 client style/模型的潜在回依赖。
2. **Message/Text 与 Subagents 展示。** 行 DTO、transcript projection/renderer 归 ui-message；
   子代理 evidence/reading/view 归 ui-subagents，inspection admission 暂按唯一原 owner 切换，不复制请求。
3. **一次收敛 Session owner。** 去掉 host 泛型，吸收当前 native 路径及 client 剩余 custody；
   对照 legacy 的 opening/history/close/restore 行为接回单一状态，删除对应旧分支与 facade。
   同批移动 composer 原生协议状态和视图，不再从 client 借业务状态。
4. **Files、Syntax、Settings 按功能切换。** 每次一起移动 worker/model/view，剥离 Remote/Wire adapter；
   删除闲置 FilePolicy；建立 Settings 与 App 共用的原 coordinator scheduling 能力。
5. **Terminal 收敛 I/O seam 并移动。** 保留 settlement 与既有 parser/input 行为；
   删除旧 factory/runtime host abstraction，不同时留下 client emulator 和 UI emulator。
6. **收尾契约与验证。** 删除残余 client feature DTO/Business 分发与转发模块；
   同步 Cargo members/dependencies、crate README、code-index、UI/目录结构契约及测试归属。
   按当时授权执行 scoped check/测试及原生验证，不继承历史绿色回执。

迁移方式是“转移唯一 owner，删旧入口”，不是新旧双写后逐步比对。
原始 pending request、durable draft 与 acquired transport lane 必须有明确保管者；
seam 的 adapter 可捕获现有 acquisition lifetime，不向 UI 公开 RemoteWorkspace，
也不为 lifetime 专门发明通用 LeaseHost。显式 release/rebind 与普通导航保持不同操作。

## 9. 设计验收与后续运行验收分开

结构完成时，应能逐项证明：

- client 只剩 bootstrap/IPC/App；没有 feature 状态机、业务结果解释或重复功能 DTO。
- 每个 state machine、原始 request/receipt、draft transaction、物理 writer 都只有一个 owner。
- ui-sessions 无 generic renderer host、无互斥 native/legacy owner、无 client inspection 副本。
- ui-files 无闲置 FilePolicy facade，editor 仍只有原 FileResource；Git 只经一个功能 seam。
- Terminal 只有一个 emulator 和一处 PTY seam；Settings/App 共享原 writer，draft 协议保持独立。
- 无 feature → client 依赖、无 ui-sessions ↔ ui-subagents 环、无第二套 tokens/recipe。
- 没有 empty forwarding crate/模块、生产路径重定向、无消费者 public trait 或为“未来通用”预留的 host。
- 现有与未挂载行为都有迁移去向；不借去重删数据、权限、保存安全、close/restore 或 no-replay 语义。

后续代码交付还必须单独验证编译、适用测试、真实 Backend/存储/PTY、native IME/焦点/滚动/退出，
以及目标平台的依赖闭包。把 NSH view 移入 UI crate 不会自动解决 wasm/手机支持。
本轮不主张当前工作树可运行、lint 全绿或迁移完成；结构设计与运行证据分别记录。
