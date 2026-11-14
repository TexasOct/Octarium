# Modern visual contract

[UI contracts](README.md) · [Layout](ui-layout-contract.md) · [Controls](ui-controls-contract.md) · [NSH implementation](../../../apps/octarium-client/src/nsh/README.md)

Modern 是 Octarium 的视觉方向：暖纸／石墨的中性表面、细边界、小圆角、安静的强调色，
不靠阴影、渐变或装饰层次建立结构。数值来自设计决策，不是 NSH 或任何框架的默认值。

**唯一取值表是 [`crates/ui-theme/src/design.rs`](../../../crates/ui-theme/src/design.rs)。**
本页约定这些取值的**语义和用途**，不复制数值；改数值改源码，改用途改这里。

## 谁拥有什么

| 层 | 唯一职责 | 不承担 |
| --- | --- | --- |
| `octarium_ui_theme::design` | 深浅色角色、间距、圆角、成对字号／行高、尺寸、断点；`weight` 使用 NSH `FontWeight` | 布局选择、偏好落盘、命令或资源状态 |
| `ui-theme::style` | 把角色映射成 NSH 主题名与标准控件配方 | 自建调色板、业务可用性、回执、焦点／选择所有权 |
| NSH `ui/shell/material.rs` | app-local macOS BehindWindow 材质、宿主背景条件恢复、减少透明效果降级 | 壁纸模拟、整棵子树透明、偏好持久化 |
| NSH `ui/shell/layout.rs` | 按实测可用区域分配宽高、导航可见性和阅读预算 | 新建／关闭资源、重建编辑器、提交命令 |
| 功能模块 | 内容、真实状态、稳定 ID、回调、自身结构 | 复制公共皮肤、用显示标签当业务身份 |

`ui-theme` 同时拥有共享取值与 NSH 样式适配，无 GPUI 依赖，也不持有应用／窗口状态。
多数 token 是中立数据；`design::weight` 使用 NSH `FontWeight`，`style` 组合 NSH 控件。
该 crate 当前无可移除这些 NSH 依赖的 feature 开关。新增渲染器适配时映射现有取值，
不复制第二张表；不要把数据职责边界写成整个 crate 无框架依赖。

## 颜色角色

角色是**语义**，不是可挑选的色板。按用途取角色，不按视觉相近取角色。

| 角色 | 语义 |
| --- | --- |
| `Shell` / `Pane` / `Chrome` / `Inset` / `Raised` / `Hover` | 窗口底、独立阅读面、安静工具区、嵌入表面（输入／代码／载荷）、抬升表面、悬停层 |
| `Text` / `Body` / `Muted` / `Quiet` | 标题与主文本、正文、次要信息、最弱信息 |
| `Border` / `SoftBorder` / `InputBorder` | 结构边界、内部细分隔、字段边界 |
| `Accent` / `OnAccent` | 链接与必要强调、强调色上的文字 |
| `Selection` / `SelectionBorder` / `Focus` | 选中层、选中边界、焦点环 |
| `Success` / `Warning` / `Danger` | 真实状态 |
| `UserMessage` / `UserMessageBorder` | 用户气泡表面与边界 |
| `Composer` / `ComposerBorder` | 输入区表面与边界 |

规则：

- 深浅色都必须可读；自定义主题缺角色时由 token 层回退，不在 feature 里补默认值。
- **状态不能只靠颜色**：`Success`／`Warning`／`Danger` 必须伴随文字或图标。
- `Accent` 只用于链接和必要强调，不把所有按钮、徽标或图标染成强调色。
- 对比度目标：普通文本 ≥ 4.5:1，大文本与必要图形边界 ≥ 3:1，按最终合成背景核对。

## 文字

字号与行高成对定义，一起选。`typography` 角色是 `UI`、`SECONDARY`、`HEADING`、
`TITLE`、`BODY`、`COMPACT_BODY`、`CODE`。

- `BODY` 是阅读正文（参考 15pt／1.85）；`COMPACT_BODY` 是手机上跟随系统文字缩放的正文。
- 手机默认 16pt 并跟随系统；桌面正文横向 inset 为 24pt，手机 16pt，可受可用空间压缩。
- 代码、路径、快捷键和对齐数据用等宽字体；界面文字用已解析的 UI 字体族。
- 阅读列有逻辑宽度上限（`dimension::READING_MAX`，760pt）。宿主窗口更宽时留白，
  不把正文拉长到难读的一行。
- 缩放是改布局预算和字体比例，不是只把字号变大；控件、图标、间距和缓存测量一起验证。
- 已有样式迁移时不顺带改变原本继承的行高。

## 间距、圆角与尺寸

- 间距取 `space`：2／4／8／12／16／24／32pt。
  `PANE_GAP`（6pt）是**命名的面板分隔例外**，不是第八个通用间距，不得演变成每个控件各选一个值。
- 圆角取 `shape`：`CONTROL`、`INPUT`、`MESSAGE`、`PANE`、`CODE`，是有限角色不是自由数值。
  圆角同时约束背景、选中层和内容裁切；**不得裁掉焦点环**。
- `dimension` 里 `BORDER` 1pt、`FOCUS_RING` 2pt；实际像素按显示比例对齐。
  独立的 `PANE_HEADER` 与 `VALUE_CONTROL` 高度即使当前相等也分开维护，避免顺手合并。
- 触控目标与桌面控件尺寸是两件事：`CONTROL` 32 是桌面密度，`TOUCH_CONTROL` 48 是
  coarse-pointer 命中区。视觉图标可以较小，命中区不得重叠。
- 用户气泡宽屏不超过窗口的 84%，手机 92%；长 URL／路径换行，不整体横滚。

## 材质与降级

- 材质只作用于**背景填充**，前景文字和控件不透明；alpha 不在整棵内容子树上累乘。
- macOS 实现安装 app-local `NSVisualEffectView`（`BehindWindow`），并对同一窗口和宿主
  layer 的背景做持有／条件恢复。
- 三档用户可见含义：`opaque`／`transparent`／`blurred`。**用户选择**与**有效模式**是两件事：
  不支持或原生验收失败时回退实底，但不伪称选项已生效。
- 系统「减少透明效果」实时转为实底（shell、pane、输入、popover、modal、手机抽屉都保持实底）。
- 输入、菜单、popover、modal 始终实底，避免内容穿透。
- 手机初版不采用整屏高成本背景模糊。
- 当前**没有**材质偏好界面或持久化；这属于后续契约，不因材质已接入而视为完成。

## 不新增的东西

- 内容阴影、装饰渐变、Liquid Glass 折射。
- 桌面窗外阴影与圆角由系统管理，不在应用内重画。
- 预览里的假桌面边距、假交通灯、背景山景都不是必须进入产品的结构。
- 逐面板模糊或可调模糊半径。

## Style tuning entry points

| 要改的 | 改这里 |
| --- | --- |
| 共享角色、成对字号／行高、间距、圆角、尺寸、断点 | [`crates/ui-theme/src/design.rs`](../../../crates/ui-theme/src/design.rs) |
| 共享 NSH 控件外观、导航选中、textarea 呈现 | [`ui-theme::style`](../../../crates/ui-theme/src/style.rs) |
| 原生窗口材质与降级 | [`nsh/ui/shell/material.rs`](../../../apps/octarium-client/src/nsh/ui/shell/material.rs) |
| 响应式几何与面板预算 | [`nsh/ui/shell/layout.rs`](../../../apps/octarium-client/src/nsh/ui/shell/layout.rs) |
| 旧 Quiet 预设与角色表（GPUI 兼容，非 Modern） | [`crates/ui-theme/src/quiet.rs`](../../../crates/ui-theme/src/quiet.rs) |
| 字体族解析 | [`crates/ui-theme/src/fonts.rs`](../../../crates/ui-theme/src/fonts.rs) |
| 图标绘制 | [`crates/ui-theme/src/icons.rs`](../../../crates/ui-theme/src/icons.rs) |
| 某个功能自己的组合与内容 | 该 feature 模块 |
| 动作怎么工作（选择、持久化、命令） | 既有 feature／state owner |

按含义选择，不按数值偶然相等选择。同一角色被多处共享时改唯一 owner，
而不是在 feature 里覆盖。

## 验证

颜色、字号、圆角和材质是**渲染与原生**行为：headless 断言能证明取值被读取和布局被分配，
不能证明像素、合成、system input 或 accessibility。原生窗口、真实桌面穿透和
「减少透明效果」需各自证据。见[验证入口](../../code-index/verification.md)。
