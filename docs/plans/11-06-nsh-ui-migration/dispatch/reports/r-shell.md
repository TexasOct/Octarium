# R4 客户端 Modern 外壳交接

> 状态：**历史**证据。以下交接状态与测试结果只按所记候选、时间和平台成立；最新进展见 [当前状态](../../current-status.md)。

状态：**HANDOFF_READY（进入 R5 集成）**。最终 scoped 检查已收集；两个既有范围外测试失败及 Titlebar expanded / Terminal marked-text 接口缺口明确保持开放。父已允许按此门槛交接，但这不是原生视觉、IME、AX 或独立 reviewer 的验收通过。

## 任务边界与输入

- 依赖：已读取并沿用 `dispatch/reports/r-foundation.md` 的 R3 theme 配方、token、实际 NSH 版本与隔离构建约定；本波只调用既有 feature API。
- 真正输入为 HEAD `d9a9b17f900eccc2cd8ffaf43122990a53a3f793` 上的既有脏工作树，而不是干净 HEAD；用户原始 682 项及 R3 改动均保留。
- 开工文件哈希快照：`/tmp/octarium-modern-waves-20261112/r-shell-baseline.json`。本波没有 git 写操作、没有暂存、没有改 controller/model/IPC、theme、manifest 或 lock。
- 资源：仅 `apps/octarium-client/src/nsh/ui/**`、本报告和 i18n 的 `dispatch:r-shell` 精确区块；删除 `ui/sessions/list.rs` 是 r-shell 明确授权的退役步骤。未杀用户进程、UI、daemon 或旧 cargo 工作。
- 视觉几何/颜色依据 `docs/previews/modern.html`；完整读取实际设计指南 `/tmp/octarium-nsh-native-batch1/baseline/.agents/skills/gpui-kit-design-guides/SKILL.md` 与 `references/design-guides.md`。未改预览和 theme。

## 确切接口与数据所有权

新增 `apps/octarium-client/src/nsh/ui/shell/pane.rs`：

```rust
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(crate) enum PaneItem {
    Session(octarium_api::SessionKey),
    File(octarium_domain::workspace::WorkspaceFileId),
    Terminal,
}
#[derive(Clone)]
pub(crate) struct Pane { /* retained presentation only */ }
impl Pane {
    pub(crate) fn new(state: &ViewState) -> Self;
    pub(crate) fn items(&self) -> Memo<Vec<PaneItem>>;
    pub(crate) fn selected(&self) -> Memo<Option<PaneItem>>;
    pub(crate) fn select(&self, item: PaneItem);
    pub(crate) fn open_file(&self, item: PaneItem);
    pub(crate) fn open_terminal(&self);
    pub(crate) fn close(&self, item: &PaneItem);
}
```

- `File` 使用 Files 既有 `Open = Rc<dyn Fn(FilesScope, WorkspaceFileId) -> Result<(), UiText>>` 的精确文件身份，不以显示标题充当路径。
- Session 标签直接从当前 workspace 的 `model.sessions` 按模型顺序投影；无本地“访问顺序打开集合”，Session 不能关闭。选择与加号分别走既有 `ViewState::select_session` / `create_session`，保留请求原件、focus admission、receipt/no-replay。
- File/Terminal 标签存于以完整 `WorkspaceKey` 为 key 的 retained presentation map。关闭仅移除展示目的地；不会发送 editor Close、关闭 terminal、清空 draft 或重放命令。
- 文件重选通过当前 editor 的 `EditorView.scope` 与当前 document incarnation 构造 `EditorIntent { scope, file, incarnation, action: EditorAction::Activate }`；未拿到当前文档时不伪造重新打开。
- Files 打开先核对当前 workspace/request，再调用既有 `editor.open`；仅 admission 成功后调用 `Pane::open_file`。未新增后台命令。
- 删除 UI 私有 `Page` 与 `file_browser_open`。`ViewState::session_surface: Signal<bool>` 仅表示当前会话/辅助目的地，用于原有异步 agent 选择的离开守卫；不改变 worker custody。
- `Layout::new(state: &ViewState, pane: &Pane) -> Self`；布局内 `navigation_trigger` / `inspector_trigger` 为 retained `ElementRef`；`dismiss_overlay(&self, state: &ViewState)` 执行受守卫的关闭与焦点请求。
- `tabs(state: ViewState, layout: Layout, pane: Pane, copy: ReadSignal<Rc<RefCell<octarium_i18n::I18n>>>) -> impl IntoElement`。tab 的 `each` key 是 `PaneItem`，row signal 更新当前 request/service/incarnation；native popup 另捕获并复核 workspace/request/service fence。
- 本波无跨 crate 公共签名破坏；feature 的新 `r-*` 接口留给 R5，未提前猜测接线。
- `app/terminal.rs` 仅将旧 UI copy 别名展开为确切信号类型；未改 terminal 执行、poll、retention 或 IPC。

## hierarchy 逐项检查

| 项目 | 实现与剩余 gate |
| --- | --- |
| Titlebar | 41pt / compact 48pt；整行 window_drag，保留原生交通灯 inset；品牌、项目/分隔符/工作区、toggle-nav；右侧只有 toggle-inspector，无假 theme/switch-pane 按钮。设置态沿用既有设置标题与 panel。 |
| Sidebar | 38pt heading 调用 `sidebar_heading_text`，真实添加项目；项目 disclosure/工作区行、2pt 强调竖条、550、hover/pressed/focus/disabled；底部真实连接状态、重连和设置。运行点仅对当前模型确实有 running session 的工作区出现，未推测其他工作区。 |
| WorkspaceCard | Sidebar 的 sibling，6pt 全边 padding/gap；内部一个 Pane card 和一个 Inspector card；≤560 gap=0、card border/radius=0。无嵌套会话卡片。 |
| PaneHeader | 38pt、响应式 pane-inset；`style::tab`、真实 Session 状态点、File `file-text`、Terminal `terminal`；File/Terminal 的 `tab_close` 与 tab 是 sibling，Session 无 close。真实 plus 和 native PaneOptions。 |
| PaneOptions | 只含打开既有 Terminal 目的地、关闭当前 File/Terminal、关闭其他 File 标签；无可用项禁用。打开 Terminal 标签不伪称已启动 shell；显式 Launch/Attach/Close 仍由既有 terminal_page 及 receipt owner 负责。 |
| PaneBody | 既有 conversation、editor_panel、terminal_page 同时构造并保留，仅隐藏非选中 body；composer 不因 resize/切 tab/Settings 重建。无会话状态移到 conversation，区分无 workspace / 无 session / 已有 sessions 但尚未选择。 |
| Inspector | 既有 Files/Subagents/Git feature body；宽窗 `modern_card`，≤1080 使用 `modern_overlay_card`、宽285、右侧6pt inset，compact 平面化。宽窗初始显示，窄窗默认隐藏 overlay。 |
| Navigation overlay | ≤560 宽255、titlebar 下方左侧覆盖，compact 只显示工作区 breadcrumb；与 inspector overlay 互斥，不恢复旧 Page/Back。 |
| Escape | 使用实际 NSH `element::on_key("escape", ...)`，关闭 shell overlay 后请求聚焦原 toggle；三类 composition pin 一致阻止关闭/焦点切换。native popup/feature modal 的键盘优先级仍须实际窗口验证。 |
| 退役 | 删除 `ui/sessions/list.rs`、模块声明、Page 导航、列表 Pane、标题栏 Sessions/Editor 页面按钮及窄窗 Back；纯布局测试按新断点重写。 |

## constraints 对照

### §1.1 token

新增样式只使用 R3 `dimension` / `shape` / `typography` / `weight` / `ColorRole` 与 0、BORDER；没有写 theme、硬编码像素色或旧 rem 布局。断点使用 `COMPACT=560`、`INSPECTOR_OVERLAY=1080` 及 `dimension::{navigation_width, inspector_width, pane_inset}`；pure projection 测覆盖 560/561、1080/1081、1250/1600、非法负测量。

### §1.2 表面

Pane/Inspector 使用 `modern_card`，overlay 使用 `modern_overlay_card`；Titlebar/普通 Sidebar/Workspace 容器无额外卡片外框。compact Sidebar overlay 的背景/分界仍由语义 token 提供。Settings 只沿用已有 `settings.panel()` 替换布局，工作区 subtree hidden 而非销毁；R5 再接 settings sidebar/page。

### §1.3 交互与 AX

- 沿用共享 icon/tab/tab_close/segmented 配方完整交互态。原 Sidebar 自有 row 补齐 pressed/disabled，用 outline 焦点环避免改变几何。
- 新文案和纯图标 AX label 均 typed i18n；Session 状态由 tab 的本地化名称补足颜色含义；workspace running 点有本地化 label。项目 disclosure 的 View 发布 expanded。
- **未满足、经父明确允许转交 R5，但非验收豁免：Titlebar 两个 toggle 的 `AccessibilityState.expanded` 缺口。** 位置 `apps/octarium-client/src/nsh/ui/shell/titlebar.rs:60`（navigation trigger）及 `apps/octarium-client/src/nsh/ui/shell/titlebar.rs:122`（inspector trigger）的 `style::icon_action`。实际 NSH registry 0.4.0 `nsh-base-0.4.0/src/button.rs:9-35,59-69` 的 ButtonProps 仅提供 disabled/selected/label/role 等，默认根状态仅 selected；`nsh-macros-0.4.0/src/lib.rs:1579` 生成 ButtonElement 未实现 Accessible，`nsh-core-0.4.0/src/element/builder.rs:2580-2633` ComponentBuilder 无 expanded setter。完整源根 `/Users/texas/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/`。
- 当前两个 toggle 有真实 label/默认 Button role/selected/disabled 和 ElementRef；**selected 不是 expanded 替代品**。父决定保留共享 recipe，不复制 raw View 按钮、不改未授权 theme/framework。R5 应查不会产生重复可访问按钮的 wrapper/shared recipe 方案，必要时由父授权最小 theme/framework 改动。native AX 未验收。

### §1.4 文案

仅在 own `dispatch:r-shell` 三处区块增加 21 个 MessageId/en-US/zh-CN 匹配键；标题、路径、真实后端错误为外部数据。新增双语回归测试对全部 own key 格式化、带 title 插值和 diagnostics 进行检查。既有 feature 错误文案不在本波扩散修改。

### §1.5 产品诚实

没有假会话/运行数量、假计时、模拟 terminal 或假成功；断线/无 workspace 菜单明确禁用；native popup 返回 Answer 经 owner-scoped spawn await，无“点击即执行成功”承诺。

### §2 类型、响应式和 NSH

- 无依赖、manifest、lock 变更；无新增 production unwrap/expect/panic、dead_code/unused allow。测试 fixture 的 expect 只验证固定身份常量。
- copy 参数展开为确切 `ReadSignal<Rc<RefCell<octarium_i18n::I18n>>>`，未新增遮蔽 Copy/Send 等的别名；terminal adapter 同步仅做 copy 参数类型展开。
- 派生值由 computed 投影，未用 effect 写回派生 signal。Pane 的 map 信号仅由真实用户导航/打开/关闭更新。稳定 keyed `PaneItem` 与原有 transcript/editor/terminal ownership 保持。
- 已读实际安装 0.4.0 源核对 popup_menu/Answer/spawn、on_key、ElementRef.focus、absolute/Length::Auto、outline 及 Accessible::label，未假定不存在的 API。初次编译错误全部保留，未通过 allow 掩盖。
- 三类 IME pin 覆盖 tab select/open/close、Sidebar/标题栏、菜单/overlay Escape。**Terminal 实际 native marked-text observer 尚无既有公开接口，`terminal_composing` 保留 pin 但 adapter 未能接上真实输入法状态；R5 必须接新 terminal API，不能从源测试声称 native IME 通过。**

### §3 接口 / §4 完成判定

Pane 精确 §3.5 已提供；§3.1 theme 只消费；§3.2–3.4 feature 新 API 未猜测接线。范围内实现可进入集成；独立 reviewer 和下面 native/API gates 均保持开放。

## 验证与实际证据

统一实际 cargo：`/Users/texas/.rustup/toolchains/nightly-aarch64-apple-darwin/bin/cargo`；局部 `PATH` prepend、`RUSTUP_TOOLCHAIN=nightly`、`CARGO_TARGET_DIR=/tmp/octarium-modern-waves-20261112/target`。沿用父批准的真实 cargo 路径，避免 `.cargo/bin/cargo` wrapper 忽略 target-dir。没有 tool/provider/agent CLI fallback。

最终运行 `/tmp/octarium-modern-waves-20261112/r-shell-validate.sh`（task `be8b3997b`）；原始逐项结果 `/tmp/octarium-modern-waves-20261112/logs/r-shell-validation-final.tsv`。脚本总体 exit1，原因是以下两项范围外失败；没有过滤掉失败来制造总体绿色。以下均为最终源代码的本次结果。

| 命令 | 实际结果 | 最终日志 |
| --- | --- | --- |
| `cargo ck -p octarium-client` | **exit0** | `logs/r-shell-final-ck-final.log` |
| `cargo ckt -p octarium-client` | **exit0** | `logs/r-shell-final-ckt.log` |
| `cargo clippy -p octarium-client --all-targets -- -D warnings` | **exit0** | `logs/r-shell-final-clippy.log` |
| `cargo nextest run -p octarium-client --lib` | **exit0；50/50 passed** | `logs/r-shell-final-nextest-lib.log` |
| `cargo nextest run -p octarium-client --test ui_architecture --no-fail-fast` | **exit100；25/26 passed，1 SIGABRT**（既有 fixture） | `logs/r-shell-final-ui-architecture.log` |
| `cargo nextest run -p octarium-i18n --lib --no-fail-fast` | **exit100；20/21 passed，1 failed**（既有 terminal fixture） | `logs/r-shell-final-i18n.log` |
| `cargo fmt -p octarium-client -- --check` | exit0；未重写 unowned 文件 | `logs/r-shell-client-fmt-full.log` |
| scoped rustfmt `--check --config skip_children=true` | **exit0；仅 15 个 owned Rust 文件** | `logs/r-shell-final-fmt-owned.log` |
| `git diff --check -- <owned paths>` | exit0 | tool execution evidence |

新增/更新纯测试：`ui/shell/pane/tests.rs` 4 项（全部会话模型顺序/不可关、workspace-local presentation/无资源重放、文件路径 dedup/关闭、三 IME pin）；`ui/shell/layout/projection.rs` 2 项；`ui/sessions/tabs/tests.rs` 4 项（旧 identity fence、native menu fence、21 own bilingual keys、全部已知 status）。不使用真实 daemon 或伪造 UI 数据。

保留首次 ck 的 MenuItem/popup_menu namespace、TerminalTitle 变体、Answer.detach 不存在的错误；后续 clippy redundant async、copy alias adapter import、View label/返回类型推断错误亦均保存。`logs/r-shell-ck-{1,2,3}.log`、`r-shell-validation.tsv`、`r-shell-validation-pass{2,3,4}.tsv`、对应 `r-shell-pass{2,3,4}-*.log` 是实际失败/修复证据，不静默丢弃。

既有、范围外失败证据：

1. `ui_architecture` 的 `declaration_guard_includes_target_and_build_edges_but_excludes_dev_fixtures` 在 `apps/octarium-client/tests/ui_architecture.rs:1206` 对故意 unsupported fixture 触发 `aliased/multiline dependency needs reviewed parsing: shared = { package = "octarium-ui-sessions", version = "*" }`，随后 `fatal runtime error: failed to initiate panic, error 5, aborting` / SIGABRT。实际该测试文件未改；不删除/skip 测试来伪绿。
2. i18n `catalog::tests::contract::shipping_messages_format_without_fallback` 在 `crates/i18n/src/catalog/tests/contract.rs:319` 返回 `Failure { locale: "en-US", key: "terminal-exited-code", detail: "fixture case 0: unknown fixture argument code" }`。该 key/fixture 均既有、非 own block；own 21 键另有正面双语测试。
3. 未跑整仓验证/发布/实际 NSH 窗口；父负责集成和最终 native/browser 对照。构建、源代码与纯测试不能替代 live acceptance。

## R5 明确接线与 native 开放项

1. r-settings sidebar/page 替换现有 SettingsPanel 位置，确保 workspace tree 保留和关闭后焦点恢复。
2. r-files 新接口与文件标签身份/当前文档、关闭通知统一：当前 shell close 仅关闭展示；从 feature editor 内关闭文档可留下展示 tab，重选无当前 document 时安全拒绝，不自动重开/重放。需集成层同步文档生命周期，不能借机关闭 buffer。
3. r-terminal 新 panel/composition observer：既有 terminal_page 已真实挂载；仍需连接真实 marked-text pin，并保留原 TerminalController/opener 的 request/receipt/confirmation/no-replay。标签 open/close 不等于 launch/terminate。
4. Titlebar 两个 toggle 缺 expanded 的 API/AX gate（上节父批准交接）；状态点辅助语义、Sidebar disclosure/row、tab/close sibling、focus ring 均需原生 AX 实测。
5. 实际宽/窄/短窗、light/dark、中英文本、560/1080/1250 边界、Inspector overlay/Sidebar overlay/Escape/native popup 焦点优先级、系统交通灯/drag 区域；native 节点是否保持身份、editor undo/selection、terminal custody、composer 中文 IME/draft、transcript anchor/暂停必须实测。
6. 没有截图、浏览器/多模态 native 对照、真实输入或 daemon 结果证据；以上不得被 HANDOFF_READY 误读为已通过。

## 基线保全

最终 hash delta 与 index 记录 `/tmp/octarium-modern-waves-20261112/r-shell-delta-final.json`：本波差异共 **20 个路径**（含授权删除 `ui/sessions/list.rs`、新增 Pane/测试/报告），全部在本波授权范围内；相对实际开工快照没有剩余 unowned 差异。`noStagedFiles` 指**本波没有新增暂存**，不表示工作树原有 630 staged files 消失。index 实测仍为 `fde8b15074b2e7406ed7bcc32a82f37be103b9a053853c9b8ca6ef88e56fcaa7`，630 项完全保留。执行中曾观察 `.agents/skills/**` 的外部恢复/后续恢复原状；不是本波写入，不删除、不覆盖，最终快照无该外部差异。active LSP probe 13 文件：0 diagnostics、10 confirmed clean、3 inconclusive；不替代最终 cargo 结果。
