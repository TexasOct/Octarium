# 现代工作区预览 · 组件与样式清单

本文只盘点 [`modern.html`](modern.html)。它是 README 中单独列出的 **Modern 方向材质提案**：
`docs/previews/README.md` 的正式 Quiet 入口仍是 `index.html`。本文把预览拆成可复用组件，
逐项标注预览契约、生产实现位置和两者差异；浏览器通过不代表原生 GPUI 验收。

- 预览：单文件，内联 CSS / JS / SVG，无构建、无外部请求。
- Git 相关条目对应另一 worktree `octarium-ui-git-files-ui`（分支 `feat/git-files-ui`）；
  本 checkout 的生产源码尚未合入这些文件，其余条目仍对应当前 `main`。
- 生产依据：`crates/ui/ui-theme`、`ui-component`、`ui-composer`、`ui-sessions`、
  `ui-shell`、`ui-files`、`ui-subagents`、`ui-settings` 及其 README 与
  [UI 模块约定](../spec/ui/ui-module-guidelines.md)。
- 状态标记：**✅ 对齐**＝语义和几何接近；**◐ 差异**＝同一角色但参数或结构
  有意不同；**○ 预览专有**＝生产中不存在，仅用于设计探索。

采纳边界：[NSH 界面迁移与 Modern 响应式设计](../plans/11-06-nsh-ui-migration/README.md)；
逐项复用见 [C01–C70 矩阵](../plans/11-06-nsh-ui-migration/design/component-reuse.md)，
手机／平板布局见[响应式规范](../plans/11-06-nsh-ui-migration/design.md)。这些均为提案，不代表预览或原生已验收。
规定**功能跟随现有实现，样式以本预览为主要参考**。预览新增的工作区平铺、
场景 Dock、工作状态行不自动成为产品行为；Git 为未注册样式组件。

## Modern 材质迭代 · 2026-11-04

- 保留 Octarium 的工作区、双会话、标签、草稿、队列和辅助面板，不复制 Modern 的终端内容或品牌。
- 采用中性石墨深色与暖纸浅色：深色是石墨黑配蓝色强调，浅色是暖白纸面（`#fcfbf7`）配深蓝强调；41px 窗口栏、38px 面板头（15px 默认字号）。窗口 1px 细边框与大圆角；内容区以 6px 间隙与 1px 细边拆成独立面板卡片：会话分栏、辅助面板、场景页与设置页各自 12px 圆角、各自铺阅读底色。
- 面板头与场景页头不铺底色，标签直接浮在面板卡片上：未选中标签只有文字，选中标签用 `--raised` 浅底与 6px 圆角；搜索、选择器、次级按钮等外壳控件默认无填充，悬停才浮出浅底，强调色只用于运行状态点、选中工作区的 2px 内嵌竖条与外框聚焦环。
- 阅读区按编辑排版处理：15px／1.85 正文，二级标题 16px／600 并带 3px 强调色竖标，行内代码是 4px 圆角浅底小胶囊，链接带强调色下划线，引用左侧 2px 强调线；用户气泡加 1px 内嵌细线，运行状态是带细边的胶囊。
- 按 [GPUI 历史能力调研](../plans/11-06-nsh-ui-migration/research/gpui-material-feasibility.md) 收敛为三档整窗背景：`?material=opaque|transparent|blurred`；默认 `blurred`，旧 `glass` 链接兼容为 `blurred`。透明保留背景细节，背景模糊柔化整窗后方；不模拟逐面板模糊、模糊半径或 Liquid Glass 折射。
- 单层外壳染色不透明度默认 72%，可调 50–95%，不设置父级文字透明度。工作区内容底色固定 92%／浅色 94%，由容器统一绘制；会话、场景、设置与右侧辅助内容不重复铺底。输入框与弹层使用实底，面板头保持透明；窄窗口覆盖式辅助面板也使用实底，避免内容穿透。
- 背景为 `assets/modern-landscape.svg` 的本地静态绘图。`backdrop-filter` 仅在背景模糊模式作用于窗口容器；原生强度由系统决定，浏览器数值不作为原生承诺。
- 通过 `data-material` 与 `data-effective-material` 分离所选材质和有效背景。「减少透明效果」仅模拟不透明降级，不读取系统设置；浏览器不支持模糊时也降级为不透明。降级不丢失所选模式和强度。
- **预览专有例外**：没有改动生产 `DESIGN.md`，没有接入系统壁纸、原生透明窗口或 Vibrancy。材质同步 URL，强度与降级选项不持久化。
- 页面级状态由 `setMaterial()` / `setMaterialOpacity()` 与 `updateMaterial()` 同步；不重建会话，不改变草稿与阅读位置。顶部入口打开实底材质对话框，其选择器、滑块和降级控件与设置 → 外观共享状态，支持键盘与 Escape 回焦。

## 0. 映射基线（历史生产校对，非本轮重新验收）

- 生产基线：`main` 为 `3cdeb61`；Git 适配在独立 worktree
  `/Users/texas/Workspace/octarium-ui-git-files-ui`，分支 `feat/git-files-ui`，
  HEAD `4dea515`。
- 路径存在性：本表 40 条生产路径中 37 条在当前 checkout，3 条属于 Git
  worktree（`ui-files/src/git.rs`、`ui-files/src/git/`、`ui-files/src/git/context.rs`）。
- **Git 当前不接入**：worktree 尚未合入；本预览只保留 Git 的 CSS 与隐藏结构
  （`#git-panel[data-style-kit="git"]`、`template#scene-commit`），不注册抽屉标签、
  场景目录、标题栏上下文、文件状态色或 URL 路由。
- 结构归属：

| 预览区域 | 生产归属 |
| --- | --- |
| 外壳、导航、抽屉入口 | `ui-shell/src/view.rs`；App 导航与创建页 |
| Dock 标签与会话面板 | `ui-component/src/pane_tabs.rs`；`ui-sessions/src/panel/dock.rs` |
| 输入、队列、补全 | `ui-composer`；`ui-sessions/src/panel/{composer,queue,completion}.rs` |
| 选择器、弹层 | `ui-component/src/{picker,overlay}.rs` |
| 文件树与编辑视图 | `ui-files/src/{navigator,editor}.rs` |
| Git 状态、历史、上下文、Diff | worktree `ui-files/src/git*`；**未注册样式组件**，无预览入口 |
| 子代理列表与会话 | `ui-subagents` |
| 设置 | `ui-settings` ＋ `domain/settings` |
| `scene-*` 场景页 | 预览专有；生产没有对应路由或 Dock 页面 |

- 校对结论：工作区平铺列表、场景 Dock、工作状态行是预览新增的交互/构图；
  生产仍是项目分组的导航、会话/文件/Agent 的真实 Dock 页面与标签状态。Git 样式
  保留但未注册。相应条目已标为 ◐ 或 ○，不把预览能力算作已实现功能。

### Git 注册清单（当前全部关闭）

- 抽屉第三段 `#git-tab`
- 场景目录的 `git-status`、`git-log`、`commit`
- 标题栏分支/Worktree 上下文
- 文件树的 `data-git` 状态色
- `?scene=commit`、`?scene=git-status` 等 URL 入口
- Git 交互检查（暂存、历史、Diff、上下文）

worktree 合入后再逐项恢复；在此之前只保留 C59–C70 的样式与隐藏结构。

## 1. 分层与共享原语

预览 CSS 按四层组织，新增组件必须落在正确层，不能把场景样式塞进原语：

| 层 | 内容 | 约束 |
| --- | --- | --- |
| Token | `:root` / `[data-theme="light"]` 的颜色、间距、圆角、字号、阴影 | 只在此处出现原始色值；组件只用语义变量 |
| Shell | `.application`、`.titlebar`、`.sidebar`、`.workspace-card`、`.inspector` | 外壳统一材质；窗口 1px 细边与大圆角；`.workspace-card` 只负责 6px 间隙与布局，阅读底色由各面板卡片拥有；仅模拟窗口有阴影 |
| Primitive | `.icon-button`、`.label-button`、`.primary-action`、`select`、`.quiet-select`、`.segmented`、`.dialog`、`.toast` | 状态齐全，尺寸固定，不绑定业务 |
| Component | 会话、活动链、输入区、选择器、文件、子代理、设置 | 组合原语，只表达一个对象 |
| Scene | `.scene-*`、`.task-*`、`.result-line`、`.error-note` | 仅用于场景演示，不进入产品组件 |

### Token 对照

| Token | 预览浅色 | 预览深色 | 生产对应 | 状态 |
| --- | --- | --- | --- | --- |
| `--shell`（不透明） | `#eeefea` | `#1b1d1c` | `cx.theme().background` / `sidebar` | ◐ 暖中性石墨色；通透模式覆盖为 alpha 材质 |
| `--surface`（不透明） | `#fbfcf8` | `#121413` | `surface` / `surface_container_low` | ◐ 通透阅读面保持高不透明度 |
| `--chrome`（不透明） | `#fafafa` | `#1e211f` | `surface_container_high` | ◐ 面板头保持实底，独立于可调外壳 |
| `--inset` | `#f2f2f7` | `#272b28` | `surface_container` | ✅ 实底控件与弹层 |
| `--accent` | `#0066cc` | `#9bbfe0` | `primary`（来自主题 preset） | ◐ 深色低饱和蓝；保留 Octarium 强调色语言 |
| `--success` / `--warning` / `--danger` | `#226a34` / `#8a5a00` / `#b93830` | `#9bc79d` / `#e0b25a` / `#ff9993` | `success` / `warning` / `error` | ◐ 只用于状态；旧版不透明对比度证据不覆盖新材质 |
| `--line` / `--soft-line` / `--input-line` | 三档灰 | 三档灰 | `outline_variant` / `outline` / `input` | ◐ 预览多一档细分 |
| 圆角 `--r-small/medium/large` | 5 / 7.5 / 10px | 同左 | `shape`：4 / 6 / 8 / 10 / 12 | ◐ 默认 15px 字号下更紧凑 |
| 阅读宽度 `--reading-width` | 52rem | 同左 | `SESSION_CONTENT_MAX_WIDTH = 760px` | ◐ 预览更宽 |
| 材质 / 抬升 | 整窗不透明／透明／背景模糊、窗口柔影 | 同左 | 生产不透明、禁止新增阴影（`DESIGN.md`） | ○ 浏览器模拟三档与降级，非已实现原生设置 |

生产 token 位置：`crates/ui/ui-theme/src/lib.rs`（`sizing`、`shape`、`typography`）；
颜色规则见 `DESIGN.md`「No raw hex / no new shadow」。

## 2. 组件清单

### 2.1 外壳与导航

| 编号 | 组件 | 预览选择器 | 预览契约 | 生产对应 | 状态 |
| --- | --- | --- | --- | --- | --- |
| C01 | 窗口标题栏 | `.titlebar`、`.brand`、`.wordmark`、`.traffic-lights` | 41px 高，继承外壳材质，无分隔线、无边框；品牌区与导航同宽 | `crates/ui-shell/src/view.rs` `conversation-chrome`、`window-brand-allocation` | ◐ 原生灯组与拖拽区由系统提供 |
| C02 | 面包屑与标题动作 | `.breadcrumb`、`.title-actions`、`.preview-label`、`.settings-title`、`.material-toggle`、`#material-dialog` | 项目／工作区弱化；设置态显示分类标题；材质按钮打开实底对话框，三档材质、外壳强度与降级控件同步外观设置；新建页隐藏工作区上下文；Git 未注册 | 同上；标题栏点击不改名；原生材质入口未实现 | ◐ 材质控制为预览专有 |
| C03 | 导航按钮 | `.icon-button` | 32px 方形，悬停填充，焦点 2px 外环 | `ui-component/src/controls.rs` `icon_action` | ✅ |
| C04 | 工作区侧栏 | `.sidebar`、`.sidebar-heading`、`#workspace-view-toggle`、`.project-list`、`#workspace-flat`、`.sidebar-footer` | 与外壳同色；搜索行、底部设置；默认按项目分组，可切为无分组工作区列表；新建工作区页不保留导航选中行 | `ui-shell` 导航列；`⌘K` 搜索 | ◐ 分组与搜索为生产；平铺切换为预览新增 |
| C05 | 项目组 | `.project-group`、`.project-heading`、`.disclosure` | 40px 行高，折叠箭头旋转 | `ui-shell` 项目展开 | ◐ 预览省略项目图标框 |
| C06 | 工作区行 | `.workspace`、`.status-dot`、`.workspace-text`、`.project-badge` | 选中＝正文色、字重 600、悬停浅底与 2px 强调色内嵌竖条；状态点 6px，运行中标签页的状态点呼吸；平铺视图为双行：工作区名在上、所属项目在下（长名省略并保留完整 tooltip） | `ui-sessions/src/panel/activity.rs` `tab_status` | ◐ 状态点未分阶段；平铺双行为预览新增 |
| C07 | 工作区容器 | `.workspace-card` | 只负责 6px 间隙与两列布局，无底色、边框与圆角；会话、场景、设置与辅助面板各自成卡片；窄窗口收为单列 | `ui-shell/README.md` 连续表面 | ◐ 卡片式容器，材质为预览提案 |
| C08 | 分栏 | `.workspace-area`、`.conversation-pane` | 6px 间隙、双栏等宽；每栏是 1px 细边、12px 圆角的独立卡片并自铺阅读底色；单栏时隐藏另一卡片 | Dock 组与 `pane_tabs.rs` | ◐ 分栏保持独立状态，卡片为预览提案 |
| C09 | 辅助内容区 | `.inspector`、`.inspector-header`、`.inspector-toolbar` | 与右侧分栏相隔 6px，是 1px 细边、12px 圆角的独立卡片并自铺阅读底色；面板头透明，工具行的选择器无边框、悬停才出浅底；窄窗口覆盖态为浮起的实底卡片；当前为文件 / 子代理两段；关闭由标题栏入口与 Esc 承担；新建页隐藏；Git 未注册 | `ui-shell/src/view.rs` `render_drawer_menu`；worktree 增加 `DrawerPane::Git` | ◐ 预览未注册 Git |
| C10 | 分段控件 | `.segmented` | 8px 容器、5px 选项，选项选中用 `--raised` | `ui-component/src/controls.rs` `segmented_choice` | ✅ |
| C11 | 空状态 | `.empty-state` | 图标＋标题＋两行说明，居中 | `ui-subagents/src/empty.rs` | ✅ |

### 2.2 会话与消息

| 编号 | 组件 | 预览选择器 | 预览契约 | 生产对应 | 状态 |
| --- | --- | --- | --- | --- | --- |
| C12 | 面板头与标签 | `.pane-header`、`.tabs`、`.tab`、`.tab-name`、`.new-tab`、`.pane-options` | 38px、无底色；标签 6px 圆角，未选中只有文字，选中用 `--raised`；标签起点与阅读列对齐 | `ui-component/src/pane_tabs.rs` `pane_band`/`pane_header`/`pane_tab`（40px 带、24px 标签、5px 圆角） | ◐ 密度接近，材质和圆角不同 |
| C13 | 标签状态 | `.tab .status-dot`、`data-running` | 运行中强调色，静止时灰色 | `tab_status`：7px 圆点、按阶段变色、1400ms 呼吸 | ◐ 预览只有两种状态且无脉冲 |
| C14 | 阅读列 | `.transcript`、`.messages`、`--reading-width` | 居中、52rem 上限、28px 顶部内边距、横向 1–1.7rem；15px／1.85 正文，标题带强调色竖标 | `ui-theme` `session_content_box()`（760px） | ◐ 宽度差异 |
| C15 | 用户消息 | `.user-message` | 右对齐气泡，最大 84%，12px 圆角，暖沙／石墨实底＋1px 内嵌细线 | `ui-message` 用户结果体；会话输入区 | ✅ 语义一致 |
| C16 | 附件与示意图 | `.attachment-message`、`.window-study`、`.attachment-caption` | 仅名称与构造示意图，不读取文件 | 会话图片附件；预览构造 | ○ 示意图为场景专用 |
| C17 | 活动折叠组 | `.activity`、`summary`、`.activity-count`、`.activity-mark`、`.activity-glyph` | 透明收起行，悬停／展开只变文字色；组首图标列固定 15px：收起时是列表图标，悬停换成右箭头，展开换成下箭头，三者叠放只切透明度；行悬停浮出 6px 圆角浅底；计数右对齐 | `ui-message` 投影分组；预览 README 的 36px 收起行 | ◐ 图标三态为预览提案 |
| C18 | 工具行 | `.tool-list`、`.tool-row`、`.verb`、`.target`、`.time`、`.detail-note` | 无卡片与分隔线：31px 行、命令用等宽字体、耗时右对齐；行悬停浮出 7px 圆角浅底；思考行回退 UI 字体并弱化；说明行退为静音小字；代码块 8px 圆角、1px 细边 | `ui-message` 信息行（状态在行首） | ◐ 预览缺输入／输出二级展开 |
| C19 | 工作状态 | `.working`、`.spinner`、`.working-label` | 运行中＝细边胶囊里的 spinner＋耗时，标签仅读屏；停止后＝方形＋“已停止”＋耗时 | 标签状态与流式状态；生产无同款行 | ○ 预览专有 |
| C20 | 消息内代码与差异 | `.code-output`、`.diff-add`、`.diff-remove` | 等宽、行内色块、可折行；8px 圆角与 1px 细边；行内代码为浅底小胶囊 | `ui-message` diff / 代码结果体 | ◐ 预览为静态着色 |

### 2.3 输入区

| 编号 | 组件 | 预览选择器 | 预览契约 | 生产对应 | 状态 |
| --- | --- | --- | --- | --- | --- |
| C21 | 输入框 | `.composer`、`.composer textarea`、`.composer-hint` | 1px 边界、13.5px 圆角、实底与轻投影；悬停不改边界，聚焦 1px 强调色外环；文本区 4.4rem；工具行透明、无分隔线，触发器默认无填充 | `ui-composer/src/composer.rs` `InputArea`、`frame()`（INPUT 圆角 10px、最小 5.5rem） | ◐ 高度与圆角参数不同 |
| C22 | 输入动作 | `.composer-bottom`、`.attach-button`、`.stop-button`、`.send-button` | 发送／停止为 2rem 圆形；发送主色，无文本时禁用；停止仅在运行时出现、悬停才转危险色；运行中提交进入队列 | `round_action()`（2rem）、`session-stop`＋`session-composer-send` | ✅ 两个控件已拆开 |
| C23 | 模型与思考选择器 | `.composer-picker`、原生 `select[hidden]` | 2rem 胶囊触发器，默认无填充、悬停浅底，只显示当前值；真实状态存在隐藏 select 中，按标签页保留 | `ui-sessions/src/panel/settings/model.rs`；`ui-component/src/picker.rs` | ✅ 状态归属一致 |
| C24 | 上下文指示 | `.context-ring` | 静音图标，悬停标题说明百分比 | 会话模型设置区 | ◐ 生产中由 runtime 数据驱动，预览为构造值 |
| C25 | 队列 | `.queue-list`、`.queue-item`、`.queue-ordinal`、`.queue-actions` | 透明行、无边框与卡片底色，序号为静音数字，悬停才浮出浅底；文本、置顶/编辑/删除；运行中提交入队；上限约 25% 面板高 | `ui-sessions/src/panel/queue.rs` `render_queue_cards`（图片计数、批量与忙时禁用） | ◐ 无图片计数与批量 |
| C26 | 附件条 | `.attachments`、`.attachment-input` | 只显示文件名，声明不上传 | 会话附件 | ✅ |

### 2.4 弹层、选择与补全

| 编号 | 组件 | 预览选择器 | 预览契约 | 生产对应 | 状态 |
| --- | --- | --- | --- | --- | --- |
| C27 | 选择器面板 | `.picker-surface`、`.picker-options`、`.picker-group`、`.picker-option`、`.check-slot`、`.picker-hint` | 细边框、无阴影、无标题栏；模型 21rem／思考 13.5rem；键盘行＝`--raised`，选中＝勾选＋加粗 | `picker.rs` `PickerOptions`/`PickerChoice`、`overlay.rs` `framed_popover`（24rem、列表 240px） | ◐ 预览更窄、更轻，无 loading/empty/unavailable 状态 |
| C28 | 模型搜索 | `.picker-search-field`、`.picker-search` | 组合框语义、按提供方分组、无结果文案 | `PickerOptions.searchable`、`search_placeholder`、`empty` | ✅ 语义一致 |
| C29 | `@` 文件补全 | `.completion`、`.completion-list`、`.completion-option`、`.completion-description` | 输入框上方卡片；↑↓/Tab/Enter；IME 安全 | `ui-sessions/src/panel/completion.rs` `composer-completion` | ◐ 生产为单卡＋状态行／重试；预览单卡简化 |
| C30 | `/` 命令补全 | 同上，`kind === command` | 仅草稿开头触发；显示命令说明 | 同上 `kind == '/' && start == 0`；生产为说明卡＋列表两张 | ◐ 预览合并为一张 |
| C31 | 对话框 | `.dialog`、`.dialog-header`、`.dialog-content`、`.search-field`、`.search-results` | 34rem、80dvh，Escape 关闭并回焦 | Root 托管的原生对话框；`framed_popover` 无阴影 | ✅ 交互契约一致 |
| C32 | 场景目录 | `.gallery-dialog`、`.scene-directory`、`.scene-entry` | 两列可滚动列表，13 个入口；Git 场景未注册 | 无对应 | ○ 预览专有 |
| C33 | 提示条 | `.toast` | 底部居中、3.5s 自动消失 | 通知／notice | ○ 位置为预览选择 |

### 2.5 文件

| 编号 | 组件 | 预览选择器 | 预览契约 | 生产对应 | 状态 |
| --- | --- | --- | --- | --- | --- |
| C34 | 文件树 | `.file-tree`、`details`、`summary` | 目录可折叠；选中用 inset 底；Git 状态色样式保留但未注册（当前无 `data-git`、无颜色） | `ui-files/src/navigator.rs` `render_row`；worktree 另有 `GitDecoration` | ○ 状态色未注册 |
| C35 | 文件页头 | `.scene-header`（文件场景） | 文件名＋返回；无保存与脏标记 | `ui-files/src/editor.rs`：文件名、`*`、状态徽标、保存、语言、预览切换 | ◐ 缺保存／脏状态 |
| C36 | 视图切换 | `.file-mode`、`[data-file-mode]` | 源文件／预览，`aria-pressed` | `file-toggle-preview` | ✅ |
| C37 | 源码与预览 | `.file-source`、`.file-footer`、`#file-preview` | 行号、等宽、只读；预览列复用阅读宽度 | 编辑器与 Markdown 预览（`session_content_box`） | ◐ 预览无搜索计数、无编辑 |

### 2.6 子代理

| 编号 | 组件 | 预览选择器 | 预览契约 | 生产对应 | 状态 |
| --- | --- | --- | --- | --- | --- |
| C38 | 子代理列表 | `.agent-list`、`.agent-row` | 名称＋状态，`aria-pressed` 表示当前项 | `ui-subagents/src/browser.rs`（分组、会话选择器） | ◐ 预览无分组与刷新 |
| C39 | 详情头 | `.agent-detail h3`、`.agent-open` | 任务名＋“打开 Agent 会话 →” | `details.rs` 标题＋`sa-open-agent` | ✅ |
| C40 | 事实行 | `.agent-facts`、`dt`/`dd` | 角色／来源／模型／提供方／思考／上下文，固定六行，缺失显示“暂无数据” | `details.rs` 六项固定事实行 | ✅ |
| C41 | 步骤状态 | `.agent-step`、`.sr-only` | 完成／进行中／等待输入，含读屏文本 | `sa-detail-steps`（完成/失败/运行中） | ◐ 预览步骤为构造数据 |

### 2.7 设置（整窗）

| 编号 | 组件 | 预览选择器 | 预览契约 | 生产对应 | 状态 |
| --- | --- | --- | --- | --- | --- |
| C42 | 设置导航 | `#settings-sidebar`、`.settings-nav`、`.settings-nav-group`、`.settings-nav-label` | 210px 侧栏、分组标题、选中项强调浅底 | `ui-settings/src/view.rs` `settings-categories`（920×800 对话框、210px 栏） | ○ 整窗为目标形态，原生仍是对话框 |
| C43 | 设置搜索 | `.settings-search`、`#settings-search`、`#settings-empty` | 只过滤分类名，无结果提示 | `settings-search`、`settings-search-empty` | ✅ |
| C44 | 分类按钮 | `[data-setting]`、`[aria-current="page"]` | 选中＝浅底＋强调色；键盘 Tab/Enter | 原生 navigation 项 | ◐ 预览用 `aria-current` |
| C45 | 设置页容器 | `.settings-page`、`.settings-content`、`.settings-intro`、`.settings-group`、`.settings-note` | 单滚动区、48rem 内容上限；分组与行以间距分隔，无横线 | `settings-content` 单滚动区；`settings-category-title` | ✅ 容器语义一致 |
| C46 | 设置行 | `.settings-row`、`.settings-row small` | 左标签＋说明，右控件；行间 1px | `value_select` 行、`settings` 组件 | ✅ |
| C47 | 外观预览块 | `.appearance-options`、`.appearance-mini`、`.appearance-name` | 三张模式卡（浅／深／系统），选中显示 ✓ | `view/appearance.rs` `selection_tile`（108px 预览）＋8 套色板 | ◐ 预览缺色板 grid |
| C48 | 字体行 | `.font-row`、`.font-sample`、`[data-font-effective]` | 四个目标，显示“实际生效”与样例 | `view/fonts.rs`；`domain/settings/fonts.rs` `FontPreferences` | ✅ |
| C49 | 代码高亮 | `.syntax-preview`、`.syntax-caption`、`.syntax-keyword`、`.syntax-string` | 浅／深独立选择；示例 5 行；说明不是真实高亮引擎 | `view/syntax.rs` `settings-syntax-preview`；`ui-syntax/src/bundled.rs` 默认 Catppuccin Latte/Mocha | ◐ 预览用 CSS 着色 |
| C50 | 资源块 | `#import-syntax`、`#reload-syntax`、`.resource-status` | 只校验扩展名，显示文件名，不读取内容 | `syntax-settings-panel`、`.sublime-syntax`/`.tmTheme`、revision 状态 | ◐ 预览为构造反馈 |
| C51 | 快捷键表 | `.shortcut-list`、`.shortcut-row` | 只读参考：`ui-component` 的全局键位＋输入框 Enter／Shift+Enter；不可重绑定 | `ui-component/src/shortcuts.rs`；`ui-composer` `SubmitOnEnter` | ○ 预览专有页面 |
| C52 | 恢复行 | `.settings-reset-row`、`#reset-setting-page` | 按当前页恢复；快捷键页隐藏 | `view.rs` `reset_page()`、`settings-reset` | ✅ 作用域一致 |

### 2.8 场景演示（不进入组件库）

| 编号 | 组件 | 预览选择器 | 用途 | 生产参照 | 状态 |
| --- | --- | --- | --- | --- | --- |
| C53 | 场景页壳与 Dock | `.scene-page`、`.scene-dock`、`.scene-tab`、`.tab-close`、`[data-new-session]`、`[data-scene-options]`、`.scene-scroll` | 除新建工作区外，每个场景使用 Dock 标签栏：选中标签、关闭、新建会话、场景操作；关闭/新建/选项为 `pane_tabs` 交互的预览近似；新建页无前台工作区，保留普通页头 | `pane_tabs` 交互；场景内容不在生产 Dock 中 | ○ 预览专有 |
| C54 | 新建工作区 | `.scene-welcome`、`.new-project-row`、`.project-picker`、`.suggestion-grid`、`.welcome-footnote` | 标题／说明、自绘项目选择器（锚定菜单、勾选、键盘）、输入框、三张建议卡与脚注；无前台工作区时不显示抽屉/面板入口/分支上下文，并清空导航选中 | `ui-app/src/app/creation.rs`（项目选择与首条消息宿主）；README “drawer is detached” | ○ 预览简化；选择器为自绘 |
| C55 | 结果摘要 | `.result-line`、`.success-text` | 验证结果列表 | 消息结果体 | ○ |
| C56 | 错误块 | `.error-note` | 连接中断、错误详情、重试 | 会话错误／设置保存失败 | ○ |
| C57 | 任务列表 | `.task-list`、`.task-row`、`.task-status` | 子代理并行任务概览 | 子代理会话列表 | ○ |
| C58 | 队列卡 | `.queue-list` 在运行场景 | 引导／后续消息排队 | `queue.rs` | ◐ |

### 2.9 Git 样式组件（未注册；worktree `feat/git-files-ui`）

以下只保留样式与隐藏结构，不注册任何入口；worktree 合入后再接回抽屉、场景、上下文与文件状态。

| 编号 | 组件 | 预览选择器 | 预览契约 | 生产对应 | 状态 |
| --- | --- | --- | --- | --- | --- |
| C59 | 抽屉三段样式 | `.segmented`（文件／Git／子代理） | 样式保留；当前只注册文件／子代理两段 | worktree `ui-shell/src/view.rs` `DrawerPane::Git` | ○ 未注册 |
| C60 | Git 模式栏 | `.git-toolbar`、`.git-modes`、`.git-mode`、`#git-refresh` | 状态／历史／分支＋刷新；无独立“Git”标题行 | worktree `ui-files/src/git.rs` `git-toolbar`、`segmented_choice`、`git-refresh` | ○ 未注册 |
| C61 | 分支头 | `.git-head`、`.git-branch-row`、`.git-tracking` | 分支＋短 OID＋上游与领先/落后 | `git.rs` `git-head` | ○ 未注册 |
| C62 | 变更分组 | `.git-section-title`、`.git-change-group` | 冲突／未暂存／已暂存＋计数；磁盘说明在列表上方 | `git/changes.rs` 分组标题、`render_section_header` | ○ 未注册 |
| C63 | 变更行 | `.git-change`、`.git-change-name`、`.git-change-symbol`、`.git-change-actions` | 文件名状态色＋A/M/U 字母；打开、暂存/取消暂存；冲突禁止操作 | `git/changes.rs` `render_item`（`INTERFACE_CONTROL_HEIGHT`、File/Plus/Minus） | ○ 未注册 |
| C64 | 提交入口 | `.git-footer`、`#git-commit` | 已暂存计数＋禁用“提交…”及原因提示 | `git.rs` `git-commit-footer`、`action("git-commit").disabled(true)` | ○ 未注册 |
| C65 | 提交历史行 | `.git-log-row`、`.git-log-subject`、`.git-log-meta`、`.git-log-date` | 主题＋HEAD、短 OID/作者、UTC 时间、查看与复制 | `git/details.rs` `render_log` | ○ 未注册 |
| C66 | 分支行 | `.git-ref-row`、`.git-ref-name`、`.git-ref-meta` | 本地先于远程；当前标记、上游、复制完整 ref | `git/details.rs` `render_branches` | ○ 未注册 |
| C67 | 分支/Worktree 触发器 | `#git-context-trigger`、`.git-context-label` | 标题栏中性触发器，显示分支＋worktree 短名，最长 20rem | worktree `git/context.rs` `quiet_action` trigger | ○ 未注册 |
| C68 | 上下文弹层 | `.git-context-popover`、`.git-context-head`、`.git-context-section`、`.git-context-row` | 分支／Worktree／Remote 分组、当前标记、复制、固定刷新脚注；28rem | `context.rs` `framed_popover` ＋ details | ○ 未注册 |
| C69 | 提交对比页 | `.commit-page`、`.commit-tree`、`.commit-file-head`、`.commit-meta` | 只读页头、左侧变更树、模式切换/关闭、原始补丁复制 | worktree `git/diff.rs` `CommitDiffWindow` | ○ 未注册 |
| C70 | 只读 Diff | `.diff-scroll`、`.diff-row`、`.diff-cell`、`.diff-unified` | 左右对齐、固定行号、增删底色、空白占位、统一视图、同步横向 | `git/diff/sides.rs` `render_sides` ＋ `alignment` | ○ 未注册 |

## 3. 交互状态契约

所有可复用组件必须覆盖下列状态；缺少任一状态视为未完成，而不是“以后再补”：

| 状态 | 预览表达 | 检查点 |
| --- | --- | --- |
| Rest | 无边框或 1px 细边 | 不靠悬停才能发现 |
| Hover | `--hover` 填充或边界加深 | 不改变布局 |
| Pressed | `--raised` 填充 | 与 hover 可区分 |
| Focus visible | 2px `--focus` 外环；列表行改用内环 | 不被裁切、不溢出相邻行 |
| Selected | `--raised` 或 `--accent-surface`＋勾选 | 不单靠颜色，含字形或勾选 |
| Disabled | 45% 不透明且不可聚焦 | 不使用禁用色表达状态 |
| Loading | `.spinner`＋文案 | 保留上下文，可停止 |
| Error | `--danger` 文案与图标 | 说明原因与恢复动作 |

键盘路径：`⌘/Ctrl K` 搜索、`⌘/Ctrl ,` 设置、输入框 `Enter` 发送、`Shift+Enter`
换行、`Esc` 关闭最上层、方向键切换标签与列表、弹层关闭后回到触发点。

## 4. 已知差异与待决项

| 主题 | 预览 | 生产 | 影响 |
| --- | --- | --- | --- |
| 阅读宽度 | 52rem | 760px | 长文行长不同，需确认目标 |
| 标签栏高度 | 37.5px | 40px（24px 标签） | 密度接近，仍需真实窗口确认 |
| 圆角 | 6/8/12 | 4/6/8/10/12 | 更接近原生层级，非精确映射 |
| 材质与抬升 | 三档整窗背景、单层可调外壳与不透明降级；面板无阴影 | 生产不透明、禁止新增阴影 | GPUI 可行性不等于原生实施；需协调 Root、Shell、Dock 填充与多窗口设置 |
| 设置形态 | 整窗＋返回工作区 | 920×800 对话框 | 需产品决策后才能落地 |
| 强调色 | 固定系统蓝 | 8 套主题 preset | 预览未展示色板 |
| 队列 | 序号＋置顶/编辑/删除 | 另有图片计数、批量操作、忙时禁用与失败提示 | 预览未覆盖忙时与批量 |
| 模型选择器 | 静态三项 | 可搜索、按提供方分组，含加载／空／不可用 | 预览未覆盖失败态 |
| 代码高亮 | CSS 示意 | `ui-syntax` registry | 不得当作真实高亮 |
| 设置项 | 字号、动态效果、换行、行距、快捷键页 | 生产无这些偏好 | 界面已不附预览标注，需产品确认保留或移除 |
| 搜索 | 会话＋文件＋场景 | 已注册工作区与已挂载标签 | 预览范围更广 |
| Git 接入 | 未注册：仅保留 CSS 与隐藏结构，无标签/场景/上下文/状态色 | worktree 已有抽屉、状态、历史、上下文与 Diff | 合入后才能注册并验收 |

## 5. 抽成正式组件的顺序

按依赖与复用收益排序，前一步稳定后再做下一步：

1. **Token 与基础控件**：按钮三态、图标按钮、选择器（含统一箭头）、复选、输入框。
2. **导航与标签**：项目／工作区行、Dock 标签、分段控件、状态点。
3. **活动链**：折叠组、工具行、二级结果、复制与折行。
4. **输入区**：frame、动作区、附件、队列、`@`／`/` 补全。
5. **选择器与弹层**：模型／思考、对话框、提示条。
6. **检查器**：文件树、文件页头、Git 状态与提交对比、子代理事实与步骤。
7. **设置**：导航、搜索、行、外观／字体／高亮页。
8. **场景层**：保留在预览，不进入组件库。

抽取时保留预览的选择器命名（`C01`–`C70` 可作设计条目编号），生产侧以现有
组件命名为准，不为一比一复刻而重命名原生 API。

## 6. 反向索引：生产模块 → 预览组件

改某个 crate 时，用这张表快速定位需要同步检查的预览条目。

| 生产模块 | 预览条目 | 关注点 |
| --- | --- | --- |
| `ui-theme`（`sizing`/`shape`/`typography`） | Token、C07、C08、C14、C21 | 阅读宽度、标签栏高度、圆角与字号 |
| `ui-component`（`controls`/`picker`/`overlay`） | C03、C10、C27、C28、C31 | 按钮与分段几何、弹层宽度与关闭 |
| `ui-composer` | C21、C22 | 输入框 frame、动作区、Enter 提交 |
| `ui-sessions` | C12、C13、C17、C18、C23、C25、C26、C29、C30 | 标签状态、活动链、队列、补全 |
| `ui-shell` | C01、C02、C04、C05、C09、C67 | 标题栏、导航、抽屉、Git 上下文入口 |
| `ui-files` | C34–C37 | 文件树行高、页头状态、预览切换 |
| `ui-files/src/git`（worktree，未注册） | C59–C66、C69–C70 | 样式保留；合入后再注册 |
| `ui-files/src/git/context.rs`（worktree，未注册） | C67–C68 | 分支与 Worktree 上下文样式 |
| `ui-subagents` | C11、C38–C41 | 列表、事实行、步骤状态 |
| `ui-settings` + `domain/settings` | C42–C52 | 导航搜索、外观、字体、高亮、恢复范围 |
| `ui-syntax` | C49、C50 | 默认高亮主题与资源状态 |
| `ui-app`（`creation`） | C54 | 新建工作区流程 |
| `ui-component/src/shortcuts.rs` | C51 | 键位参考，不是可重绑定设置 |
| `DESIGN.md` + `ui-module-guidelines.md` | Token、C07 | 禁新增阴影、圆角层级、表面语义 |

## 7. 维护规则

- 新增组件先登记到本表，再写样式；一行必须能回答“预览类名、契约、生产位置、状态”。
- 原始色值只允许出现在 Token 层；组件新增颜色前先确认语义角色是否存在。
- 文件/Git 状态不得只靠颜色：必须同时有字母、勾选、文案或完整 tooltip／`aria-label`。
- 只有模拟窗口 `.application` 允许阴影和背景模糊；内部面板只用底色与 1px 边界。材质例外不扩大到生产。
- 场景专用样式不得被组件复用；需要复用时先降级为 Primitive 或 Component。
- 每次改动至少在 390 / 900 / 1600px 与深浅两套主题下检查；键盘焦点、IME、
  焦点恢复和 `prefers-reduced-motion` 属于完成条件。
- 预览与生产不一致时，在本表第 4 节登记，而不是静默改成“看起来一样”。

## 8. 验证记录
### 2026-11-05 · 编辑排版与暖纸浅色
- 浅色主题从冷灰换成暖纸：外壳 `#eeece7`、阅读面 `#fcfbf7`、强调 `#0a5ca8`；深色保持石墨黑与 `#9bbfe0`。正文提到 15px／1.85。
- 阅读区补上真正的排版层级：`h2` 16px／600 带 3px 强调色竖标（原先只有浏览器默认样式）；链接带强调色下划线；引用左侧 2px 强调线；分割线降到 1px 细线；行内代码变成浅底 4px 圆角胶囊；用户气泡加 1px 内嵌细线；运行状态改为细边胶囊；空状态图标后加一层强调色柔光。
- 可读性被写成断言：在不透明材质下，深／浅两套主题的正文对比度 ≥7、次要信息（计数／耗时）≥4.5、链接 ≥4.5、用户气泡文字 ≥7、行内代码 ≥4.5；半透明材质沿用 92%／94% 阅读底色，因此这些值作为下限。
- 检查：输入区 **119 项通过**（新增两套主题的对比度与排版断言），合并工作区 **1084 项通过**，均无运行时错误；报告 `/tmp/octarium-composer-style-check-report.json`。
### 2026-11-05 · 内容页操作分组的图标三态
- 折叠组首不再直接画右箭头：收起时显示列表图标，悬停换成右箭头，展开换成下箭头；三个 14px 图标叠放在 15px 图标列里，只切 `opacity`，120ms 过渡，布局不跳。
- 同步给内容页加了可扫描的悬停层：组首行与工具行横向外扩 8px 并保留文字对齐，悬停浮出一层 `--hover` 浅底（组首 6px、工具行 7px 圆角）；收起态仍为透明，保持简洁。代码块补上 1px 细边与 8px 圆角，和输入框的语言一致。
- 检查：输入区检查扩到 **109 项通过**（新增收起／悬停／展开三态、组首与工具行悬停底色、代码块圆角），合并工作区 **1084 项通过**，均无运行时错误；报告 `/tmp/octarium-composer-style-check-report.json`。
- 未改变展开／收起、键盘、场景克隆与 DOM 结构。
### 2026-11-05 · 恢复面板卡片与 6px 间隙
- 反馈：上一版去掉窗口边框与分栏间隙后“原来的圆角和 gap 都没了”。本轮恢复卡片式构图，保留中性石墨色、透明面板头与浮动标签：`.application` 重新使用 1px `--window-edge` 边框与 14px 圆角；`.workspace-card` 改为只负责布局的透明容器，四周与内部统一 6px 间隙；`.conversation-pane`、`.inspector`、`.scene-page`、`.settings-page` 各自 1px `--line` 细边、12px 圆角并铺 92%／94% 阅读底色，删除分栏左分隔线与辅助面板左分隔线。
- 窄窗口：≤560px 恢复贴边全幅，用 `.application :is(...)` 提升选择器权重，覆盖场景页与设置页的卡片边框与圆角；≤1080px 的覆盖式辅助面板是 6px 内缩的浮起实底卡片。
- 浏览器检查 **1084 项通过**：断言改为“窗口 1px 边框＋每块面板 1px／12px 卡片＋6px 间隙＋面板头无底色”，覆盖深浅色 × 三档材质 × 390／900／1600px 与九个场景；输入区 **103 项通过**，无运行时错误。报告 `/tmp/octarium-merged-workspace-check-report.json`、`/tmp/octarium-composer-style-check-report.json`。
- 目视核对 1200px 深浅色：窗口圆角、卡片圆角、6px 间隙与 12px 卡片半径在 2x 截图中一致；移动端仍为整幅阅读面。
### 2026-11-05 · 通透外壳的完整外观重构
- 方向：中性石墨色替代偏绿的暖灰，去掉窗口外框，只留一层抬升阴影；面板头、辅助面板头、场景页头取消底色，标签、`+`、`⋯`、面包屑导航与材质入口全部浮在阅读面上。未选中标签只有文字，选中标签用 `--raised` 与 6px 圆角；搜索、模型／思考触发器、辅助面板选择器等外壳控件默认透明、悬停才浮出浅底。选中工作区加 2px 强调色内嵌竖条与悬停浅底；运行中会话的选中标签状态点做 2.4s 呼吸，`prefers-reduced-motion` 下自动关闭。输入框提为 13.5px 圆角、4.4rem 文本区与轻投影，工具行透明，模型与思考触发器统一为无填充。
- 未改变内容区行为：DOM 标识、标签切换、草稿／滚动／模型保留、队列、附件、场景克隆、材质对话框、键盘与 Escape 回焦都保持原状；仅样式与几何变化。
- 浏览器检查 **1084 项通过**（外壳断言改为“窗口无外框、面板头透明、选中标签是唯一 chrome 填充、控件保持实底”，几何 41.25／37.5px），输入区 **103 项通过**（新增 109.5px 输入框／66px 文本区／13.5px 圆角／非内嵌投影、透明面板头、无填充触发器），均无运行时与资源错误；报告 `/tmp/octarium-merged-workspace-check-report.json`、`/tmp/octarium-composer-style-check-report.json`。
- 深浅色 390／900／1200px 截图核对：窗口边界由阴影承担，浅色下仍可辨；无标签裁切、无控件重叠、无阴影截断。截图只证明浏览器预览。
- 语法检查通过（内联脚本与 9 个 `.mjs`），`git diff --check` 通过；LSP 仅剩既有的 Safari 输入法 `keyCode === 229` 告警。

### 2026-11-05 · 样式元素简化
- 窗口成为唯一外框：`.application` 使用 `1px var(--line)` 与 16px 圆角，`.workspace-card` 去掉边框、圆角与四周留白，内容贴齐窗口右侧与底部并被窗口圆角裁切，工作区内容仍由它单独铺 92%／94% 阅读底色。面板头、辅助面板头、场景页头只保留底色分带，删除全部下边线。
- 控件去掉“线框”：搜索行改为实底无边框，选中工作区行只加粗不变色；输入区工具行取消分隔线与独立底色，思考控件取消竖线；停止按钮与模型／思考触发器取消边框，改用浅底；队列行、建议卡取消边框与卡片底色；分段控件取消容器底色；选择器键盘行取消内环；行内代码取消底片；设置分组与行取消横线，改用间距；示意图删除虚线对齐辅助线。
- 浏览器检查 **1084 项通过**（原 892 项；断言改为“窗口唯一外框、面板内容精确贴齐、面板头只有底色”），输入区 **102 项通过**（新增无分隔工具行、无边框队列与选择器、纯文本行内代码、无横线设置行、选中行仅字重等 5 项），均无运行时错误；报告 `/tmp/octarium-merged-workspace-check-report.json`、`/tmp/octarium-composer-style-check-report.json`。
- 语法检查通过（内联脚本与 9 个 `.mjs`），`git diff --check` 通过；LSP 仅剩既有的 Safari 输入法 `keyCode === 229` 告警。

### 2026-11-05 · 输入区与内容区收敛

- 输入区专项检查 **97 项通过**，无运行时错误：实底输入框与 1px 分隔工具行、12.8px 圆角／4.8rem 文本区、聚焦外环、禁用发送与运行中入队、停止按钮、附件、选择器与补全键盘、草稿／标签往返保留、四个场景克隆、减少动态效果。报告 `/tmp/octarium-composer-style-check-report.json`、脚本 `/tmp/octarium-composer-style-check.cjs`、截图 `/tmp/octarium-composer-{dark,light}-{390,900,1600}.jpg`。
- 内容区继续做排版收敛：阅读列改为 28px 顶部、14.25px／1.82 正文；用户气泡放宽到 10px 圆角、88% 上限；折叠行 36px 透明，工具行 31px，命令用等宽字体、耗时右对齐，列表与说明行均无底色、无边框、无分隔线，说明行退为静音小字。计算样式核对深浅色下 `summary`、`tool-list`、`tool-row`、`detail-note` 均无填充与边线。
- 浏览器检查复跑 **892 项通过**（材质、几何、场景与保留状态）与输入区 **97 项通过**，无运行时错误。
- 本轮 workspace 验证：check、clippy 通过；fmt 仅报未改动的 `crates/backend/src/terminal*` 与 `crates/ui/ui-terminal/src/panel/paint/glyph.rs`；全量测试 1015 通过、4 项未改动的 backend 文件监听测试失败（`crates/backend/src/backend/child_history/watch/tests.rs:120`，`crates/backend/src/files/watch/tests.rs:17` ×3）。日志 `/tmp/octarium-composer-workspace-{fmt,check,clippy,test}.log`。
- 浏览器截图只证明预览；原生 GPUI／macOS 材质、Safari／WebKit 与真实输入法仍未验收。

### 2026-11-04 · 单一工作区容器

- Chromium 本地 HTTP 检查 **892 项通过**：深浅色 × 三档材质 × 390／900／1600px，九个场景。新增断言要求工作区只有一个背景与 1px 外框，内部面板均无底色、圆角与上／右／下边线，内容贴齐共享框且面板间零间隙，每个可见边界只有一条左分隔线；窄窗口覆盖式辅助面板保持实底并落在共享框内。
- 复验材质切换、滑块夹限、URL 规范化、降级、键盘与回焦、草稿／滚动／模型保留、无运行时与资源错误；几何带宽保持 42／39px。截图核对深浅桌面与 390px 覆盖面板；报告 `/tmp/octarium-merged-workspace-check-report.json`、脚本 `/tmp/octarium-merged-workspace-check.cjs`、截图 `/tmp/octarium-merged-*.png`。
- 本轮 workspace 验证：check、clippy 通过；fmt 报未改动的 `crates/backend/src/terminal*` 与 `crates/ui/ui-terminal/src/panel/paint/glyph.rs` 格式差异；全量测试仅未改动的 `navigator_native_rename_preserves_new_session_tabs_before_and_after_snapshot_flush` 失败（`apps/octarium-desktop/src/app/startup/navigation/tests.rs:114`）。“合并容器修正前”一节的 Rust 缺失模块与未使用字段阻塞已随仓库改动消失，故该段仅作历史记录。日志 `/tmp/octarium-merged-workspace-{fmt,check,clippy,test}.log`、结果 `/tmp/octarium-merged-workspace-validation.json`；未修改任何 Rust 文件，也未证明该失败属于基线。
- 以下材质记录早于合并容器，几何与分栏断言不代表当前实现。

### 2026-11-04 · GPUI 可行材质模型（合并容器修正前 · 历史）

- Chromium 本地 HTTP 检查 **304 项通过**：深浅色 × 三档材质 × 390／900／1600px，九个场景无页面溢出；材质对话框在全部组合内适配窗口。
- 验证整窗单一模糊层、单层外壳 alpha、实底面板头／辅助面板／输入、阅读区固定 alpha；材质切换保留草稿、滚动和模型。设置／快捷面板状态同步、滑块键盘操作、夹限、恢复默认、Escape 回焦均通过。
- 验证减少透明效果和不支持模糊时的不透明降级，保留所选材质与强度；旧 `glass`／未知 URL 规范化、无运行时／资源错误。模拟不支持模糊通过注入能力检测结果，不等于已测试所有旧浏览器。
- 截图核对深／浅色桌面与 390px 材质对话框；报告 `/tmp/octarium-gpui-material-check-report.json`、脚本 `/tmp/octarium-gpui-material-check.cjs`、截图 `/tmp/octarium-gpui-*.png`。内联脚本与九个 `.mjs` 语法检查、`git diff --check` 通过。
- 本轮重跑 workspace 验证未通过，阻塞位于未改动的 Rust 文件：fmt 报告已有格式差异；check／test 遇到 `crates/ui/ui-files/src/git/changes.rs:5` 缺失测试模块与 `crates/ui/ui-files/src/git/tests/controls.rs:303` 引用不存在的 `GitPane.list`；clippy 遇到 `crates/backend/src/backend/prompt.rs:43–48` 的未使用字段／方法。结果见 `/tmp/octarium-gpui-material-workspace.json` 与同前缀日志；没有为通过检查而修改这些文件，也未证明其基线是否失败。
- 该轮仅修改 HTML 与说明；原生 GPUI／macOS、系统减少透明效果、WebKit／Safari 与真实输入法仍未验收。首次 Modern 检查及其 workspace 结果同样仅作历史记录。

### 2026-11-04 · 首次 Modern 材质预览（历史）

- Chromium 本地 HTTP 检查 **173 项通过**，无运行时／资源加载错误：深浅色 × 通透／不透明 × 390／900／1600px，九个工作区／设置场景的页面溢出检查。
- 验证了 42px 标题栏、39px 面板头、等宽双会话、6px 间隙与面板顶边对齐；对六张深浅色与窗口宽度截图做了目视检查。
- 验证键盘切换材质、URL 同步、滑块键盘调整与数值夹限、设置恢复、草稿／滚动位置保留、Escape 关闭与回焦、移动端面板入口，以及系统减少动态效果。
- `modern.html` 内联脚本和九个 `.mjs` 的 `node --check`、`git diff --check` 通过。HTML 诊断仅保留原有的 `keyCode === 229` 告警：这是 Safari IME 提交保护，未在本轮删除。
- 仓库要求的 fmt／check／clippy 全部通过。全量测试**未全绿**：未改动的 Desktop 导航测试 `navigation_real_native_empty_menu_registers_renames_and_selects_original_activated_store` 与 `navigator_native_rename_preserves_new_session_tabs_before_and_after_snapshot_flush` 失败，分别涉及原生菜单持久化等待及会话标签快照断言；本轮没有调整这些 Rust 逻辑，也未证明其基线是否已失败。
- 本轮未验证原生 GPUI／macOS 材质、WebKit／Safari、真实输入法或全背景像素级对比度；页面级材质不得作为原生透明窗口的验收证据。

### 历史行为检查

下面 53 项为本轮 Modern 材质迭代之前的历史记录，不自动代表新材质通过：

- 三套浏览器检查共 53 项（场景 18、输入 19、设置 16）：原有场景、输入、设置与
  子代理检查，Enter／Shift+Enter、运行中入队与队列操作、发送＋停止双控件、
  工作区分组/平铺切换，以及 Git 未注册的存在性检查（无标签、无路由、无上下文、
  无文件状态色）、390／900／1600px 与深浅主题。
- Git 交互套件在 worktree 合入前停用；当前不运行暂存、提交历史、Diff 或上下文交互检查。
- 未覆盖：`prefers-reduced-motion` 与 `prefers-contrast` 的浏览器仿真、Safari／
  WebKit 的 IME 提交差异、真实字体枚举、真实语法 registry、真实 Git 观察/写入
  （当前未注册）、原生 GPUI 渲染。
- 这些检查只证明静态预览的行为，不构成原生验收。
