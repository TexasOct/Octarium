# 交互逻辑复用与所有权约束

状态：**提案**。以下为实施前的行为复用与提取路线；当前 owner 和完成状态需按源码核对，不能把当时的“尚未执行”直接沿用到现在。
阶段背景见 [P0-B Backend 职责收敛](../implement.md)。
关闭准备、恢复消费权、权限 consumer 与客户端状态分别归属；Backend 前置切片完成不代表 T01–T10 提取完成。
主工作树正在远程重构，实施前重新核对符号和测试。
路径中的 `crates/`、`apps/` 均相对仓库根目录。
[2026-11-08 回归证据](../research/behavior-evidence-2026-11-08.md) 已将 T01–T10 绑定到实际通过的 22 项代表性测试，
并列出原生／NSH 缺口；这不是完整覆盖率，也不改变下列待迁移约束。

## 1. 分层与复用位置

目标依赖方向：

```text
NSH 原生入口／Web 入口
  → NSH Shell + feature views + 统一组件配方
    → feature 的中立状态／交互策略 + domain + i18n
      → api::Backend（及明确的文件／终端客户端接口）
        → 桌面本地适配，或 RemoteBackend／平台传输
          → 开发机上的 host + service + store + sessions + agents
```

- **原样复用的候选**：`crates/api/src/backend.rs`、`crates/domain` 的 DTO／reducer／identity／
  workspace layout schema、`crates/i18n` 的消息与 catalogs。具体依赖闭包仍需分别编译验证。
- **保留在开发机**：Node／Pi 子进程、PTY、宿主文件系统／watch、Git、凭据、插件、
  host／service／store 等原生能力。不能因为无 GPUI 就把它们链接进浏览器或手机。
- **提取后复用**：当前 UI crate 中的纯策略、projection identity、draft binding、设置状态机。
  去掉 `SharedString`、Kit Rope／Point、`Entity` 等泄漏后保留一个所有者；禁止 GPUI、NSH 各复制一份。
- **适配／重写**：view、reactive binding、buffer／selection、layout／measure、focus、overlay、
  native window、输入事件、绘制与测试 harness。NSH Signal 不是 Entity 的别名。
- 优先把中立策略放回现有有明确归属的模块；只有真实跨客户端复用形成稳定边界后才建独立 crate。
  不以 `shared`／`common` 大包收集所有 feature，也不让新组件反向依赖 Shell。

`ui-syntax` 不能整体标为 A：`src/registry.rs`／资源资产可复用，
`src/parsing.rs` 直接使用 `gpui_kit::base::input::{Point, Rope, RopeExt}`。
同理，消息／Markdown 的策略可提取，但整文件目前仍含 toolkit 类型。

## T01. 输入、IME、发送与队列

**当前所有者**：
`crates/ui-composer/src/composer.rs::SubmitOnEnter`；
`crates/ui/ui-sessions/src/panel/composer.rs::SessionPanel::submit_draft`；
`crates/ui/ui-sessions/src/input_policy.rs::resolve`；
`crates/ui/ui-sessions/src/panel/draft_binding.rs::DraftBinding`；后续 controller／authority 与 service prompt。

**保留／提取**：draft slot、输入策略、capability 校验、accepted／rejected 采用规则、queue authority。
NSH 重写输入控件、IME composition 事件桥、caret／selection、附件和快捷键适配。

必须保持：

1. 先保存当前 slot；pending settings／native、queue busy、导入未完成、空 payload 时按当前规则拒绝。
2. 文本／图片按当前 Backend capability 校验，UI 不另外发明队列、执行身份或重试策略。
3. accepted 只表示准入，不能提前显示已送达／已完成；只清除仍匹配原 payload 的草稿。
4. 拒绝恢复原 payload，但不能覆盖请求后用户新输入；uncertain receipt 不自动重发 mutation。
5. IME 中 Enter 只提交候选，桌面 Enter 发送、Shift+Enter 换行；手机策略见设计规范。
   现有 IME 保护来自 Kit 输入层，不在 `submit_draft` 自身，不能仅复用该方法就宣称安全。
6. 旋转、响应式换栏、后台恢复、sheet 关闭均不触发发送或清空草稿。

回归种子：
`crates/ui/ui-sessions/src/panel/tests/composer.rs::focused_enter_sends_once_and_guards_refusal_busy_empty_and_ime`。
迁移其事件级意图到 NSH 测试，并补中日文真实软键盘；原 GPUI 虚拟窗口结果不是 NSH 原生证明。

## T02. 工作区选择、保留与窗口关闭

**当前所有者**：
`crates/ui-app/src/app/navigation.rs::{run_navigation,mount_navigation_selection,suspend_selection}`；
`apps/octarium-desktop/src/app/startup/navigation.rs::{navigate_retained,select_retained_workspace_inner}`；
`crates/ui-app/src/app/native.rs::{request_native_close,prepare_native_scopes,drive_native_close}`、
`app/removal.rs`、`app/host_close.rs`，及 session authority close。

提取导航选择／reservation／revision 语义，重写 NSH mount／unmount 和原生关闭桥。
切换／隐藏只影响可见性，不隐式关闭 session／PTY；旧异步完成不能安装到新选择。
返回手机列表不是关闭工作区，系统 Back 也不得跳过 unsaved／pending close 决策。
窗口关闭须完成既有保存、拒绝与取消协议；应用退出不等于所有清理已完成。

## T03. Dock、面板身份、持久化与关闭事务

**当前所有者**：
`crates/ui-framework/src/identity.rs::{HostScope,PanelKey,PanelKind}`；
`crates/ui-framework/src/close.rs::{CloseRequest,CloseProtocol,Target::current_in}`；
`crates/ui-framework/src/{registry,snapshot}.rs` 的 registry／GPUI snapshot bridge；
`crates/ui-app/src/app/native.rs::{persist_dock_close,persist_session_scope}`、
`crates/ui-app/src/app/navigation.rs::capture_features`；
`apps/octarium-desktop/src/loader/capture.rs` 与 store preference coordinator。

- domain 布局 schema、opaque locator、saved-slot identity 继续作为产品持久格式；
  不直接替换成 NSH Dock 私有 JSON，即使当前布局代数相似。
- unknown／不可用 leaf 无损留存，late replacement 对应精确 saved-slot，不打乱其他布局。
  面板身份不是 runtime／文件访问授权。
- close 保留 **Pending／Accepted／Cancelled／Refused**，只有 accepted 后才能移除。
  校验 PanelKey **和捕获的 panel 实例**；旧 close 不得删除同 key 的新实例。
- NSH 默认 close／`onPanelRemove` 不当成保存前询问；必须证明可在移除前走应用协议。
  如公开接口不足，隐藏默认关闭并提供受控 tab header／受控布局，或做明确上游扩展；
  仍不能证明时阻止完整替代，不能接受“先删再补救”。
- 手机单页只是桌面树投影，保留桌面布局；手机最近页和宽屏布局偏好按客户端分别保存。

## T04. 消息展示、Markdown、滚动和复制

**当前所有者**：
`crates/ui/ui-message/src/presentation.rs::{Presentation,SourceKey,DisplayKey}`、
`presentation/execution.rs`、`content.rs`；
`crates/ui/ui-message/src/lib.rs::{TranscriptSync,render_conversation}`；
`crates/ui/ui-text/src/markdown/{references,file_targets,anchors}.rs`、`ansi.rs::visible_text`。

提取稳定显示身份、tool 配对、source 语义、stream → history handoff、路由与安全文本投影。
`presentation.rs` 含 `gpui_kit::SharedString`，`TranscriptSync` 混合测量／frame restoration；
不是整块直接引用。NSH 重写富文本、shaping、选择、虚拟化、图片 lease、剪贴板和焦点桥。

必须保持：

- tool 按 exact invocation ID + name 配对；文本相同不是身份。result 存在、raw error flag、
  turn 结束都不单独证明成功；hook／compaction 各保留 source 语义。
- committed history 不随每次流式更新重格式化；展开、选中、加载状态保存在真实 row ID 所有者。
- 用户暂停阅读不强拉尾部。prepend、流增长、宽度／字体变化按稳定消息锚点重测；
  列表回收或 responsive 重排不能把展开状态给了另一条消息。
- Source／Select All Copy 保留原始字节；ANSI 可见区复制 projected text。
  OSC／控制序列只安全消费，不执行为客户端指令。
- 本地／远程文件链接经过原授权路由，不能直接把 Markdown URL 当任意本机文件打开。
- NSH Markdown／DiffView 只是候选；Mermaid、本地图片、相对链接、表格选择、原文切换、
  语法主题和宽屏／手机可读性均单独证明，不以“支持 Markdown”包揽。

## T05. 文件、树、编辑与保存

**当前所有者**：
`crates/ui/ui-files/src/editor.rs::FileEditor::{save,changed_since_pending_save,capture,acknowledge_capture}`；
`crates/ui/ui-files/src/surface.rs`、`editor/batch.rs`、`navigator/watch.rs`；
`apps/octarium-desktop/src/files/editor.rs`；
`crates/store/src/files/resource.rs::FileResource::{begin_save,finish_save}` 与 service `save_existing_file`。

复用 canonical resource、request／root generation、冲突、save revision 和批量 preflight；
重写 Kit buffer／undo／selection、tree、search、preview 和 focused-save action。

- alias 共用 canonical editor；旧 load／save／preview 不污染新 owner。
- 保存期间继续编辑不能误标 clean；capture acknowledgment 必须匹配 edit revision。
  保存中不能伪造可捕获完成；保留换行格式。
- 冲突、被删、父路径替换等由宿主真实 I/O 校验，用户显式决定，不用“最后写赢”绕过。
- watch 按 active + visible 门禁，隐藏时降载但重新显示需刷新；不把手机可见页当 I/O 授权。
- 手机 source／preview／全屏编辑共用 buffer。原本 Desktop 注入的文件接口需要远程适配时，
  按该接口和协议扩展，不能从 NSH view 自己读开发机路径。

## T06. 子代理身份、历史与独立 steer

**当前所有者**：
`crates/ui/ui-sessions/src/controller/{inspection,authority}.rs` →
`crates/service/src/{inspection,child_history}.rs`；
`crates/ui/ui-subagents/src/stream/canonical.rs::ChildTranscript`、
`crates/ui/ui-subagents/src/stream.rs::ChildEvidenceCache`。

保留 ancestry replay、证据采用缓存、history／live revision 隔离；重写树、详情 editor、
active polling／withdrawal、disclosure／viewport 的 Entity 部分。

full AgentIdentity 不按名称合并；每个 child 有独立 steer draft 和 exact target。
uncertain receipt 不自动重发；只有真实 producer record／block identity 可以 handoff。
NSH view 不能解析 native envelopes、自行分配执行身份或持有 runtime keepalive。
手机返回再进入同 child，不能把另一个 child 的 draft／history 留在当前页。

## T07. 设置、hydration、即时应用与持久化

**当前所有者**：
`crates/ui/ui-settings/src/state.rs::{SettingsState,SettingsIntent,PendingOverrides}`；
`crates/ui-app/src/app/native.rs::{apply_native_preferences,poll_native}`；
`apps/octarium-desktop/src/app/persistence.rs`；
`crates/store/src/persistence/coordinator.rs::ClientPreferenceCoordinator`。

状态机可提取复用；设置 view 只发 typed change，NSH 不直接写配置文件。
早期显式 System／inherit 选择必须压过晚到 hydration；closing 拒绝新修改。
**scheduled ≠ durable saved**；保留 revision、failure、flush／finalization、成对 writer 关闭。
locale／font／theme／syntax 即时更新不得重建全部会话／编辑器并丢失状态。
会话 model／options 与全局 preference 分开；本机外观、远程开发机资源配置也分开 scope。
新材质／移动端导航偏好必须版本化、可回退；旧客户端不可因新字段丢掉既有设置。

## T08. 统一命令、overlay、焦点与可访问性

复用命令意图、文案 key、选择值和关闭决定；重写 Kit Action／Root／FocusHandle 适配。
同一个意图接受按钮、菜单、快捷键、触控输入；禁用策略只有一个来源。

NSH modal／popover 的 API 存在，不代表 Octarium 所需焦点合同已验收：
初始焦点、Tab／Shift+Tab 约束、Esc／Back topmost、触发器恢复、锚点销毁、嵌套覆盖层、
外点关闭／pointer capture、屏幕阅读器导航都需要实际验证。
失效回调按原 owner／revision 丢弃，不能回写已关闭 sheet；禁用不触发，readonly 仍可选择复制。
不要复制 GPUI Root 到 NSH，也不要自绘无语义按钮替代标准控件。

## T09. 终端与物理清理（独立硬门禁）

**当前所有者**：`crates/ui/ui-terminal/src/runtime.rs`（无 GPUI 但依赖 Alacritty）；
PTY／进程清理在 `apps/octarium-desktop/src/workspaces/terminal/`。

保留 runtime／size／PTY 生命周期及 Alacritty 语义；NSH 重写 grid／glyph paint、selection、
IME composition、焦点和键盘捕获。NSH TUI backend／terminal 风格控件 **不是终端模拟器**。

PTY keys 优先，应用 Copy／Paste 与 Ctrl+C／V 分开；bracketed paste、mouse tracking、
Shift bypass、resize 和 Unicode 宽度必须回归。shutdown request 不等于 physical cleanup；
切换保留 PTY；普通 shell fresh-process restore 启新 shell；managed leaf 只恢复 exact opaque locator，
失败保留 unavailable，绝不猜 Last 或静默降级 shell。

远程终端需要独立的 PTY 流、resize、权限、背压和断线语义，不能从会话 ANSI 文本臆造。
手机特殊键工具条／硬件键盘／软键盘 composition 不达标时，可以明确不开放移动终端，
但不能据此宣布桌面 GPUI 已可完全替代。

## T10. RemoteBackend、离线与移动生命周期

**当前已有**：`apps/octarium-client/src/ipc/backend.rs::RemoteBackend`／RemoteWorkspace；
当前 client 支持 command／query／snapshot／events／cancel／permission 和 typed subagent 适配。
本机 owner-only socket／token、bounded pending、请求 origin + protocol ID 匹配已有实现依据。
不是“从零补 RemoteBackend”，也不等于公网或浏览器链路已交付。

复用客户端状态机和 wire 边界，验证移动／wasm 能用的依赖闭包。接续
[远程 daemon server](../../11-10-quic-direct-remote/tasks/05-daemon-server.md)、
[首次 SSH 初始化](../../11-10-quic-direct-remote/tasks/03-first-init-ssh.md)、
[客户端 link/recovery](../../11-10-quic-direct-remote/tasks/06-client-link.md)
及[协议契约](../../11-10-quic-direct-remote/tasks/01-protocol-contract.md)，不在 UI 层另建一套协议。

- 选择一个经过认证、加密且可撤销的网络 lane；Web 需要浏览器可用的 HTTPS／WebSocket 等适配，
  具体选择在远程计划中定稿。没有浏览器 transport 不能把 Unix 客户端直接编成网页。
- 身份绑定、权限范围、凭据安全保存／清除、证书校验、连接上限和背压都必须验收。
  Web 还需服务端 origin／会话安全设计，不能把长期宿主密钥放在前端 bundle 中。
- snapshot capture + listener 保持同一 revision barrier，按协议 cursor 恢复；gap／超界需显式重同步。
- 未知 mutation outcome 不自动重放；离线可编辑本地 draft，不暗中积攒发送命令冒充成功。
- iOS／Android 后台挂起、被杀、网络切换后恢复选中对象、draft 和订阅，不假定永久 socket。
  进程内状态保留和进程被杀后的持久恢复是两个测试项目。
- 手机可见状态要区分 disconnected、reconnecting、permission denied、unknown receipt；
  宿主任务能继续不表示客户端离线期间可以给出实时进度。

## 2. 提取与迁移约束

每个 T 项先补纯状态机／事件序列回归，再挪动实现。保存原 identity、revision、
来源证据、错误与断言，不以“迁移更方便”为由改变契约或删测试。
在提取完成前 GPUI 继续调用旧入口；完成后双方适配同一中立入口，单一数据源逐步切换。
模块名等于文件名，生产 `mod foo;` 对应 `foo.rs`；不使用生产 `#[path]` 伪造目录迁移。
