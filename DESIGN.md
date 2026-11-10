# Octarium 设计规范

本文是 Octarium 固定的产品设计与样式约束入口，适用于新增界面、组件开发、
样式修改和 UI 评审。正式入口正在由 GPUI 替换为 NSH。
**视觉样式以 [Modern preview](docs/previews/modern.html) 为最高依据**；本文、Modern
规范或现有样式封装与预览冲突时，视觉上遵循预览。状态、身份、权限、持久化与生命周期
仍遵守有效行为契约，不因演示文案或布局扩权。实现映射见
[Modern 样式与响应式规范](docs/plans/11-06-nsh-ui-migration/design.md)。

NSH 的公共取值由 [ui-theme/src/design.rs](crates/ui-theme/src/design.rs) 唯一维护，
[原生样式适配](apps/octarium-client/src/nsh/ui/shell/style.rs)只映射这些角色并组合标准控件。
下文涉及 Quiet、GPUI Kit、`MaterialTokens` 与旧组件构造器的具体规则，适用于尚未替换的
GPUI 实现及显式临时回退；不据此给 NSH 再建一套 Quiet 皮肤，也不顺带重绘旧视图。
两者共用状态、身份、数据安全与可访问性原则，但不长期保留两套产品。

本文定义产品规则，Rust token 和组件源码定义实际取值，
[UI 样式系统指南](docs/spec/ui/ui-style-system.md)说明具体修改方法。
修改公共设计时，应同步更新受影响的实现与文档。

## 1. 设计方向

Octarium 是面向本地 Pi 会话的桌面工作区。会话阅读与输入是主要任务，文件、
终端和子代理是围绕当前工作展开的辅助能力。

- **原生桌面优先。** 保持窗口操作、键盘路径、菜单、持久导航和可调整面板。
- **安静、清晰、精确。** 优先通过排版、分组、对齐和留白建立层级，克制使用
  强调色、边框、阴影和容器。
- **内容优先。** 主要工作区获得剩余空间；辅助信息保持可扫描，不抢占主任务。
- **复用先于创造。** 优先组合当前框架的标准语义控件与 Octarium 共用配方；
  NSH 不为复用样式依赖 GPUI，不用可点击容器代替原生控件。
- **语义先于取值。** 同一职责使用同一 token；相同数值不代表相同职责。
- **状态必须可见。** 用户应能区分悬停、按下、焦点、选中、禁用、加载和失败。

NSH 框架层以官方 [Design Guides](https://nsh.dev/docs/design-guides) 与
[Coding Guides](https://nsh.dev/docs/coding-guides)及锁定 revision 的源码为准。
项目内的 [GPUI Kit Design Guides](.agents/skills/gpui-kit-design-guides/references/design-guides.md)
与 [Coding Guides](.agents/skills/gpui-kit/references/coding-guides.md)仅约束尚未替换的 GPUI 实现。
开始 UI 工作前应阅读当前框架的对应规范，不将另一框架的组件 API 套到 NSH。用户的明确指令优先；
发现文档与实现不一致时，应核对当前源码与测试并修正文档，不能把差异当作
重新设计整个界面的理由。

## 2. 样式归属

依赖方向保持为：功能界面 → 共享组件 → 主题与框架。

| 要修改的内容 | 统一入口 | 职责边界 |
| --- | --- | --- |
| Quiet 调色板与预设 | [quiet.rs](crates/ui-theme/src/quiet.rs) | 中立的 8 个预设与两套 27 role 取值；不在页面中另建颜色表 |
| 主题应用 | 渲染适配层（GPUI 实现已移除） | 主题注册、模式切换与刷新属于渲染器；取值仍由 `quiet.rs` 提供 |
| NSH 颜色角色、间距、圆角、文字、尺寸与断点 | [ui-theme/src/design.rs](crates/ui-theme/src/design.rs) | 无工具包依赖的 Modern 公共取值；feature 不另建 token 表 |
| NSH 主题映射和重复控件配方 | [nsh/ui/shell/style.rs](apps/octarium-client/src/nsh/ui/shell/style.rs) | 返回标准 NSH 控件，不持有选择、草稿、命令或持久化状态 |
| NSH 原生窗口材质 | [nsh/ui/shell/material.rs](apps/octarium-client/src/nsh/ui/shell/material.rs) | app-local BehindWindow、背景条件恢复、实时减少透明效果降级；不改前景 opacity 或偏好状态 |
| 旧视图的间距、圆角、文字和尺寸 | [ui-theme/src/lib.rs](crates/ui-theme/src/lib.rs) | 中立数值（逻辑像素／rem 倍数），渲染适配层负责转成自身类型 |
| 字体选择与阅读族替换 | [fonts.rs](crates/ui-theme/src/fonts.rs) | 偏好与继承留在 domain；本文件只保留 macOS 虚拟系统族的替换规则 |
| 产品图标族 | [icons.rs](crates/ui-theme/src/icons.rs) 与 [resources/icons](crates/ui-theme/resources/icons) | 24 网格、1.65 描边的统一轮廓图标；名称、字节与网格断言，不持有渲染器 asset source |
| 重复控件的样式 | [nsh/ui/shell/style.rs](apps/octarium-client/src/nsh/ui/shell/style.rs) | NSH adapter 返回标准控件；旧 `octarium-component` 控件包已删除 |
| 页面结构与响应式布局 | 各功能 crate 的视图 | 决定分栏、内容宽度、局部间距和滚动区域 |
| 状态、命令与副作用 | 原有功能或服务所有者 | 不转移到样式 helper 中 |

NSH 材质只使用共享背景 alpha，文字、输入与控件保持实底；不复制预览壁纸或假交通灯。
显式 Send 可以使用主操作强调，但不因此成为 Enter 默认提交或权限默认批准。
材质偏好界面与持久化尚未迁移；真实桌面合成效果需独立于窗内截图核对。

组件内部 padding 由组件负责，组件之间的 gap 由父级负责。
需要修改一类控件时，先修改它的共同入口，再检查实际调用方；不要在每个页面
叠加相同的覆盖样式。只有真实重复且职责一致的样式才进入共享层。

## 3. 颜色与表面

页面渲染时通过 `MaterialTokens::current(cx)` 读取当前 Quiet 语义角色；
`MaterialTokens` 名称只保留为兼容 API，不再表示 Material 3 视觉目标。
标准控件沿用活动的 GPUI Kit 主题。不要把某次读取的颜色长期缓存到视图中。

| 角色 | 用途 |
| --- | --- |
| `outer_canvas` | 窗口与工作区外层画布 |
| `surface` | 主要内容 pane 表面 |
| `surface_container_low` | sidebar 表面；既有载荷消费者分阶段采用 |
| `surface_container` | inset 输入与值选择表面 |
| `surface_container_high` | chrome 与浮层表面，不等同于中性选中填充 |
| `MaterialTokens::raised(cx)`、`hover` | Dock / 嵌套选择的中性选中填充、独立悬停填充 |
| `on_surface` | 主要文字 |
| `on_surface_variant` | 说明、元信息和次要文字 |
| `outline_variant` | 安静的分隔与边界 |
| `outline`、`focus` | 较强边界与焦点提示 |
| `primary` | 主操作或选择强调 |
| `primary_container`、`on_primary_container` | 需要强调色的选择背景和文字，不用于 Dock 中性选中 |
| `success`、`warning`、`error` | 对应的真实状态，配合文字或有意义的图标 |

应用视图不得新增原始 hex、`rgb`、`rgba` 或 `hsla` 调色值。
缺少重复使用的颜色角色时，在主题层增加语义角色。语法高亮、图片和颜色数据
沿用其数据所有者，不强制映射为界面色。

Quiet 通过浅深两套不透明底色与细分隔线表达层级，不新增毛玻璃、装饰渐变或投影；
modal scrim 可透明。Dock 关闭按钮可在 hover / 键盘聚焦时使用局部标题渐隐遮罩：
短前缘从透明过渡到 raised 实底，`×` 下方完全遮住文字，不改变标签宽度、省略方式
或关闭命中区；这不是透明表面或背景模糊。Kit 0.7 无公开换肤 seam 的内部阴影/动画例外见
[样式指南](docs/spec/ui/ui-style-system.md#kit-07-boundaries)，不为消除它们 patch 依赖。
保留原有八个持久化 preset 的身份、primary 与 seed；不持久化 preview 的临时自定义
accent。状态色独立于强调色。普通元信息保持普通文字，Badge 只用于有扫描价值的
短状态、数量或分类；Alert 只用于需要当前任务注意的异常信息。

## 4. 间距、圆角、文字与尺寸

以下是当前实现的参考刻度，实际取值与别名以
[主题源码](crates/ui-theme/src/lib.rs)为准。页面通过 token 引用，不复制表中数值。

| 系统 | 当前刻度或角色 | 使用规则 |
| --- | --- | --- |
| 间距 | `XS` 4、`SM` 8、`MD` 12、`LG` 16、`XL` 24、`XXL` 32 | 分别表达控件内部、相关控件、内容组、面板内边距、章节、主要区域之间的关系 |
| 控件圆角 | `BADGE` 4、`ROW` / `CONTROL` 6、`INPUT` / `MESSAGE` 10 | 按职责选择；`FULL` 仅用于有意设计的圆形或胶囊 |
| 容器圆角 | `WINDOW` / `DIALOG` 12、`SEGMENTED_CONTAINER` 8 / `SEGMENTED_ITEM` 5 | 嵌套内外圆角随间距递减；legacy `PANEL` / `APPEARANCE_PANEL` 保留 8，`OVERLAY` 随 `CONTROL`，`MAJOR_SURFACE` 随 `WINDOW` |
| 辅助标签 | `LABEL_SMALL` 11/16、`LABEL_MEDIUM` 12/16 | 次要标签和紧凑界面文字 |
| 字段名称 | `FIELD_LABEL` 13/16 | 设置表单字段名称 |
| 正文 | `BODY_SMALL` 12/18、`BODY_MEDIUM` 14/20 | 辅助正文与主要阅读内容 |
| 标题 | `TITLE_SMALL` 14/20、`TITLE_MEDIUM` 16/24 | 局部标题和章节标题 |
| 公共尺寸 | `VALUE_CONTROL_HEIGHT`、`PANE_HEADER_HEIGHT` 及其他 `sizing` 角色 | 按职责引用，不能仅因当前同为 40 而相互替代 |
| 图标 | 24 单位网格、1.65 描边、圆角端点与连接 | 全产品一套轮廓图标族；图形取自 preview 与 Lucide 两套现成绘制，不手工近似；Kit 仍拥有图标名称与行为，Files 树保留 Atom Material 文件类型图标 |

表内尺寸单位为当前逻辑像素，文字格式为字号/行高。字重独立设置。
新文字同时选择字号与行高；迁移已有样式时，不应顺便改变原来继承的行高。
界面文字使用已解析的 UI 字体，代码、路径、快捷键和需要对齐的数据使用
合适的等宽字体。

当前产品 token 含固定 `Pixels`。新增布局优先使用 rem helpers 和控件语义尺寸；
不要将修改字号当作完成整体缩放，也不要在局部迁移中批量转换所有旧几何。
产品缩放调整必须一起验证控件、图标、间距、面板最小尺寸和缓存测量。
物理边界、平台 inset、运行时测量和栅格尺寸等固定像素例外应说明原因。

嵌套表面应形成连续的圆角层级。绘制边界的子元素自身也必须遵守该圆角；
GPUI 中圆角父级不自动裁切子背景。裁切方案不得隐藏键盘焦点。

## 5. 组件约定

高频控件的统一构造要求在 `octarium-component` 于 2026-11-09 删除后失效；
现行入口是 NSH adapter（[`nsh/ui/shell/style.rs`](apps/octarium-client/src/nsh/ui/shell/style.rs)）。
下面按**语义角色**约定表现，不再绑定具体构造函数。

| 角色 | 统一表现 | 调用方保留 |
| --- | --- | --- |
| button / content button | 基础按钮与内容型按钮的圆角、原生行为 | 有明确用途的语义组合、状态和命令 |
| action / quiet action | 资源与列表工具栏的标准小号操作，分别 default 与 ghost | icon/label、可用状态和回调；密集上下文可显式选 xsmall |
| icon action | 紧凑 ghost 图标按钮、当前语言的 tooltip 与可访问名称 | 稳定 ID、图标、禁用/选中状态与回调 |
| compact outline | 紧凑 outline 按钮 | 标签、状态和命令 |
| selection tile | 模式预览和色板选择面的中性表面、状态边框与选中语义 | 内容、预览尺寸、标签和偏好提交 |
| input / textarea | Quiet 字段圆角；单行框不叠加垂直 frame padding，由编辑器居中并保留完整字形高度 | 输入实体、草稿、校验、readonly/禁用和专用透明布局 |
| overlay | Tooltip、HoverCard、Popover 的统一浮层边界与主题表面 | 内容、触发器、展开状态、焦点与关闭 |
| menu | 有界、可滚动的弹层菜单，保留锚点与展开回调 | 菜单项、快捷键、命令可用性 |
| select / value select | 公共外框、内边距、圆角和语义颜色；设置选择器无外环但保留聚焦/展开边框 | 保留的选择状态、选项、当前值、父级宽度和响应式摆放 |
| pane tabs | Dock 标签与标签条的密度、拖放和工具栏契约 | 标签身份、选择、滚动和面板行为 |
| dialog | 弹窗表面和确认内容布局 | 模态状态、回调、焦点、关闭与结果处理 |

新界面使用标准角色配方与标准 `icon` / `label`，不在页面里再套一层通用
outline/filled helper 重新固定高度、字体、颜色和图文间距。局部覆盖必须表达
明确用途，例如搜索字段、无填充的会话输入区或专用 Dock 控件。
菜单外观与按钮内置 tooltip 沿用同一活动主题；不通过复制内部实现补齐未开放的换肤能力。

- 应用内命令用 Button；外部 URL 和邮件地址用 Link；内部导航用对应原生控件。
- primary 只用于决策区域的默认提交，不因按钮唯一、频繁使用或位置突出而使用。
- 普通操作采用 default、outline 或 ghost。图标按钮必须有可访问名称；
  新控件只在含义、范围或快捷键需要解释时增加 tooltip。
- 不用可点击 `div` 重做已有菜单、选择器或按钮的焦点与键盘机制。
- Composer 的 Model/Thinking 保持其专用菜单；主题色块、分段选择和操作菜单不统一改为 Select。

### 实现方式与性能

短小、纯表现的配方优先用普通 Rust 函数与 `#[inline]`，保持类型检查和标准
builder API。状态同步、异步操作和整页渲染不默认使用 `inline(always)`。
循环渲染应复用原所有者已经解析的主题快照，避免为样式包装新增状态或缓存。

宏用于需要编译期声明展开的重复语法；不能仅因希望更快就把控件树改写成宏。
新增样式宏时应同步更新统计口径，区分宏定义与调用。
`#[inline]` 和宏都不能替代 release 模式的性能测量；未被生产使用的配方
不应被描述为已经统一。

## 6. 布局与阅读层级

保持稳定的桌面工作区：主内容获得剩余空间，导航和辅助面板按任务分配宽度。
主要区域要有可用的最小尺寸、默认尺寸和剩余空间策略。缩窄窗口时优先保持
主要任务；收起辅助内容后仍应保留其操作路径。

- 同级标题、工具栏、内容和底部区域共享对齐边界；重复行使用稳定的图标、
  文字、状态和操作列。缺少可选内容时，不让同行标签随之漂移。
- 可收缩的 flex 区域按需设置 `min_w_0()` / `min_h_0()`。
  承载整高列的横向容器应明确拉伸策略。
- 一个滚动区域由一个所有者管理，滚动条靠所属区域边缘，内容 inset 放在内部。
- 相邻区域的分隔线由单一边界所有者绘制。
- 选中项通过自身背景、文字或字重表达，不增加单侧强调条。
- 会话正文保持阅读优先：助手正文与普通信息外层不加装饰卡片，用户消息沿用
  现有气泡，展开的代码、JSON 和终端载荷沿用各自的局部表面。
- 会话与输入框的公共宽度、外边距和文字 inset 使用已有 `sizing` 与布局所有者，
  不在单条消息或输入控件上另设一套阅读边界。

## 7. 交互状态与文案

每个交互控件都要明确静止、悬停、按下、聚焦、选中、禁用、加载和失败的表现。
hover 不能承担唯一的选择提示，禁用控件不能继续显示可操作的反馈。
展开的菜单或选择器应让触发器持续显示当前展开关系。

键盘路径与视觉任务顺序一致。重要命令复用同一 Action 或所有者方法。
Escape 关闭最上层可关闭表面，焦点回到触发器或下一个合理目标。
重要操作不能只在 hover 时出现。

加载表现必须对应真实等待，防止重复提交并保留输入。错误说明发生了什么及
可行的恢复方式。动画只解释实际变化，保持短促，并尊重减少动态效果的偏好。

界面文案使用稳定的对象与动词。导航用对象名，按钮用结果动词，状态用简短描述。
中文与英文分别按自然界面语言书写，保留明确的术语与操作范围。
确认删除时写明对象，例如“删除「Roadmap」？”，操作为“取消”和“删除”。
需要额外输入、选择或打开独立决策表面的命令使用 `…`；立即执行的命令不加省略号。

## 8. 修改与验收

修改前先确认主任务、状态所有者、组件选择、键盘路径、布局所有者和样式入口。
新增共享角色或组件需要真实使用场景，不为了整理目录而建立通用包装层。

完成时逐项检查：

- [ ] 主任务、主要结果和下一步清晰；控件名称、范围、状态与结果一致。
- [ ] 颜色、圆角、文字与间距来自已有语义角色；固定值例外有明确理由。
- [ ] 相同职责共用入口，独立职责保留各自契约；同级对齐和间距来自共同所有者。
- [ ] 标准控件保留键盘、焦点、禁用、选中和关闭行为；稳定 ID 与回调所有者不变。
- [ ] 空、加载、失败和不可操作状态可理解；状态不只依赖颜色。
- [ ] 检查浅色/深色、窄/宽窗口、长文案、中英文、较大文字和面板调整。
- [ ] 按 [README](README.md)完成相关包的格式、编译、Clippy 和必要测试；
  共享组件变化覆盖实际使用方，不增加只重复常量值的测试。
- [ ] 运行 Design Guides 的可访问性与设计评审清单，使用真实内容完成实际任务。
- [ ] 区分虚拟窗口行为/几何证据与原生窗口外观、系统可访问性、显示缩放证据；
  未验证的项目明确记录，不将编译通过视为视觉验收。

更细的实现边界见 [UI module guidelines](docs/spec/ui/ui-module-guidelines.md)；
取值、布局与控件契约见 [Modern visual](docs/spec/ui/ui-style-system.md)、
[Modern layout](docs/spec/ui/ui-layout-contract.md) 与
[Modern controls](docs/spec/ui/ui-controls-contract.md)。已退役的 GPUI 控件契约在
[archive](.archive/gpui-widget-kit/archive-note.md)。
[Quiet preview](docs/previews/README.md) 保留为旧 GPUI 样式工作的只读参考；
该工作的首波范围与字体 fallback、rem、zoom 约束不因 NSH 迁移被改写。
当前 NSH 视觉样式优先遵循本文开头链接的 Modern preview；Modern 规范约束实现映射和
响应式范围，浏览器预览不等同于原生实现或验收。
历史验收只适用于原范围；当前源码、有效契约和本次验证证据决定实际结论。
