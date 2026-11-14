# r-foundation：Modern NSH 主题基础交接（第 3 波）

> 状态：**历史**证据。以下交接状态与测试结果只按所记候选、时间和平台成立；最新进展见 [当前状态](../../current-status.md)。

## 状态与所有权

- 本轮问题仅为 `r-foundation`；授权改动 `crates/ui-theme/**` 与本报告。没有改动其他业务源码、Cargo 清单、锁文件或 i18n。
- 输入为 `HEAD=d9a9b17f900eccc2cd8ffaf43122990a53a3f793` 加 **682 项既有脏状态**，不是干净 HEAD。原有索引包含 630 个已暂存文件；本轮没有 git 写操作，也没有暂存任何文件。
- 本报告描述可交接的主题 API、源码检查与测试证据，不代表窗口、读屏、IME 或视觉验收；最终浏览器/原生多模态 gate 仍由父流程完成。
- **HANDOFF_READY**：最终真实隔离轮次 6 项全部 exit 0，nextest 22/22 通过，下游 client check 通过；第 4 波可使用本报告的 additive API。独立 reviewer 与最终集成/原生 gate 仍保留，不自证这些 gate 已通过。

## 实现与精确接口

### 1. `design.rs`：几何、断点、字重与颜色

```rust
pub mod dimension {
    pub const WINDOW_HEADER: f32 = 41.0;
    pub const WINDOW_HEADER_COMPACT: f32 = 48.0;
    pub const PANE_HEADER: f32 = 38.0;
    pub const CARD_GAP: f32 = 6.0;
    pub const READING: f32 = 780.0;
    pub const READING_MAX: f32 = READING;
    pub const INSPECTOR_OVERLAY: f32 = 285.0;
    pub const NAVIGATION_OVERLAY: f32 = 255.0;
    pub fn navigation_width(window_width: f32) -> f32;
    pub fn inspector_width(window_width: f32) -> f32;
    pub fn pane_inset(window_width: f32) -> f32;
}
pub mod shape {
    pub const CARD: f32 = 12.0;
    pub const TAB: f32 = 6.0;
    pub const COMPOSER: f32 = 13.5;
    pub const MESSAGE: f32 = CARD;
    pub const PANE: f32 = CARD;
}
pub mod breakpoint {
    pub const COMPACT: f32 = 560.0;
    pub const SINGLE_PANE: f32 = 800.0;
    pub const INSPECTOR_OVERLAY: f32 = 1080.0;
    pub const DENSE: f32 = 1250.0;
}
pub mod weight {
    // FontWeight = nsh_core::element::FontWeight(pub u16)
    pub const REGULAR: FontWeight = FontWeight::NORMAL; // 400
    pub const MEDIUM: FontWeight = FontWeight::MEDIUM;  // 500
    pub const EMPHASIS: FontWeight = FontWeight(550);
    pub const STRONG: FontWeight = FontWeight::SEMIBOLD; // 600
    pub const BRAND: FontWeight = FontWeight(650);
}
```

- 宽度 `<=1250`（含 1250）返回 `195 / 225 / 15`；更宽时分别为 `clamp(180, w*0.127, 262.5)`、`clamp(210, w*0.164, 315)`、`clamp(15, w*0.015, 28.5)`。采用 Modern CSS 默认 15pt 根字号的精值，层级表 262/28 是舍入；负值、负无穷与 NaN 安全落到 dense 值，正无穷饱和到最大值。
- 保留旧 `MEDIUM=600 / EXPANDED=900 / WIDE=1200` 与其他既有公开名；第 5 波显式替换旧布局策略。`READING_MAX` 安全兼容到 780。
- `ColorRole` 新增 `SuccessSurface / DangerSurface / Overlay / WindowEdge`；29 个产品语义色的浅/深不透明值逐项对照 `modern.html`，测试直接解析该预览而不制造第二份 RGB 表。预览没有 warning-surface，因此没有臆造。
- 原始色值仍只在 `design.rs`；`style.rs` 只做角色映射。原有 Quiet 兼容表和外部状态策略未改。

### 2. 页面语义 token（已提前提供，后续页面不要写本地数值）

所有长度 token 类型均为 `f32`、位于 `design::dimension`；字号/行高 token 类型为 `design::TypeRole { size: f32, line_height: f32 }`、位于 `design::typography`。确切声明和值见 `crates/ui-theme/src/design.rs`；本轮新增声明的独立导出在 `/tmp/octarium-modern-waves-20261112/r3-new-token-signatures.rs.txt`。

- 标签：`TAB_MAX=270, TAB_INSET_X=9.75, TAB_INSET_Y=5.25, TAB_GAP=8.25, TAB_CLOSE=16, TAB_CLOSE_ICON=12, TABS_GAP=2.25, TABS_INSET=1.5, TAB_STATUS_DOT=5.25`；`typography::TAB=12.3/18`。
- 状态：`STATUS_DOT=6, SELECTED_MARK=2`；`state::DISABLED_OPACITY=0.45, TAB_CLOSE_OPACITY=0.6, SEND_HOVER_BRIGHTNESS=1.08, SEND_PRESSED_BRIGHTNESS=0.94`。
- 壳/侧栏：`BRAND_INSET_* / BREADCRUMB_* / TITLE_ACTION_* / SIDEBAR_HEADING_* / SIDEBAR_ROW_* / SIDEBAR_FOOTER_* / PROJECT_* / WORKSPACE_* / DISCLOSURE_ICON`；`typography::{BRAND,BREADCRUMB,PROJECT,PROJECT_BADGE,WORKSPACE,SIDEBAR_HEADING,SIDEBAR_FOOTER,KEYBOARD_HINT}`。
- 阅读/消息：`MESSAGES_INSET_TOP=21.75, MESSAGES_INSET_BOTTOM=18, USER_MESSAGE_INSET_X=16.5, USER_MESSAGE_INSET_Y=13.5, USER_MESSAGE_GAP=28.5`，`READING_HEADING_GAP / READING_H1_AFTER / READING_H2_AFTER / READING_H3_* / TOOL_ROW_* / TOOL_ICON`；`typography::{BODY,READING_H1,READING_H2,READING_H3,TOOL,TOOL_COMMAND,TOOL_META}`，标题 tracking 同属该模块。
- 输入：`COMPOSER_ACTION=30, COMPOSER_ACTION_ICON=15, STOP_ICON=13.5, COMPOSER_TEXTAREA=66`，`COMPOSER_INSET_* / COMPOSER_WRAP_INSET_* / COMPOSER_TOOLBAR_* / COMPOSER_PICKER_* / COMPOSER_HINT_* / COMPOSER_ATTACH_ICON / COMPOSER_THINKING_ICON`；`typography::{COMPOSER,COMPOSER_HINT,COMPOSER_PICKER}`。
- 检查器：`INSPECTOR_HEADER_* / INSPECTOR_TOOLBAR_* / INSPECTOR_PICKER_* / SEGMENTED_*`；`typography::SEGMENTED`。
- 文件：`FILE_TREE_* / FILE_ROW_* / FILE_MODE_* / FILE_SOURCE_* / FILE_LINE_NUMBER_* / FILE_FOOTER_*`；`typography::{FILE_ROW,FILE_FOOTER}`。
- 子代理：`AGENT_LIST_INSET_X / AGENT_ROW_* / AGENT_TITLE_GAP / AGENT_DETAIL_* / AGENT_FACT_* / AGENT_STEP_*`；`typography::{AGENT_TITLE,AGENT_META,AGENT_DETAIL,AGENT_DETAIL_HEADING,AGENT_FACT,AGENT_STEP}`。
- 设置：`SETTINGS_READING=720`，正常/密集/紧凑 `SETTINGS_INSET_*`，`SETTINGS_NAV_* / SETTINGS_SEARCH_* / SETTINGS_GROUP_GAP / SETTINGS_SECTION_GAP / SETTINGS_PARAGRAPH_GAP / SETTINGS_ROW_* / SETTINGS_RESET_INSET_TOP`；`typography::{SETTINGS_TITLE,SETTINGS_NAV,SETTINGS_NAV_LABEL,SETTINGS_INTRO,SETTINGS_ROW,SETTINGS_NOTE}`。
- `KEYBOARD_FAMILY: &str = "monospace"`；`EMPTY_STATE_ICON=24` 将旧派生尺寸语义化。token 不决定树或业务状态；使用哪组 responsive token 由页面/外壳按契约决定。

### 2.1 全部新增常量名称与签名类型

下表各项均为 `pub const NAME: TYPE`，以模块限定名区分同名项；与上面的函数签名一起构成公开新增清单。数值在唯一 owner `design.rs`，不在下游复制。`FontWeight` 的全类型是 `nsh_core::element::FontWeight`，`TypeRole` 为 `crate::design::TypeRole`。

| `design` 子模块 | 类型 | 新增常量（精确名称） |
| --- | --- | --- |
| `shape` | `f32` | CARD, TAB, COMPOSER |
| `weight` | `FontWeight` | REGULAR, MEDIUM, EMPHASIS, STRONG, BRAND |
| `typography` | `TypeRole` | TAB, SEGMENTED, SIDEBAR_HEADING, KEYBOARD_HINT, BRAND, BREADCRUMB, WORKSPACE, COMPOSER, COMPOSER_HINT, COMPOSER_PICKER, READING_H1, READING_H2, READING_H3, PROJECT, PROJECT_BADGE, SIDEBAR_FOOTER, TOOL, TOOL_COMMAND, TOOL_META, FILE_ROW, FILE_FOOTER, AGENT_TITLE, AGENT_META, AGENT_DETAIL, AGENT_DETAIL_HEADING, AGENT_FACT, AGENT_STEP, SETTINGS_TITLE, SETTINGS_NAV, SETTINGS_NAV_LABEL, SETTINGS_INTRO, SETTINGS_ROW, SETTINGS_NOTE |
| `typography` | `f32` | SIDEBAR_HEADING_TRACKING, READING_H1_TRACKING, READING_H2_TRACKING |
| `typography` | `&str` | KEYBOARD_FAMILY |
| `dimension` | `f32` | EMPTY_STATE_ICON, WINDOW_HEADER_COMPACT, CARD_GAP, READING, INSPECTOR_OVERLAY, NAVIGATION_OVERLAY, TAB_MAX, TAB_INSET_X, TAB_INSET_Y, TAB_GAP, TAB_CLOSE, TAB_CLOSE_ICON, SEGMENTED_INSET_X, SEGMENTED_INSET_Y, SEGMENTED_GAP, STATUS_DOT, TAB_STATUS_DOT, COMPOSER_ACTION, COMPOSER_ACTION_ICON, STOP_ICON, COMPOSER_TEXTAREA, COMPOSER_INSET_TOP, COMPOSER_INSET_X, COMPOSER_INSET_BOTTOM, COMPOSER_WRAP_INSET_X, COMPOSER_WRAP_INSET_TOP, COMPOSER_WRAP_INSET_BOTTOM, COMPOSER_TOOLBAR_GAP, COMPOSER_TOOLBAR_INSET_TOP, COMPOSER_TOOLBAR_INSET_X, COMPOSER_TOOLBAR_INSET_BOTTOM, MESSAGES_INSET_TOP, MESSAGES_INSET_BOTTOM, USER_MESSAGE_INSET_X, USER_MESSAGE_INSET_Y, USER_MESSAGE_GAP, WORKSPACE_ROW_MIN, WORKSPACE_INDENT, SELECTED_MARK, SIDEBAR_HEADING_INSET_LEFT, SIDEBAR_HEADING_INSET_RIGHT, TITLE_ACTION_GAP, TITLE_ACTION_INSET, BRAND_INSET_X, BRAND_INSET_COMPACT, BREADCRUMB_INSET_LEFT, BREADCRUMB_GAP, BREADCRUMB_GAP_COMPACT, PROJECT_LIST_INSET_X, PROJECT_GROUP_GAP, SIDEBAR_ROW_INSET_X, SIDEBAR_ROW_INSET_Y, SIDEBAR_ROW_GAP, PROJECT_ICON, PROJECT_ICON_INSET, DISCLOSURE_ICON, WORKSPACE_TEXT_GAP, SIDEBAR_FOOTER_INSET_Y, SIDEBAR_FOOTER_INSET_X, SIDEBAR_FOOTER_BUTTON_INSET_X, SIDEBAR_FOOTER_GAP, TABS_GAP, TABS_INSET, READING_HEADING_GAP, READING_H1_AFTER, READING_H2_AFTER, READING_H3_BEFORE, READING_H3_AFTER, TOOL_ROW_INSET_X, TOOL_ROW_INSET_Y, TOOL_ROW_GAP, TOOL_ICON, COMPOSER_PICKER_MAX, COMPOSER_PICKER_INSET_X, COMPOSER_PICKER_INSET_Y, COMPOSER_PICKER_GAP, COMPOSER_PICKER_ICON, COMPOSER_HINT_INSET_TOP, COMPOSER_HINT_INSET_X, COMPOSER_ATTACH_ICON, COMPOSER_THINKING_ICON, INSPECTOR_HEADER_INSET_X, INSPECTOR_HEADER_GAP, SEGMENTED_GROUP_INSET, SEGMENTED_GROUP_GAP, SEGMENTED_ICON, INSPECTOR_TOOLBAR_GAP, INSPECTOR_TOOLBAR_INSET_TOP, INSPECTOR_TOOLBAR_INSET_X, INSPECTOR_TOOLBAR_INSET_BOTTOM, INSPECTOR_PICKER_INSET_X, INSPECTOR_PICKER_INSET_Y, INSPECTOR_PICKER_END, FILE_TREE_INSET_X, FILE_ROW_INSET, FILE_ROW_GAP, FILE_TREE_INDENT, FILE_MODE_INSET_X, FILE_MODE_INSET_Y, FILE_MODE_GAP, FILE_MODE_BUTTON_INSET_X, FILE_MODE_BUTTON_INSET_Y, FILE_SOURCE_INSET_Y, FILE_SOURCE_END, FILE_LINE_NUMBER_WIDTH, FILE_LINE_NUMBER_INSET, FILE_FOOTER_INSET_X, FILE_FOOTER_INSET_Y, AGENT_LIST_INSET_X, AGENT_ROW_INSET_X, AGENT_ROW_INSET_Y, AGENT_TITLE_GAP, AGENT_DETAIL_GAP, AGENT_DETAIL_INSET_X, AGENT_DETAIL_INSET_Y, AGENT_FACT_GAP, AGENT_FACT_INSET_Y, AGENT_STEP_GAP, AGENT_STEP_INSET_Y, SETTINGS_READING, SETTINGS_INSET_X, SETTINGS_INSET_Y, SETTINGS_INSET_DENSE_X, SETTINGS_INSET_DENSE_Y, SETTINGS_INSET_COMPACT_X, SETTINGS_INSET_COMPACT_Y, SETTINGS_NAV_INSET_X, SETTINGS_NAV_INSET_Y, SETTINGS_NAV_ROW_INSET_X, SETTINGS_NAV_ROW_INSET_Y, SETTINGS_NAV_ROW_GAP, SETTINGS_SEARCH_MARGIN_TOP, SETTINGS_SEARCH_MARGIN_X, SETTINGS_SEARCH_MARGIN_BOTTOM, SETTINGS_SEARCH_INSET, SETTINGS_SEARCH_GAP, SETTINGS_GROUP_GAP, SETTINGS_SECTION_GAP, SETTINGS_PARAGRAPH_GAP, SETTINGS_ROW_INSET_Y, SETTINGS_ROW_GAP, SETTINGS_ROW_GAP_COMPACT, SETTINGS_RESET_INSET_TOP |
| `breakpoint` | `f32` | COMPACT, SINGLE_PANE, INSPECTOR_OVERLAY, DENSE |
| `state` | `f32` | TAB_CLOSE_OPACITY, SEND_HOVER_BRIGHTNESS, SEND_PRESSED_BRIGHTNESS |

### 3. `style.rs`：全部新增配方及保留接口

以下 `SharedString / IntoElement / View / Svg` 均来自 `nsh_core` prelude/element；`weight` 也由 `style` 重新导出。

```rust
pub trait ModernStyled: Styled + Sized {
    fn modern_card(self) -> Self;
    fn modern_overlay_card(self) -> Self;
    // 原有 modern_type / modern_secondary / modern_pane /
    // modern_inset / modern_reading 均保持签名。
}
pub fn tab() -> nsh_base::ButtonElement;
pub fn tab_close() -> nsh_base::ButtonElement;
pub fn segmented_option(icon: &str) -> nsh_base::ButtonElement;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StatusDot { Running, Idle, Danger }
pub fn status_dot(kind: StatusDot) -> nsh_core::element::View;
pub fn send_action() -> nsh_base::ButtonElement;
pub fn stop_action() -> nsh_base::ButtonElement;
pub fn sidebar_heading_text(text: impl Into<SharedString>) -> impl IntoElement;
pub fn kbd(text: impl Into<SharedString>) -> impl IntoElement;

// 既有接口保留：
pub fn icon(name: &str) -> Svg;
pub fn icon_action(name: &str) -> nsh_base::ButtonElement;
pub fn label_action(name: &str) -> nsh_base::ButtonElement;
pub fn empty_state(name: &str, title: &str, detail: &str) -> View;
pub fn row() -> View;
pub fn action() -> View;
pub fn primary_action() -> View;
```

- 卡片：Pane 实底 + 1pt Border + 12pt 圆角 + clip；覆盖卡片：Inset 实底 + 1pt InputBorder + 12pt 圆角。不引入第二层材质/阴影。
- 标签：quiet，选中 Raised/Text/550，原生 Tab role；关闭目标必须与 tab **并列**，不能嵌套 button。segment 也带真实原生 Tab role，选中 Raised。
- `StatusDot` 是静态装饰：Running=Accent、Idle=Quiet、Danger=Danger；调用者必须补真实文字/图标/无障碍名。没有生成运行状态、计时或进度。
- 原生按钮的 rest/hover/active/focus/disabled 完整；具有选中语义的加 selected。focus 用 2pt outline+2pt offset，不在 focus 临时添加 border；stop 在 rest 预留透明边，hover 切 DangerSurface。send 保持 Accent/OnAccent，hover/pressed 采用预览亮度；disabled 为共享 0.45。
- 兼容 View 配方增加状态皮肤但不伪造原生按钮语义；新代码优先使用返回 `ButtonElement` 的配方。已有签名不能在本波改成 button。
- 调用者拥有 MessageId 文案、可访问名、callback、disabled/selected、稳定业务 key 与 IME/终端/编辑器 custody。此 crate 不创建 Model/Signal，不挂业务动态树，不触发命令，不重放操作。

### 4. 图标

新增并按序注册 `sun / moon / list / circle-gauge / image`；均为 24-unit、`currentColor`、1.65 描边、圆端/圆连接。`close` 已等价覆盖 x，未重复添加 x。已有所有图标和未知名称空绘制策略保留。

## 已安装 NSH API 核对

- 当前 `Cargo.lock` 中 `nsh-core` 与 `nsh-base` 均是 **0.4.0 registry** pin，不是发现的 git checkout。锁文件 SHA256 `d046e08ee5472f6c1e0705f64485881a6d5b8c64e732bb041c95254abfa76e55`；未改动。
- 核对目录 `/Users/texas/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/nsh-core-0.4.0/`：`src/element/style.rs:43` 的 `FontWeight(pub u16)`；`:3598/:3604/:3976` 的 font_weight/font_family/letter_spacing；`:2406/:2417/:2425` 的 outline/outline_color/outline_offset；`:2015/:1935/:2772` 的 rounded_full/overflow_hidden/brightness；`src/element/builder.rs:2289/:2455` 的 text/disabled_style。`src/props.rs` 存在 Tab role。
- `nsh-base-0.4.0/src/button.rs` 确认 selected、selected_style、disabled、role、accessibility_label 与事件转发；其原生根拥有 button/Tab 语义。
- 已知 docs helper 失败：workspace-root 依赖识别误报与 `ENOENT: no such file or directory, open '-e'`。经父原生回复批准恢复为直接读取实际已安装源码；没有备用 agent CLI/提供商，也没有增加依赖。该异常已记入 execution.md。

## hierarchy.md 逐项核对

| 项目 | 本波结果 |
| --- | --- |
| Titlebar 41/compact 48、透明头与侧栏 | 尺寸 token 已齐；本波不组装壳、不添加壳背景 |
| Pane/Inspector/Settings 外卡片及 6pt gap | 卡片/覆盖配方与 gap token 已齐；不嵌套卡片 |
| 导航/检查器/pane-inset clamp 与四断点 | 三纯函数、边界/非法宽度测试已齐；旧布局切换留 R5 |
| PaneHeader/Tab/close/selected/status | 38pt、Tab 原生配方/关闭/状态点已齐；真实标签身份和 sibling 组合由 R4 |
| 阅读 780、15/1.85、user-message/composer | 配色、字重、字号/行高、语义几何已齐；真实消息/队列/输入宿主留 R4 |
| 输入 13.5 圆角、66pt 文本区、30pt 命令 | token 与 send/stop 配方已齐；无发送/取消副作用 |
| Inspector 三段/工具栏/文件/子代理/只读 Git | 共享外观与语义 token 已齐；不伪造数据或新增入口 |
| SettingsSidebar/Page 与 720pt 阅读列 | token 齐备；真实设置 API、i18n、切换留 R4/R5 |
| ≤1080/800/560 保留挂载与覆盖层 | 本 crate 无树切换，只有纯尺寸和样式；页面仍须验证 retained 身份/IME |
| 产品边界/预览独有项 | 未实现场景选择、构造耗时、搜索会话、假附件或假设置 |

## constraints.md 逐节说明

- **§1.1** 已遵守：颜色/长度/类型/字重单一 owner；`modern_type` 用于已触及旧字号链；仅允许透明色例外，无 feature 数值。
- **§1.2** 已遵守：固体外卡片/覆盖卡片；没有阴影、渐变、模糊或透明前景；focus outline 与 stop 透明预留边保证布局不抖。
- **§1.3** 已遵守：原生按钮完整状态；配方不接管名称/业务状态；状态点明确要求额外语义。原生交互表现仍需真实窗口 gate。
- **§1.4** 已遵守：没有新增用户可见产品字符串/可访问字符串；所有 text 参数由调用者提供，无需 i18n block/测试变更。
- **§1.5** 已遵守：无模型、后端入口、假计数/计时/进度。
- **§2.1** 已遵守：无新依赖、无 production unwrap/expect/panic、无 allow(dead_code/unused)、无公开函数改签；测试位于 `design/tests.rs`、`style/tests.rs`；兼容风险见下节。
- **§2.2** 不适用业务响应式：未新增 effect/computed/update/each/dynamic。所有 retained/native 身份所有权仍由调用层承担。
- **§2.3** 已按锁定 registry 源码核对实际 builder API，无猜测不存在的方法。
- **§2.4** 已加纯函数与样式/签名/图标单元测试。
- **§3.1** 新增函数/类型/常量名称与签名一致；§3.2–§3.5 未触及。

## 契约偏差与兼容决定

1. `READING_MAX` **不标记 deprecated**：既有公共名继续可用，避免下游 `-D warnings` 因弃用中断；别名转到 READING=780。没有删除/改名旧函数；旧 breakpoint 名保留原值供 R5 显式迁移。父要求的“compat aliases safe under -D warnings”优先于计划的弃用注解建议。
2. clamp 上限采用 CSS 原精值 262.5/28.5 而不是层级表舍入 262/28；header/pane-header 严格使用 dispatch 的 41/38，而不扩大任务修改预览或使用 41.25/37.5。
3. 实际 NSH pin 为 registry 0.4.0，发现 git f8cfd1a 并不改变真实锁定来源。恢复直接源码读取已获批准。

## 验证与证据（实际完成）

最后一轮任务 `b76dadafb` exit 0，逐项原始退出码见 `/tmp/octarium-modern-waves-20261112/r3-final-validation-results.tsv`。下表命令均使用本节记录的真实 toolchain cargo、局部 PATH/RUSTUP_TOOLCHAIN 与同一个 scratch target。

| 命令 | 实际结果 | 日志（`/tmp/octarium-modern-waves-20261112/logs/`） |
| --- | --- | --- |
| `cargo ck -p octarium-ui-theme` | exit 0 | `r3-final-theme-ck.log` |
| `cargo ckt -p octarium-ui-theme` | exit 0 | `r3-final-theme-ckt.log` |
| `cargo clippy -p octarium-ui-theme --all-targets -- -D warnings` | exit 0，无 warning | `r3-final-theme-clippy.log` |
| `cargo nextest run -p octarium-ui-theme --lib` | exit 0，22 passed、0 skipped | `r3-final-theme-nextest.log` |
| `cargo fmt -p octarium-ui-theme -- --check` | exit 0 | `r3-final-theme-fmt.log` |
| `cargo ck -p octarium-client` | exit 0 | `r3-final-client-ck.log` |
| `git diff --check -- crates/ui-theme` | exit 0 | scoped whitespace check |

没有触及 i18n，无须新增/i18n 专项测试。没有跑整仓构建/测试或实际 NSH 窗口；父流程承担集成阶段的 workspace 与 native gate。本波仅做 package scoped 和计划明确要求的 downstream check。

- 新增 11 项测试（`design/tests.rs` 5 项、`style/tests.rs` 5 项、`icons.rs` 1 项）。总数 22 项全部通过；保留所有原测试。
- 新增 `design/tests.rs`：dense 边界/非法值、宽窗 clamp、兼容名、预览浅深色、类型与中间字重。
- 新增 `style/tests.rs`：所有新/旧签名可编译、无窗口构造（本地 entered Runtime + create_root/owner.dispose）、卡片风格等式、focus-outline 不变尺寸、状态语义色和单一 palette 映射。
- 更新 `icons.rs` 测试：新增图标存在，沿用 sorted/unique/24-grid/stroke/currentColor 检查。
- scoped fmt 初次因新测试数组换行失败，随后仅格式化本 crate；重跑通过，保留 `/tmp/octarium-modern-waves-20261112/logs/r3-fmt-initial.log`。
- 主验证任务 `b55deae1e` 依次保留 `r3-theme-ck.log / r3-theme-ckt.log / r3-theme-clippy.log / r3-theme-nextest.log / r3-theme-fmt.log / r3-client-ck.log`；逐项退出码 `/tmp/octarium-modern-waves-20261112/r3-validation-results.tsv`。
- 初始两次 scoped inner-loop cargo 日志独立保留；不因后续成功删除失败证据。
- 六个改动 Rust 文件主动 LSP 检查为 0 diagnostics，但最终查询只有 1 confirmed clean、5 inconclusive（push-only silent-on-clean），不宣称全部通过；LSP 当时未捕捉后续 rustc 的显式 import/重载问题，不能替代真实 cargo。
- 首轮实际失败已保留：`StyleRefinement` 没有从 prelude 导入；`View::selected_style` 接受 `IntoReactive<Style>` 而非组件的 closure。现已显式导入 `element::StyleRefinement`，并按源码使用 `Styled::selected`；没有掩盖失败或添加 lint allow。
- 还发现 PATH 中 `/Users/texas/.cargo/bin/cargo` 是忽略所有 target-dir 配置的 wrapper（警告：`this cargo always uses ./target`），故首轮并未隔离。父已批准局部 prepend `PATH=/Users/texas/.rustup/toolchains/nightly-aarch64-apple-darwin/bin:$PATH`、`RUSTUP_TOOLCHAIN=nightly` 并直接使用该真实 toolchain cargo；不是 agent/provider fallback，不改全局配置。`cargo metadata --no-deps --format-version 1` 已证实真实 target 为 `/tmp/octarium-modern-waves-20261112/target`，记录 `logs/r3-real-cargo-metadata.log`。新任务 `b85accae1` 的 `r3-isolated-*.log` 与 `r3-isolated-validation-results.tsv` 是隔离验证证据；首轮日志继续保留。

- 首次真实隔离轮次：主题 ck/ckt、clippy `--all-targets -- -D warnings` 与下游 client ck 全部 exit 0；nextest 21/22 通过，唯一新增构造测试在 `nsh-core-0.4.0/src/element/reactive.rs:164` panic：`no reactive runtime: signals are used on the engine thread, while components run`。原因是文本绑定声明也需要本地 runtime，而非产品业务错误。读实际公开 Runtime/create_root/Owner API 后，为该测试补 enter/create_root/dispose；未删测试或跳过失败。原始 nextest exit 100 日志继续保留，最终复验见下表。
- bg shell 原生终止通知没有进入本会话，`bg_wait` 返回 `No active run matched`；一次针对该观测异常的 `bg_status` 证实隔离任务已退出后读取结果，没有状态轮询循环。该工具观测缺口不改变 cargo 实际退出码。

## 基线保全与未完成 gate

- `/tmp/octarium-modern-waves-20261112/r3-baseline-preservation.json`：662 个非主题既有 tracked patch 段完全相同，28 个既有 untracked 文件哈希全部相同；主题 Cargo.toml 与实际 dirty baseline 完全相同。`r3-changed-tracked.json` 及 `logs/r3-delta-*.diff` 为相对真实脏输入而非干净 HEAD 的独立增量证据。
- 索引 SHA256 仍为 `fde8b15074b2e7406ed7bcc32a82f37be103b9a053853c9b8ca6ef88e56fcaa7`。因此“本轮未暂存文件”为真；“仓库无暂存文件”为假，630 份既有 staged 输入必须保留。
- 没有窗口截图、浏览器/原生交叉对照、可访问树检查、点击/键盘/中文 IME 或 breakpoint/custody 实测；这些是 R4/R5 与父流程的开放验收，不可从源码/构建推出通过。
- 新 theme API 本身不依赖业务内容；R4 必须提供 MessageId 名称、真实命令、稳定 key、真实选中/禁用状态；R5 必须替换旧 breakpoint 方案并验证 retained editor/terminal/composer 不重建/不重放。
