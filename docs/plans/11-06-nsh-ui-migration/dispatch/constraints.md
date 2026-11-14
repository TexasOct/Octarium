# Modern 重构批次的样式、类型与接口底稿

状态：**历史**批次约束。当前通用规则以 [派发导航](README.md)、项目指令与有效 UI 契约为准。
下文 `0.4.0` 路径、精确签名和跨波次 API 是当时的协作约定；使用 NSH `0.5.0` 时须核对当前 owner，
不能为符合旧签名保留过时抽象，也不能用本页的旧优先级覆盖当前身份、资源和持久化契约。

[目标层级](hierarchy.md) 说"做成什么样"，本文说"只能怎么做"。两者冲突时**本文优先**；
本文与 [共同规则](README.md) 冲突时 README 的所有权规则优先。违反任一 **MUST** 即视为未完成，
即使编译通过。报告中须逐节写明"已遵守／例外及原因"。

---

## 1. 样式约束

### 1.1 取值来源（MUST）

| 类别 | 唯一来源 | 禁止 |
| --- | --- | --- |
| 颜色 | `style::color(ColorRole::…)`；材质着色用 `style::tint` | `AdaptiveColor::rgb`、十六进制、`opacity()` 改前景色；唯一例外 `AdaptiveColor::TRANSPARENT` |
| 长度 | `space::*`、`dimension::*`（含 `navigation_width`／`inspector_width`／`pane_inset`）、`shape::*` | 新代码中的数字字面量长度；允许 `px(0.0)`、`px(dimension::BORDER)` |
| 字号行高 | `.modern_type(TypeRole)`、`.modern_secondary()` | 单独 `.text_size(px(n))`／`.line_height(px(n))` |
| 字重 | `ui-theme` 导出的字重常量（r-foundation 定义，见 §3.1） | 直接写 `FontWeight::…` 或数字 |
| 圆角 | `shape::{CARD, TAB, CONTROL, INPUT, COMPOSER, …}` | 字面量圆角 |
| 断点 | `breakpoint::{COMPACT, SINGLE_PANE, INSPECTOR_OVERLAY, DENSE}` | 在 feature 里写宽度阈值 |
| 原始色值 | 只允许在 `crates/ui-theme/src/design.rs` | 其他任何文件 |

触及的旧代码中出现 `rems(…)`／数字长度的，**改为 token**；没有合适 token 的，r-foundation 负责新增，
第 4 波不得自行新增 token（写进报告，由第 5 波或下一轮补）。

### 1.2 表面与层级（MUST）

- 卡片（Pane、Inspector、SettingsPage、场景页）只能用 `.modern_card()`；覆盖层只能用 `.modern_overlay_card()`。
- WorkspaceCard、Sidebar、Titlebar、所有面板头**无底色、无边框**。
- 不新增阴影、渐变、模糊、透明前景；不嵌套卡片（卡片里不再放卡片底）。
- 选中、悬停、按下只改填充与文字色，**不改变布局尺寸**（边框预留：用透明边或内嵌竖条）。

### 1.3 交互控件（MUST）

- 可交互元素只能由 `ui-theme` 配方创建：`icon_action`、`label_action`、`tab`、`tab_close`、`segmented_option`、
  `send_action`、`stop_action`、`row`、`primary_action`，或 `nsh_base::button()` 加上**已存在的配方链**。
  第 4 波不得手写新的按钮皮肤；需要新外观时写进报告。
- 每个控件必须有：rest、hover、pressed、focus（可见焦点环）、disabled（`state::DISABLED_OPACITY`）；
  有选中语义的再加 selected。配方已提供的不要覆盖。
- 纯图标控件必须有 `accessibility_label`（i18n）；有展开语义的必须设置 `AccessibilityState.expanded`。
- 状态不得只靠颜色：状态点旁须有文字、图标或无障碍名。

### 1.4 文案（MUST）

- 用户可见文字与无障碍名全部经 `MessageId`；动态内容（会话标题、文件名、错误原文）原样显示。
- 不得造本地文案枚举替代 `MessageId`；参数名中英两份一致。

### 1.5 产品诚实（MUST）

- 不放没有真实后端能力的入口（hierarchy §5 列出的预览专有项一律不做）。
- 不显示构造数据（假耗时、假百分比、假计数）；没有数据就不显示该元素。

---

## 2. 类型与代码约束

### 2.1 通用（MUST）

- 模块名等于文件名；不用 `mod.rs`；`#[path]` 只用于测试模块。
- 不新增依赖（唯一例外见 README §3 的 `octarium-i18n`）；不新增 `#[allow(dead_code)]`／`#[allow(unused)]`。
- 生产代码不新增 `unwrap()`／`expect()`／`panic!`（已有的 mutex poison 策略除外）。
- 公开 API 只增不改：已有 `pub` 函数签名不变，替换由第 5 波完成。
- 类型别名不得与 std／prelude 同名（例：不得 `type Copy = …`）。
- i18n 句柄在签名中写全类型 `ReadSignal<Rc<RefCell<octarium_i18n::I18n>>>`；本地别名统一叫 `Translations`。
- `Signal`／`Memo`／`ReadSignal` 是 `Copy`：按值传，不传引用。
- 存进结构体的回调用 `Rc<dyn Fn(…)>`；结构体派生 `Clone`。
- 取引用参数、返回 `impl IntoElement` 的函数写 `+ use<>`，或改为按值取参数。

### 2.2 响应式（MUST）

- 派生值用 `computed`（`Memo`），不要在 effect 里写另一个信号来派生。
- 不在一个信号的 `update` 闭包里写别的信号；必须写时放进 `batch`。
- `dynamic` 只依赖一个窄 `Memo`（例如"空状态原因"），不能依赖整份 `Model`，避免每次发布重建子树。
- `each` 的 key 是稳定业务身份（`SessionKey`、文件路径、运行 ID），不能是标签文字或下标。
- 布局切换（断点、覆盖层）只改样式（`style_when`／`hidden`），不卸载、不重建编辑器、终端或会话子树。

### 2.3 NSH API（MUST）

- 每个 builder 方法都要在 `~/.cargo/registry/src/*/nsh-core-0.4.0/`、`nsh-base-0.4.0/` 源码中确认存在。
  已知不存在：`ButtonElement::label`、`View::h_auto`、`Rc<RefCell<I18n>>` 的 `PartialEq`（不要把它放进比较相等的信号）。

### 2.4 测试（SHOULD）

- 新增纯函数（宽度函数、断点判定、标签模型的增删与选中）配单元测试，放在同名子模块 `tests.rs`。

---

## 3. 跨波次接口契约（MUST 与签名一致）

第 4 波各 agent 并行实现；第 5 波按这些签名接线。签名中"同 X"表示与该现有函数的参数列表完全相同。
做不到某个签名时，**不要改名硬凑**：写进报告的"契约偏差"一节，给出实际签名与原因。

### 3.1 `octarium-ui-theme`（r-foundation，第 3 波）

```rust
// design.rs
pub mod dimension {
    pub const WINDOW_HEADER: f32;          // 41
    pub const WINDOW_HEADER_COMPACT: f32;  // 48
    pub const PANE_HEADER: f32;            // 38
    pub const CARD_GAP: f32;               // 6
    pub const READING: f32;                // 780
    pub const INSPECTOR_OVERLAY: f32;      // 285
    pub const NAVIGATION_OVERLAY: f32;     // 255
    pub fn navigation_width(window_width: f32) -> f32;
    pub fn inspector_width(window_width: f32) -> f32;
    pub fn pane_inset(window_width: f32) -> f32;
}
pub mod shape { pub const CARD: f32; pub const TAB: f32; pub const COMPOSER: f32; }
pub mod breakpoint {
    pub const COMPACT: f32;            // 560
    pub const SINGLE_PANE: f32;        // 800
    pub const INSPECTOR_OVERLAY: f32;  // 1080
    pub const DENSE: f32;              // 1250
}
pub mod weight { /* REGULAR, MEDIUM, EMPHASIS(550), STRONG(600), BRAND(650)：类型为 NSH 的 FontWeight */ }

// style.rs
pub trait ModernStyled { fn modern_card(self) -> Self; fn modern_overlay_card(self) -> Self; /* 既有方法不变 */ }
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
```

`weight` 的具体写法由 r-foundation 按 NSH `FontWeight` 的真实定义决定，并在报告中给出。

### 3.2 `octarium-ui-settings`（r-settings）

```rust
impl SettingsPanel {
    pub fn sidebar(&self /* 同 panel() 的其余参数 */) -> impl IntoElement + use<>;
    pub fn page(&self /* 同 panel() 的其余参数 */) -> impl IntoElement + use<>;
    pub fn title(&self) -> Memo<octarium_i18n::message::MessageId>;   // 当前分类标题
    // 可选：仅在不改 worker 即可实现时提供
    pub fn toggle_dark(&self);
    pub fn is_dark(&self) -> Memo<bool>;
}
```

### 3.3 `octarium-ui-files`（r-files）

```rust
pub fn editor_body(/* 同 editor_panel */) -> impl IntoElement;
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FileTabLabel { pub name: String, pub directory: String, pub dirty: bool }
pub fn editor_tab_label(current: /* 同 editor_panel 的 current 参数类型 */) -> Memo<Option<FileTabLabel>>;
// files_panel / git_panel 签名不变；files_panel 的 open 回调参数类型即文件标签的身份类型。
```

### 3.4 `octarium-ui-terminal`（r-terminal，macOS）

```rust
pub fn terminal_body(/* 同 terminal_page */) -> impl IntoElement;
#[derive(Clone)]
pub struct TerminalActions {
    pub can_launch: Memo<bool>, pub can_attach: Memo<bool>, pub can_close: Memo<bool>,
    pub confirmation_open: Memo<bool>, // 真实进程关闭决定优先于外壳 Escape
    pub launch: Rc<dyn Fn()>, pub attach: Rc<dyn Fn()>,
    pub close: Rc<dyn Fn()>, // 打开显式确认，不直接结束进程
}
pub fn terminal_actions(/* 同 terminal_page */) -> TerminalActions;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TerminalTabState { NotStarted, Starting, Running, Closing, Exited, Failed }
pub fn terminal_tab_state(/* 同 terminal_page */) -> Memo<TerminalTabState>;
impl TerminalLeaf {
    pub fn with_composing(self, composing: Signal<bool>) -> Self;
}
```

R5 已替换全部旧消费者并移除 `terminal_page`/独立 `terminal` 页面；上述三个投影
必须在同一 retained owner 下使用一个 leaf 的 clones，并绑定同一 attach 身份。
`with_composing` 在 clone/投影前绑定每个 leaf 独立、生命周期覆盖子树的 pin；
真实 native marked-state 事件更新，退休只清自己的 pin，外壳聚合，绝不由轮询猜测。
`Closing` 保留真实 controller 状态（包括 Launching/Exited 后进入 Closing），不谎报 Running。
关闭 tab 只隐藏呈现；`close` 仅打开显式关闭确认，丢观察者不关闭 daemon 进程。

### 3.5 客户端外壳（r-shell，crate 内部）

```rust
// apps/octarium-client/src/nsh/ui/shell/pane.rs
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(crate) enum PaneItem {
    Session(octarium_api::SessionKey),
    File(/* files_panel 的 open 回调参数类型 */),
    Terminal,
}
#[derive(Clone)]
pub(crate) struct Pane { /* items: Memo<Vec<PaneItem>>, selected: Signal<Option<PaneItem>> */ }
impl Pane {
    pub(crate) fn new(state: &ViewState) -> Self;
    pub(crate) fn items(&self) -> Memo<Vec<PaneItem>>;
    pub(crate) fn selected(&self) -> Memo<Option<PaneItem>>;
    pub(crate) fn select(&self, item: PaneItem);      // Session 走 ViewState::select_session
    pub(crate) fn open_file(&self, item: PaneItem);   // 仅 File
    pub(crate) fn open_terminal(&self);
    pub(crate) fn close(&self, item: &PaneItem);      // 仅 File／Terminal；Session 不可关闭
}
```

`ui-message`、`ui-sessions`（composer）、`ui-subagents` 本轮**不新增**公开 API，签名全部保持不变。

---

## 4. 完成判定

1. 本 crate 的 `cargo ck`、`clippy --all-targets -- -D warnings`、`nextest --lib` 通过，或失败全部位于他人文件并照实记录；
2. 报告逐节说明 §1–§3 的遵守情况，列出契约偏差；
3. 报告附"对照 hierarchy.md 的逐项清单"（已对齐／未对齐及原因）。
