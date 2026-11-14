<!-- wave: 3 -->
# 重构计划：主题基础（几何、断点、配方、图标）

> 状态：**历史**任务底稿。继续执行先读 [当前派发导航](README.md)，重新绑定当前 owner、API、授权与验收；下文不是新的完成声明。

先读 [共同规则](README.md) 与 [目标层级](hierarchy.md)。i18n block 名：`r-foundation`（通常不需要）。
本波只有你一个 agent；第 4 波所有页面都依赖你的产出，**API 名称必须与下文一致**。

## 可改文件

- `crates/ui-theme/**`（`design.rs`、`style.rs`、`icons.rs`、`resources/icons/`、README）

## 任务

1. **几何与断点**（`design.rs`）：按 hierarchy §2／§3 设定 `dimension::{WINDOW_HEADER = 41,
   WINDOW_HEADER_COMPACT = 48, PANE_HEADER = 38, CARD_GAP = 6, READING = 780, INSPECTOR_OVERLAY = 285,
   NAVIGATION_OVERLAY = 255}`、`shape::{CARD = 12, TAB = 6, COMPOSER = 13.5}`，断点
   `breakpoint::{COMPACT = 560, SINGLE_PANE = 800, INSPECTOR_OVERLAY = 1080, DENSE = 1250}`。
   新增纯函数：`dimension::navigation_width(window_width) -> f32`、`inspector_width(window_width)`、
   `pane_inset(window_width)`（按预览 clamp 与 ≤1250 的固定值）。已有常量若被改名，保留旧名为
   `#[deprecated]` 别名，避免其他 crate 编译中断。
2. **颜色**：逐项核对预览 `:root`（深色）与 `[data-theme="light"]` 的不透明值（shell、surface、chrome、
   inset、raised、hover、text、body、muted、quiet、line、soft-line、input-line、accent、accent-surface、
   success/warning/danger 及其 surface、message-surface/border、composer-surface/border），不一致的以预览为准；
   缺少的角色新增 `ColorRole`。只在 `design.rs` 出现原始色值。
3. **配方**（`style.rs`，全部 `pub`）：
   - `ModernStyled::modern_card()`：surface 底 + 1pt line 边 + CARD 圆角 + 裁切；
     `modern_overlay_card()`：inset 实底 + 1pt input-line 边 + CARD 圆角。
   - `tab() -> ButtonElement`：quiet 文字、TAB 圆角、选中 raised + 550 + text；`tab_close() -> ButtonElement`
     （约 16pt，60% 不透明，悬停 hover 底）。
   - `segmented_option(icon) -> ButtonElement`（C10，选中 raised）。
   - `status_dot(kind)`：`StatusDot::{Running, Idle, Danger}`，5–6pt 圆点（运行=accent、静止=quiet、危险=danger）。
   - `sidebar_heading_text()`、`kbd(text)`：侧栏标题字样与快捷键提示字样。
   - `send_action() / stop_action()`：30pt 圆形（C22）。
   已有配方（`icon`、`icon_action`、`label_action`、`empty_state`、`row`、`action`、`primary_action`）保持签名。
4. **图标**：预览用到而 `resources/icons/` 没有的：`sun`、`moon`、`list`、`circle-gauge`、`image`、`x`
   （若 `close` 已等价，则不必加 `x`）。按现有图标的网格、描边与 `currentColor` 规则绘制（可参照预览
   第 771–805 行的 symbol），并按 `icons.rs` 的注册方式加入（保持 `DRAWINGS` 排序，其断言须通过）。

## 验证

`cargo ck -p octarium-ui-theme`、clippy、`cargo nextest run -p octarium-ui-theme --lib`，以及
`cargo ck -p octarium-client`（确认没有破坏下游；下游已有的无关错误照实记录）。
报告里列出所有新 API 的确切签名，第 4 波据此实现。
