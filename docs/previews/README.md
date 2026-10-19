# MiniPi 设计与展示

这里保留一套可交互的 Material 3 工作区原型，以及能用于产品介绍的展示页。
所有交互使用本地演示数据，不连接 Pi。截图展示 HTML 设计，不代表原生软件已实现或通过验收。

## 打开

从仓库根目录启动：

```sh
python3 -m http.server 4186 --bind 127.0.0.1 --directory docs/previews
```

- [展示页](index.html)：工作区、子代理与图片消息直接嵌入 HTML 原型，可以操作。右上角“外观”可选择八种主题配色，以及浅色／深色／跟随系统；三个展示区域即时同步，选择会保存在浏览器中。
- [工作区演示](workspace-m3-prototype.html?scene=workspace&theme=dark&accent=Rose)：默认展示两列会话、终端与独立右抽屉，深色底与玫瑰色选中态。
- 也可以直接打开 HTML；页面不依赖网络字体、CDN 或外部样例文件。

## 设计入口

| 关注点 | 入口 | 保留的设计价值 |
| --- | --- | --- |
| 多会话工作区 | [组合布局](workspace-m3-prototype.html?scene=workspace) | 左侧项目导航；中间两列会话、右列下方终端；独立文件／子代理抽屉 |
| 单会话与阅读 | [概览](workspace-m3-prototype.html?scene=overview) | Dock、文件预览、阅读列与输入区对齐 |
| 工具与思考过程 | [工具调用](workspace-m3-prototype.html?scene=tools) | 折叠、输入/输出、原文复制、长命令与失败反馈 |
| 子代理 | [工作流](workspace-m3-prototype.html?scene=subagents&subagents=workflow) | 任务树、按需查看详情、Dock/侧栏布局比较 |
| 图片 | [图片消息](workspace-m3-prototype.html?scene=images) | 附件预览、纯图片发送、查看原图、三种消息排版 |
| 设置 | [外观](workspace-m3-prototype.html?settings=appearance)、[高亮](workspace-m3-prototype.html?settings=syntax)、[语言](workspace-m3-prototype.html?settings=language) | 即时变化、深浅色、主题配色、独立代码高亮、语言与焦点行为 |
| 信息类型 | [Entry](workspace-m3-prototype.html?scene=entries)、[扩展状态](workspace-m3-prototype.html?scene=custom) | 11 类 entry 与 11 个 customType 的展示策略及生命周期样式 |
| 边界状态 | [执行状态](workspace-m3-prototype.html?scene=states)、[通知](workspace-m3-prototype.html?scene=notices)、[完整排版](workspace-m3-prototype.html?scene=types) | 等待、取消、中断、错误、未知内容与降级样式 |

演示页顶部的“设计对照与状态模拟”收纳场景选择、样例切换与布局比较。
Entry 与扩展状态对照保留 JSON 检查、隐藏/紧凑/展开策略、重试/取消模拟和决策导出。
它们使用虚构数据，只供设计讨论；类型名称和模拟状态不能作为当前运行时协议的证明。

## 演示内容与布局

统一使用虚构的 **Moss Notes** 笔记项目：主会话实现标签筛选，旁边的会话检查键盘操作，
终端播放模拟验证输出，子代理树跟进索引、焦点顺序和空结果提示。
项目名、相对文件路径、消息、代码、任务 ID、终端输出与图片均为重新编写的演示素材；
不使用真实项目截图、本机路径、会话记录或原生验证输出。

- 两个会话分别保留输入；检查会话支持 Enter 发送、Shift+Enter 换行与输入法确认。
- 分隔线支持拖动和方向键调节；可收起终端或右列会话。
- 右侧抽屉切换文件与子代理，支持查看示例文件、任务详情及复制；Escape 关闭。
- 1440 px 以下，右抽屉按需浮出；900 px 及以下，中央通过页签切换两段会话，保留草稿。
- 图片消息中的两张参考图是虚构笔记应用的标签筛选与空结果设计，图中也注明了演示性质。

## 视觉约定

- 延续现有 M3 表面与应用图标；默认使用 Rose 强调色。Dock 标签、项目选中态与右抽屉页签共享玫瑰色。面板圆角 8 px，以低表面对比建立层级。
- 选中态使用主题底色、前景色、文字强调与勾选标记，避免通过边框或内描边强调。键盘焦点提示独立保留。
- 用户消息靠右放入气泡；助手正文不加容器。阅读列与输入区共享 880 px 最大宽度。
- 工具与思考过程保持紧凑。工具标题同时保留展开箭头与语义图标，右侧仅显示状态图标；悬停和辅助标签保留状态名称。
- 展开的 Input/Output 各有格式和 Copy 控件。代码、JSON、终端使用低表面，普通文本和思考正文不填背景；复制保留原文。
- 图片默认与文字处于同一消息中。保留分离布局与紧凑附件作为设计对照，原图查看器支持 Escape 关闭。
- 子代理详情按需打开。面板迁移保留选择、折叠和详情页签；任务数量不能推断总进度。
- 设置集中呈现外观、高亮和语言；关注窄窗口、键盘焦点与减少动态效果。

## 文件归属

| 文件 | 职责 |
| --- | --- |
| `index.html` / `showcase.css` | 产品展示入口，沿用工作区配色与系统字体 |
| `showcase.js` / `preview-appearance.js` | 首页外观选择；与工作区共享配色，保留已有语言和高亮偏好 |
| `workspace-m3-embed.js` / `.css` | 首页内嵌模式：隐藏设计工具栏、同步外观、保持完整桌面布局；嵌入实例不保存设置 |
| `workspace-m3-prototype.html` | 唯一交互原型入口、窗口骨架、图标与设置结构 |
| `workspace-m3-layout.js` / `.css` | 参考布局、第二会话、模拟终端、独立抽屉、示例文件与响应式切换 |
| `workspace-m3-stream.js` / `.css` | 会话、工具、图片、主题与演示样例 |
| `workspace-m3-subagents.js` / `.css` | 子代理树、详情与布局比较 |
| `workspace-m3-settings.js` / `.css` | 设置交互、语言、浏览器偏好与焦点管理 |
| `workspace-m3-entries.js` / `.css` | 信息类型、展示策略与状态模拟 |
| `stream-m3-assets/` | 图片消息样例，以及 `tool-style-reference.png` 工具样式参考 |
| `showcase/` | 原型的静态设计参考，首页不再引用 |

仅在浏览器保存演示偏好：`minipi-workspace-preview-settings-v1`、`minipi-entry-design-v1`。
消息、附件与模拟执行留在页面内存中；资源导入不安装原生资源。
首页与工作区共用外观偏好；`?theme=light|dark|system&accent=Blue` 可覆盖打开时的选择。
首页展示区域按容器缩放完整桌面原型，切换明暗或配色时更新现有 DOM，保留草稿、展开状态和选中的任务。
嵌入模式使用 `?embed=1`，子代理展示可加 `&inspect=output` 直接呈现输出，不抢占焦点。
外观同步通过仅接受所属父子窗口消息的 `postMessage` 完成，HTTP 与直接打开本地 HTML 均可使用。
消息中的参考图片仍是虚构笔记应用的设计素材；工作区和会话界面本身为实时 HTML。

## 维护

更新设计时直接修改这套原型，首页内嵌展示同步生效；静态参考仅按需更新，避免保存重复版本。
日志、性能会话、可执行文件、修改前副本、验收报告和批量截图不再放入本目录。
原生行为以 [项目合同](../spec/backend/index.md) 和当前源码、测试为准。

JavaScript 语法检查：

```sh
node --check docs/previews/preview-appearance.js
node --check docs/previews/showcase.js
node --check docs/previews/workspace-m3-embed.js
node --check docs/previews/workspace-m3-stream.js
node --check docs/previews/workspace-m3-layout.js
node --check docs/previews/workspace-m3-subagents.js
node --check docs/previews/workspace-m3-settings.js
node --check docs/previews/workspace-m3-entries.js
```

浏览器检查应覆盖桌面与窄窗口、深浅色、页面资源加载、工具折叠与复制、图片预览、
子代理详情、设置的键盘关闭，以及 Entry 展示策略。组合布局还应检查两份草稿互不影响、
文件预览、分隔线调节、窄窗口会话切换和抽屉关闭后的焦点。临时截图与检查输出放在仓库外。
首页还应检查三个内嵌区域的配色、延迟加载、容器缩放、无刷新草稿保留，以及内嵌实例不回写语言和高亮偏好。
