# Modern controls contract

[UI contracts](README.md) · [Visual](ui-style-system.md) · [Layout](ui-layout-contract.md)

一套共享配方覆盖桌面和触控：尺寸和密度可变，**业务组件不复制两套**。
配方当前在 [`ui-theme::style`](../../../ui/ui-theme/src/style.rs)；
随各 `ui-*` 模块替换，配方可以迁到对应 owner，但不复制 token 表。

## 配方层提供的

| 配方 | 用途 |
| --- | --- |
| `color(role)` / `tint(role, opacity)` | 角色取色；`tint` 只用于背景材质，不用于前景 |
| `tokens()` | 把 Modern 角色绑到 shadcn 主题名（`background`、`primary`、`muted-foreground`、`border`、`ring`、`sidebar-*` …），让标准控件继承产品外观 |
| `ModernStyled::modern_type` | 取一个文字角色，字号与行高一起设置 |
| `ModernStyled::modern_secondary` | 次要信息：`SECONDARY` + `Muted` |
| `ModernStyled::modern_pane` / `modern_inset` | 阅读面／嵌入面：实底 + 对应圆角 + 可收缩 |
| `ModernStyled::modern_reading` | 阅读列：撑满宽度并保留横向 inset |
| `action()` | 工具栏安静命令；显式主操作用 `Accent` 角色自行组合，不单独提供配方 |
| `row()` | 整宽控制行（导航行、设置项） |

功能模块提供内容、稳定 ID、真实可用状态和回调。配方**不**拥有选择、草稿、
命令权限或持久化状态。

## 控件清单

共享配方覆盖：Button／IconButton／Input／Textarea／Picker／Menu／Dialog／Sheet／
Tab／Status／Row。桌面与触屏只变密度和呈现。

优先使用标准控件；缺失行为才写适配。视觉相近的自绘 `view` 不能替代
可访问的 button、输入或选择器语义。新增共享控件前先确认有**第二个真实调用点**。

## 状态矩阵

每个控件必须覆盖：`rest`、`hover`、`pressed`、`focus-visible`、`selected`、
`disabled`、`loading`、`error`。

- `readonly` 与 `disabled` 是两种状态：disabled 不可点击、不参与无意义的焦点循环，
  readonly 仍可聚焦、可选择、可复制。
- 焦点、选中、悬停是三种不同状态，不能合并成一种视觉。
- 所有菜单项使用共享 `picker_option()` 配方：焦点用项内抬升底色，选中用安静底色、字重和勾选标记。
  不绘制会被滚动视口裁掉左右两侧的外扩焦点边框；普通按钮的焦点环不受影响。
- Panel 的 `+`／`…` 固定命令菜单按内容自然高度完整展开，不限制高度或产生内部滚动范围；
  不为适配短窗口而压缩成滚动列表。Agent／Model 等数据选择菜单仍保留各自的有界滚动。
- 品牌入口复用现有官方品牌素材；终端 Agent 图标由 `ui-terminal::view::agent_icon` 提供，
  不混入统一描边的功能图标家族，不用通用机器人图标代替品牌。
- 状态、选中与可操作性都不能**只靠颜色**表达。
- 禁用态降低不透明度用 `state::DISABLED_OPACITY`，不改布局尺寸。
- 输入保护不等于控件本身不可用。其他编辑器组字而临时拦截导航、关闭或调整布局时，
  标签、菜单入口和窗口控件保留原来的静态外观；命令仍须经过原有门禁，AX 仍报告 disabled，
  也不提供 hover/pressed 反馈。真正失去来源、权限或可用性时仍按禁用样式显示。
- Composer 的普通编辑回执不驱动 Send 的外观：可用性按已提交的正文和本会话的投递上下文决定。
  附件入口可在自身普通编辑交接时保留静态外观，但不因此绕过命令门禁。

高频命令通过同一语义意图供按钮、菜单、快捷键和触控操作调用；
为某个入口再写一套独立命令不是新外观，而是新语义，需要单独说明。

## 反馈与通知

- 结果、错误、恢复回执和临时诊断通过窗口级 toast 呈现；日志只记录经过审查的安全元数据。
  不在 composer、设置页、文件面板、子代理详情或终端正文中预留状态文字、警告图标行或空白状态栏。
- toast 级别由来源显式指定，不解析翻译后的文本猜测：error 使用 Danger 色与 circle-x，
  warning 使用 Warning 色与 triangle-alert，info 使用 Accent 色与 info。正文保持可读，图标和边框提供点缀；
  无障碍名称包含级别，logger 使用对应 Error／Warn／Info 级别且不写入原始提示正文。
- 相同来源的未变化反馈不重复弹出；反馈清除后再次发生可以重新通知。
  成功和加载过程不为提示而占用正式内容空间。
- 队列卡片、权限决策、冲突操作、内容空态、真实业务状态和必要恢复按钮仍属于内容／操作本身，
  不因迁移反馈而删除或放宽权限、重试及操作回执约束。终端输入恢复使用带 Resume 操作的持久 toast。

## 输入与触控

- 触控目标：iOS ≥ 44×44pt、Android ≥ 48×48dp；共享 coarse-pointer 配方用
  `dimension::TOUCH_CONTROL`（48 逻辑单位）。桌面 compact 控件不直接当触控命中区。
- 桌面 Enter 发送、Shift+Enter 换行；IME composition 中 Enter 只确认候选。
- 手机触屏默认 Return 换行、点击发送；如提供「回车发送」偏好，必须显式开启并遵守 IME。
  硬件键盘默认沿用桌面策略，配置入口和提示要可理解。
- 软键盘、安全区和 composer 由**同一个**底部 inset 所有者协调；
  自动避让与手工底部 padding 只能计入一次。
- composer 多行增长受可用高度约束，超限内部滚动；附件栏和队列可折叠但保留数量／状态。
  发送按钮始终可见。本地附件选择与远程工作区文件选择是不同对象，权限说明分别给出。
- 重要动作常显或经明确「更多」入口；hover 只作增强。
- 桌面拖入文件不是唯一附件路径；手机相册／文件选择按平台能力接入，
  不调用不支持的桌面文件对话框。无权限／取消／超限／上传失败保留原草稿。

## 覆盖层

- modal／sheet 提供可访问名称、初始焦点、焦点约束、关闭顺序和触发器焦点恢复。
- `Back`／`Esc` 先关闭最上层表面，再退出编辑或详情；有未保存状态时走同一关闭协议。
- 导航返回、隐藏面板和关闭后端会话是**三个不同命令**。
- 一级状态（连接、运行中、错误）不能被关进只有 hover 才能看见的浮层。

## 评审要求

长文案、中英文、字体回退、200% 文字比例、浅／深色、高对比、减少动态效果和
减少透明效果都参与布局评审。可访问性以系统辅助技术和真实窗口验证为准，
不由截图推断可访问性树正确。见[验证入口](../../code-index/verification.md)。
