# Modern 重构批次的目标界面层级

状态：**历史**批次规格。当前布局以 [Modern 规则](../design.md)、[UI 布局契约](../../../spec/ui/ui-layout-contract.md)
和 [当前状态](../current-status.md) 为入口。下文“唯一规格”仅指当时批次：固定双窗格、文件／终端位于第一窗格、
会话不可关闭和观测计数页脚等限制已被后续要求覆盖，不能用于回退当前 BSP、真实关闭与保留宿主。

本文是重构波次（`r-*` 计划）的唯一层级规格，取自 `docs/previews/modern.html`（DOM：第 806–1027 行；
外壳 CSS：第 125–370 行；场景与设置：第 371–460 行及之后）与
`docs/previews/modern-components.md`（C 编号）。**层级、几何与断点以本文为准**；细节样式以预览 CSS 为准。
规则：功能跟随现有实现，样式与结构跟随预览；预览专有项不进入产品（见 §5）。

2026-11-12 用户追加范围：本轮实现真实双会话窗格、左右侧栏拖拽缩放，并修正右侧工具面板的位置与层级；
这取代早期“本轮单 Pane”的限制。双窗格保留各自选择与 composer，连接和轮询仍只有一份；
窄窗只隐藏非活动窗格，不重建原生输入。文件编辑器和终端仍各有一个规范宿主，位于第一窗格。
工具头的主分段为文件／子代理，已有 Git 能力移至选项菜单。用户文案表达动作、结果和下一步，
不向普通用户暴露 daemon、observation、custody 等内部概念。

## 1. 目标树（默认工作区视图）

预览根字号 15px；下文 pt = 预览 px（1rem = 15pt）。

```
App（p_safe_area、material）                                        .application（grid：nav | card | inspector）
├─ Titlebar  41pt，透明，整行 window_drag                          C01/C02 header.titlebar（三列：nav 宽 | 1fr | auto）
│  ├─ Brand：交通灯占位 + 字标 "octarium"，宽度 = 导航宽            .brand（.traffic-lights 由原生提供）
│  ├─ Breadcrumb：toggle-nav 图标 · 项目(弱) / 工作区(强)           .breadcrumb（#toggle-nav 在面包屑内）
│  │              设置态：改为设置分类标题                           .settings-title
│  └─ TitleActions：[窄窗 switch-pane] [主题切换] [toggle-inspector] .title-actions
├─ Sidebar（工作区导航，与外壳同色，无卡片）                        C04 aside.sidebar#sidebar
│  ├─ SidebarHeading 38pt："工作空间"（.7rem、600、字距、quiet）     .sidebar-heading（+ 添加项目图标）
│  ├─ ProjectList（滚动）                                           nav.project-list
│  │  └─ ProjectGroup：ProjectHeading（文件夹图标 + 名称 + 折叠箭头）C05 section.project-group / .project-heading
│  │     └─ WorkspaceRow（分支图标 + 名称 + 运行状态点）              C06 .workspace（选中：hover 底 + 2pt 强调竖条 + 550）
│  └─ SidebarFooter：设置入口（+ 快捷键提示，仅已绑定时）             .sidebar-footer / .settings-button
├─ SettingsSidebar（仅设置态，替换 Sidebar）                         C42–C44 aside#settings-sidebar
│  ├─ 标题"设置"、设置搜索、分组导航（界面：外观/字体/代码高亮；语言）
│  └─ Footer："返回工作区"
└─ WorkspaceCard（只做布局：6pt padding + 6pt gap，无底色）          C07 .workspace-card（grid：1fr | inspector）
   ├─ WorkspaceArea（6pt gap）                                       C08 main.workspace-area
   │  └─ Pane 卡片 × 1–2（保留各自会话输入；surface 底、1pt line 边、12pt 圆角）             section.conversation-pane（grid：38pt | 1fr | auto）
   │     ├─ PaneHeader 38pt 透明                                      C12 header.pane-header（左内边距 = pane-inset）
   │     │  ├─ Tabs：会话标签 / 文件标签 / 终端标签                   .tabs > .tab（6pt 圆角；选中 raised + 550；
   │     │  │         （状态点 C13；文件、终端标签带图标与关闭 .tab-close）  未选中只有 quiet 文字）
   │     │  ├─ NewTab "+"：新建会话                                    .new-tab
   │     │  └─ PaneOptions "⋯"：真实的面板动作菜单（见 §4）             .pane-options
   │     └─ PaneBody：按选中标签
   │        ├─ 会话：Transcript（滚动）> Messages（≤52rem 居中）       C14 .transcript > .messages
   │        │        ComposerWrap（≤52rem 居中）：Queue、Composer、提示行   C21–C26 .composer-wrap
   │        ├─ 文件：FileMode 条（源文件/预览 + 状态）、源码/预览、页脚   C35–C37 scene-files 的 .file-mode/.file-source/.file-footer
   │        └─ 终端：终端叶子
   ├─ Inspector 卡片（surface、1pt 边、12pt 圆角）                    C09 aside.inspector
   │  ├─ InspectorHeader 38pt：Segmented（文件 / 子代理）+ 选项菜单（Git）       C10 .inspector-header > .segmented
   │  ├─ InspectorToolbar（按段：选择器无边框、⋯）                     .inspector-toolbar
   │  └─ InspectorBody（滚动；空状态 C11）                              .inspector-body
   └─ SettingsPage 卡片（仅设置态，替换 WorkspaceArea + Inspector）    C45–C52 main.settings-page > .settings-content（48rem）
```

## 2. 几何（与预览一致）

| 项 | 值 | 预览来源 |
| --- | --- | --- |
| 标题栏 | 41pt（≤560：48pt） | `--header-height: 2.75rem` |
| 面板头／侧栏标题／检查器头 | 38pt | `--tab-height: 2.5rem` |
| 卡片间隙与外边 | 6pt | `--card-gap: .4rem` |
| 卡片圆角 | 12pt；标签 6pt；小控件 ≈6pt | `--r-large`、`.tab`、`--r-small` |
| 导航宽 | clamp(180, 12.7vw, 262)；≤1250：195 | `--nav-width` |
| 检查器宽 | clamp(210, 16.4vw, 315)；≤1250：225 | `--inspector-width` |
| pane-inset | clamp(15, 1.5vw, 28)；≤1250：15 | `--pane-inset` |
| 阅读宽度 | 780pt（52rem），Messages 顶 22pt | `--reading-width`、`.messages` |
| 正文 | 15pt / 1.85 | `.messages` |
| 用户气泡 | 最大 84%，12pt 圆角，message 底 + 1pt 内嵌细线 | `.user-message` |
| 输入框 | 13.5pt 圆角，1pt 边，文本区 66pt，工具行透明 | `.composer`、`textarea` |
| 发送／停止 | 30pt 圆形；发送主色，停止只在运行时出现 | `.send-button`、`.stop-button` |
| 标签 | 内边距 5×10pt，13pt 字，最大宽 270pt，状态点 5pt | `.tab` |
| 侧栏行 | 最小高 34.5pt；工作区行左缩进 23pt；状态点 6pt | `.project-heading`、`.workspace` |

## 3. 断点（替换现有 600/900/1200 方案）

| 可用宽度 | 结构 |
| --- | --- |
| > 1250 | 导航 + 工作区卡片（Pane + Inspector）；宽度按 clamp |
| ≤ 1250 | 导航 195、检查器 225、pane-inset 15；输入区隐藏上下文指示 |
| ≤ 1080 | Inspector 不占列：toggle-inspector 打开**覆盖卡片**（工作区卡片内右侧，285pt，inset 实底，1pt input-line 边） |
| ≤ 800 | WorkspaceArea 单列（多 Pane 时显示 switch-pane） |
| ≤ 560 | 标题栏 48pt；侧栏不占列：toggle-nav 打开**覆盖侧栏**（左侧，255pt，inset 实底）；面包屑只显示工作区；卡片去边框与圆角、间隙 0 |

窄窗不再使用 Workspaces → Sessions → Conversation 的分页导航：始终是同一棵树，侧栏与检查器变为覆盖层。

## 4. 现状 → 目标映射与决定

| 现状 | 目标 | 决定 |
| --- | --- | --- |
| 独立的会话列表 Pane（`ui/sessions/list.rs`） | 删除；会话即 PaneHeader 的标签 | 标签 = 选中工作区的全部会话（模型顺序）；会话标签不可关闭（关闭会话不是已有能力）。空工作区：Pane 显示空状态 + "创建会话" |
| 会话标签条（第 1 波 `tabs.rs`） | 并入 PaneHeader | 保留其选中／新建逻辑，去掉"打开集合" |
| `Page::{Workspaces, Sessions, Conversation, Editor}` 分页 | 删除分页；`PaneItem::{Session(key), File(path), Terminal}` 标签模型 | 窄窗用覆盖层，不用分页 |
| 标题栏的"会话／编辑器"页面按钮 | 删除 | 文件从检查器 Files 段打开为文件标签；终端从 PaneOptions 打开 |
| Editor 页（文件树 + 编辑器） | 文件树在 Inspector Files 段；编辑器是文件标签的 PaneBody | 保持可编辑（产品能力），文件模式条显示保存状态而非"只读" |
| 终端页（第 1 波 terminal_page） | 终端标签的 PaneBody | PaneOptions 菜单"新建终端"（真实 launch） |
| 设置面板 | 设置态：SettingsSidebar 替换 Sidebar，SettingsPage 替换卡片内容，标题栏显示分类标题、隐藏 toggle-inspector | 工作区子树保持挂载、只隐藏 |
| 侧栏底部状态 + 重连 | 保留（连接状态是必要信息），作为设置入口上方的一行安静文字 | 预览没有，但产品契约要求 |
| Inspector 段 Files / Subagents / Git | 文件／子代理主分段，Git 位于选项菜单 | 保留已有只读 Git，不占用主分段位置 |
| 双会话并排（预览默认两个 Pane） | 用户显式打开第二个保留窗格 | 各自选择与输入，窗口变窄时切换可见窗格，不重建原生宿主；相同会话聚焦已有窗格 |
| 两侧栏宽度 | 可拖拽边缘调整；窗口变窄只投影可用宽度 | 使用 NSH 公开拖拽组件；保持主内容最小宽度，输入法标记期间禁止改变布局 |

PaneOptions "⋯" 只放真实动作：新建终端、关闭当前文件／终端标签、关闭其他文件标签。

## 5. 不进入产品的预览项

场景选择器（`#scene-picker`、场景目录 C32）、材质按钮与材质对话框、工作区平铺切换、
侧栏"搜索会话"（产品没有会话搜索）、工作状态胶囊里的构造耗时、附件示意图、建议卡、
预览专有设置项（界面字号、减少动态效果、阅读行距、快捷键页）。主题切换按钮只在设置提供
真实的切换 API 时出现。
