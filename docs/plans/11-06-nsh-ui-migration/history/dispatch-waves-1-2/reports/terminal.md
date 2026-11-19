# 终端页交付报告

## 1. 修改与 Modern 对照

仅修改授权视图、终端 crate README、terminal 专属 i18n 区块及本报告；未修改客户端、controller、PTY seam、runtime、settlement、宿主 trait、theme 或 manifest。工作树已有其他会话改动，不能将整个 `git status` 视为本页产物。

- `crates/ui/ui-terminal/src/view.rs`：注册 `page` 子模块，新增导出 `terminal_page`、`TerminalPageCopy`、`TerminalPageText`；保留原有 `terminal(TerminalLeaf)` 签名。
- `crates/ui/ui-terminal/src/view/page.rs`：新增 Modern 终端页。页头包含终端标题、真实观测状态和工作区终端标识；根据传入的真实 daemon terminal id 提供启动或附着动作；保留 AppKit 网格、原始回执信息、失败详情和显式恢复输入。
  - 初始未连接、启动中、失败、关闭、结束状态使用本地化 copy，非网格状态使用 `style::empty_state`。
  - 关闭进程需先打开行内确认，再显式确认；取消在前，不绑定 Enter 确认。只在确认打开且无组合输入时注册 Escape，关闭决定捕获 generation 并与当前 controller generation 再校验。
  - launch/attach 与 close 成功入队后立即禁用重复提交；从不自动重试、重放、在 mount 时启动，或在 unmount 时关闭进程。
  - 所有新页面文案与 accessibility label 由响应式 copy 生成；外部错误仅作为本地化消息的原样参数。receipt 对象原样传入 copy，禁止将入队成功伪装为执行成功。
  - native grid 始终只创建一次；语言、状态与回执更新不重建网格。
- `crates/ui/ui-terminal/src/view/page/tests.rs`：覆盖关闭动作可用状态、真实附着与启动文案分支、退出码与关闭未确认状态投影。
- `crates/ui/ui-terminal/src/view/platform.rs`：增加单独的 UI-only `terminal-composition` 通知，在 set-marked / unmark / committed text 时同步 composition。不会进入 PTY 输入队列，不改变命令序列、admission epoch 或 no-replay。组合期间禁用新页启动/附着、恢复、关闭、确认、取消动作。
- `crates/ui/ui-terminal/README.md`：新增完整入口、生命周期、typed i18n 映射与原生检查说明。
- `crates/i18n/src/message.rs`、`crates/i18n/locales/en-US.ftl`、`crates/i18n/locales/zh-CN.ftl`：只在 `dispatch:terminal` 区块插入对应内容。

### 与 `docs/previews/modern.html` 的对照

当前预览没有 terminal scene/template：终端相关内容只在字体设置样例与“新建终端”快捷键说明中，场景目录没有终端页。因此不能声称逐像素复刻了一个不存在的终端场景。

已对齐通用 Modern 规则：`modern_pane`、标题/次要信息层级、共享 `label_action`/`icon_action` 按钮、`modern_inset` 确认区、C11 空状态；颜色、字级、间距全部取自 style 角色/token；图标全部为现有资源（terminal/import/plus/refresh-cw/square/close），无假入口和演示输出。网格颜色仍由已有终端 frame/palette 数据控制，未改写为 UI 色板。

未对齐/未验收：无终端专属 HTML 构图可对比；客户端尚未挂载；没有实际原生窗口截图或交互证据。旧 `terminal(leaf)` 的历史英文 chrome 保持兼容、不作为新页入口；集成必须改用 `terminal_page`。

## 2. i18n

新增 24 个双语 key（对应同名 PascalCase `MessageId`）：

```text
terminal-not-started
terminal-running
terminal-exited-code
terminal-closing
terminal-closed
terminal-close-failed
terminal-observation-failed
terminal-start-action
terminal-attach-action
terminal-resume-action
terminal-close-action
terminal-confirm-close-title
terminal-confirm-close-detail
terminal-idle-detail
terminal-attach-detail
terminal-starting-detail
terminal-ended-detail
terminal-unavailable
terminal-input-paused
terminal-receipt-launch
terminal-receipt-attach
terminal-receipt-close
terminal-receipt-accepted
terminal-receipt-rejected
```

复用 `TerminalTitle`、`TerminalStarting`、`TerminalExited`、`TerminalFailed(reason)`、`NoticeCancel`。参数：退出码 `code`；成功回执 `operation/request/generation`；失败回执另有 `reason`。两种语言变量一致。

共享 i18n 测试还有一项主会话必须接线：`crates/i18n/src/catalog/tests/contract.rs` 的 `fixture` 当前未识别 `code` / `operation` / `request` / `generation`，它们也会触发 `unknown fixture argument`（本次全局格式化测试先在 `git-diff-limit` 的 `actual` 处停止，因此没有走到 terminal keys）。这些是终端语义所需的真实参数，不能假称已验证格式化，也不能为绕过测试改成不相关参数。建议主会话给 fixture 增加 `code` / `request` / `generation` 数值样例与 `operation` 文本样例，再重跑全局格式化测试；本 agent 无该共享测试文件的写权限。

## 3. 集成需求（由主会话执行）

新入口（仅 macOS）：

```rust
pub fn terminal_page(
    leaf: TerminalLeaf,
    attach: Option<u64>,
    copy: TerminalPageCopy,
) -> impl IntoElement;
pub type TerminalPageCopy = Rc<dyn Fn(TerminalPageText) -> String>;
```

客户端需要：

1. 在真实 `Page` 枚举/导航中新增终端页，页标识关联 acquired workspace 与 `WorkspaceTerminalId`。不硬编码演示 terminal id，不在 UI crate 引入客户端私有类型。
2. 在 connection/workspace owner 创建并保留 `TerminalController::start() -> std::io::Result<TerminalController>`，不要在 render/语言切换时重建。通过 `TerminalScope::new(WorkspaceKey, PathBuf, WorkspaceTerminalId)` 和适配器 `apps/octarium-client/src/ipc/pty/terminal.rs` 的 workspace memory-only `PtyOpener` 构造 `TerminalLeaf::new(controller.clone(), scope, opener)`。
3. 有真实 daemon terminal id 时传 `attach: Some(id)`，否则 `None`；显式动作才调用 controller。controller 一生只接受一次 launch/attach，失败/结束后的新观测需另建 controller，不能对旧 controller 自动重试。
4. 启动时用 `view::register(&Components)` 注册原生 grid。需要字体时用既有 `TerminalLeaf::with_font(impl Fn() -> TerminalFont + 'static) -> Self` 注入已解析的终端字体。
5. 注入 `TerminalPageCopy`，在 callback 内读取客户端 locale signal，并按 crate README 表格用 **typed MessageId** 完整匹配 `TerminalPageText`。终端 manifest 没有 i18n 依赖且本 agent 无权修改 manifest，因此采用计划允许的 copy seam；不能使用 enum debug 文本或字符串 key lookup 代替 typed 映射。`Receipt` 分支按 kind 解析 operation，按 result 选择 accepted/rejected，错误 reason 保持原样。
6. 页面卸载只释放 host，不能调用 close；controller 由 connection 继续保留。断开/换工作区由现有 connection custody 规则处理，不新增后台重试。
7. 焦点/IME：page 不自动抢网格焦点；行内确认不新建 modal。原生组合输入会禁用页内动作，客户端页面切换/导航的全局 IME 守卫仍由 shell 负责。确认取消后焦点路径、Tab 顺序、Escape 与原生候选窗/终端 Escape 的优先级须实际窗口验证。

不需要也没有修改 `TerminalFactory` / `TerminalRuntime`。

## 4. 验证

终端实现的编译、测试编译、Clippy、25 项库测试已通过。共享 i18n 完整测试已执行，18/21 通过、3 项失败（其他 agent 区块的 registry/catalog 不一致，详见下方）；不能声明 i18n 全绿。尚无原生窗口验收，不能声明端到端通过。

- `cargo ck -p octarium-ui-terminal` 首轮失败（exit 101）：

```text
crates/ui/ui-terminal/src/view/page.rs:6:63: warning: unused import: `dimension`
crates/ui/ui-terminal/src/view/page.rs:238:18: error[E0599]: no method named `label` found for struct `nsh_base::button::ButtonElement` in the current scope
```

另有同类错误 4 处。已删未用 import，将五处按钮 `.label(...)` 改为真实的 `.accessibility_label(...)`；修正后的任务 `bdf02c776` 已通过终端全部检查。两个早期排队任务 `b178c8dda` / `b92184246` 也因修正前的相同错误停止，不代表修正后的结果。

- `cargo fmt -p octarium-ui-terminal`：独立首轮任务 exit 0。
- `cargo ck -p octarium-ui-terminal`：修正后通过（`bdf02c776`）。
- `cargo ckt -p octarium-ui-terminal`：通过（`b7c16d66c`）；早期链因编译错误未执行不影响本次结果。
- `cargo clippy -p octarium-ui-terminal --all-targets -- -D warnings`：通过（`bdf02c776`）。
- `cargo nextest run -p octarium-ui-terminal --lib`：25/25 通过，含三个新页状态策略测试（`bdf02c776`）。
- `cargo nextest run -p octarium-i18n --lib`：首轮失败（exit 100），21 项中执行 7 项，6 通过、1 失败，14 项因 fail-fast 未运行。失败为 `catalog::tests::contract::shipping_messages_format_without_fallback`，`en-US` / `git-diff-limit`，`fixture case 0: unknown fixture argument actual`，位于 terminal ownership 外；未修改。当时 registry/key 一致性与变量一致性测试通过。独立任务 `b9a68fc7e` 也确认相同 fixture 错误（6 项执行、5 通过、1 失败）。
- `cargo nextest run -p octarium-i18n --lib --no-fail-fast`：最终完整复跑（`b7c16d66c`，exit 100），**21 项全部执行，18 通过、3 失败、0 skipped**。三项失败为 `shipping_catalogs_exactly_match_registry` / `shipping_messages_have_matching_variables` / `shipping_messages_format_without_fallback`（均在 `catalog::tests::contract`）。此时共享工作树已发生其他会话的并发修改，错误改为 `en-US` / `catalog` 缺少 21 个 sessions/subagents key：`sessions-close-tab`、`sessions-open`、`sessions-status-unknown`、`sessions-untitled`、`subagents-activity`、`subagents-canonical-reading`、`subagents-display-truncated`、`subagents-evidence-notice`、`subagents-host`、`subagents-inspect`、`subagents-last-activity`、`subagents-live-reading`、`subagents-observation-omitted`、`subagents-observation-summary`、`subagents-refreshing-reading`、`subagents-reported-elapsed`、`subagents-saved-notice`、`subagents-select-capture`、`subagents-tool`、`subagents-tool-started`、`subagents-updated-at`；`extra: []`。全部在本 agent ownership 外，未修补；由主会话待相关 agent 完成后统一整合重跑。该结果不证明之前 fixture 问题已修复，也不证明 terminal 格式化已通过。
- changed-path 主动 LSP 检查：`view.rs` / `page.rs` / `page/tests.rs` / `platform.rs` 共 4 个文件，0 diagnostics；不替代 Cargo 验证。
- 图标静态核对：上述六种 stem 全部存在。

## 5. 必须原生窗口检查

- 真实 acquired workspace + daemon PTY 的启动、附着、输出、退出码、失败/关闭回执和离页 detach；没有 native 验收前不可宣称端到端通过。
- 日文/中文 IME marked/unmark/commit、候选窗 Escape、页内动作禁用及 shell 页面切换禁用。
- Tab 与 VoiceOver 可达性、按钮可访问名称、焦点可见性；关闭决定取消/确认后的焦点恢复。
- 两步关闭与快速连点、关闭等待时离页、generation 变更；不得二次关闭或重放输入。
- 浅/深、宽/窄/短窗口、中文/英文长文案和大字级；诊断较长时是否挤压网格、视图状态切换时的网格尺寸/焦点。
- Terminal 字体变更、cell geometry、显示缩放、原生 AppKit painting 与原始选区/鼠标 custody。
