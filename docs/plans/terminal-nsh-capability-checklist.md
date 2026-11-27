# 终端对等能力：NSH 侧核对清单（记录）

范围：`nsh-base 0.7.1` / `nsh-core 0.7.1`。每一项都写明现状、需要的上游改动与验收标准，
用于下一次探索 nsh 时直接核对。记录当时代码状态，不构成当前契约。

## 已确认的上游事实

- `nsh_base::TerminalStyle` 已有 `inverse` 与 `hidden` 字段，但 `run_view` 只处理
  `bold/italic/underline/strikethrough/dim/hidden`（`hidden` = opacity 0），**不处理
  `inverse`**；当前视图在适配层自行交换 fg/bg。
- `TerminalEvent` 只有 `Data / Resize / TitleChange / Bell`：没有鼠标、焦点或选区事件。
- `TerminalApi` 只有 `write/write_bytes/reset/text/focus`：没有选区文本、滚动位置或
  select-all。
- `TerminalProps` 只有 `scrollback/font_family/font_size/line_height/
  accessibility_label/cursor_class/cursor_style`：光标几何由组件内联设置。
- `nsh-core` 的鼠标交互只有左键 `on_press_down`（`PressEvent` 无按钮字段）；
  `on_mouse_up` 的 `MouseEvent` 才带 `button`。

## 待核对的缺口

| 缺口 | 现在的替代 | 需要的上游能力 | 验收 |
| --- | --- | --- | --- |
| SGR 58 下划线颜色 | 丢弃（单色下划线） | `TerminalStyle::underline_color` 或自定义 `run_view` | 程序设置 `\e[58;2;…m` 后下划线呈该色 |
| DECSCUSR 光标形状 | 统一方块（`cursor_class` 可着色、可闪烁） | `TerminalProps::cursor_shape`，或允许 `cursor_style` 覆盖 w/h | `\e[5 q`/`\e[6 q` 变成竖线；`\e[4 q` 变成下划线 |
| `style.inverse` 渲染 | 适配层交换 fg/bg | `run_view` 处理 `inverse` | 设 `inverse` 的 run 正确反显 |
| 右键/中键按下 | 只能收到释放 | 按按钮的 press 事件（`on_mouse_down`） | 程序在 1000/1002 模式下收到中/右键 Press |
| 鼠标追踪时 Shift 让出本地选择 | 始终上报给程序 | 按事件切换 `pointer_events` 或可拒绝单次命中的 hit test | 程序追踪时 Shift+拖动产生本地选区 |
| 选区访问（Cmd+A/C） | 只有全量 `text()` | `selection_text()`、`select_all()` | 终端内 Cmd+A 全选、Cmd+C 复制选区 |
| 组件滚动位置（图片/链接/reflow） | 无 | `scroll_offset()` / `scroll_to()` | 图片与 OSC 8 链接在滚动后仍对齐 |
| resize reflow | alacritty 不 reflow | 上游 reflow 或其滚动 API | 缩窄窗口后历史行按新宽度重排 |

## 核对方式

```sh
rg -n "pub struct TerminalStyle|pub enum TerminalEvent|pub struct TerminalApi" \
  ~/.cargo/registry/src/index.crates.io-*/nsh-base-0.7.1/src/term
rg -n "fn on_press_down|fn on_mouse_down|pointer_events" \
  ~/.cargo/registry/src/index.crates.io-*/nsh-core-0.7.1/src/element
```

修改上游后重跑：`cargo nextest run -p octarium-ui-terminal --lib` 与客户端
`in_tree_grid_renders` 集成测试，再按上表逐项人工验证。
