# UI 组件复用与改造矩阵

状态：**提案**。保留实施前拆分，不是当前挂载状态或已兼容 API 清单。追踪编号沿用
[C01–C70](../../../previews/modern-components.md)，不据此重命名现有生产 API。
本表保留实施前的 owner／能力映射，不是当前挂载状态；当前任务以
[页面／交互清单](../ui-development-backlog.md)为准。
2026-11-12 文件模型澄清覆盖原通用 source／preview 假设：代码高亮属于常规源码面，
只有 Markdown 等有独立渲染结果的文档提供切换，见
[文件呈现契约](../../../spec/ui/file-presentation-contract.md)。

## 1. “复用”的四种含义

| 标记 | 含义 | 不能误读为 |
| --- | --- | --- |
| A | 中立数据／算法／资源可在验证依赖后直接复用 | 整个包含它的 GPUI crate 可在手机／wasm 编译 |
| B | 纯策略可提取到单一中立所有者，由两端适配调用 | 复制一份逻辑后分别维护 |
| C | 复用产品语义、配方和测试意图；NSH view／输入／焦点重写 | Rust builder 名称近似就可以直接编译 |
| D | 提案／条件能力，暂缓或先做试验 | 预览里存在即生产必须注册 |

下表“NSH 路径”指拟选用的能力类别；准确构造函数以锁定版本源码和可运行最小样例为准。
A/B/C 可并存：大多数组件 **数据和规则复用，渲染重写**。
行为编号 T01–T10 见 [behavior-reuse.md](behavior-reuse.md)。

## 2. Shell、导航与面板 C01–C13

当前主要所有者：`crates/ui-app`、`crates/ui-framework`、`crates/ui-workspace`、
`crates/ui-navigator`、`crates/ui-component`、`crates/ui/ui-theme`。

| ID／对象 | 复用与重写 | NSH 路径／改造约束 | 手机／平板投影 |
| --- | --- | --- | --- |
| C01 标题栏 | A 标题／命令，C 原生窗口桥 | native titlebar、drag region；系统按钮不可用假图标替代 | 手机用平台安全区和页面 header，无交通灯 |
| C02 面包屑／标题动作／材质入口 | B 目标路由，C header，D 材质 | 语义按钮与菜单；窗内模糊／桌面穿透分开验证 | 保留对象名、返回和更多；不堆完整路径 |
| C03 导航按钮 | B 选择／命令，C 按钮 | 统一 IconButton、名称、选中／焦点 | 触控命中区放大，必要时抽屉入口 |
| C04 侧栏 | B 导航模型，C 滚动／伸缩 | 列表／滚动；固定与暂时侧栏同源 | Medium 以下改抽屉／独立列表 |
| C05 项目组 | A 项目事实，B 分组／折叠，C 行 | 默认保留生产分组，不按预览自动扁平化 | 同一分组和计数，支持明确展开动作 |
| C06 工作区行 | A identity，B 导航／关闭，C 行 | stable key，关闭和选择不能互相冒泡；T02 | 进入工作区，次要操作通过更多菜单 |
| C07 工作区容器 | A 布局身份，C 容器 | 独立 pane 表面、6pt gap；不共享一张旧大卡片 | 单主表面，减少装饰嵌套 |
| C08 会话分割 | A 桌面树，B 激活／捕获，C 分割 | Resizable／Dock 候选；满足面板最小尺寸；T03 | 不展示自由分割；不覆盖保存的桌面树 |
| C09 辅助面板 | B 当前对象／激活，C 展示 | wide 固定栏，窄窗覆盖层；同一详情状态源 | 平板双栏，手机全屏详情／短 sheet |
| C10 分段切换 | B 受控选择，C 控件 | 复用统一选择意图、键盘方向与可访问状态 | 少项可常显，长标签转选择器 |
| C11 空态 | A 文案 key，C 组合 | 主任务、原因、真实下一步，不放演示动作 | 同一恢复命令，文字可换行 |
| C12 面板标题／tabs | B tab identity／close，C header | 不直接接受 Dock 的移除结果；T03 | 当前标题 + 会话／文件列表入口 |
| C13 tab 状态点 | A 状态，C 图标／提示 | 统一 Status 配方；颜色必须配合名称 | 无 hover 也能读取状态 |

## 3. 会话阅读与输入 C14–C30

当前主要所有者：`crates/ui/ui-sessions`、`crates/ui/ui-message`、`crates/ui/ui-text`、
`crates/ui-composer`；runtime 权威留在 Backend／service。

| ID／对象 | 复用与重写 | NSH 路径／改造约束 | 手机／平板投影 |
| --- | --- | --- | --- |
| C14 阅读列 | A 消息事实，B 稳定行／锚点，C 虚拟视口 | virtual list + TextView／自定义行；760 基线；T04 | 自适应宽度，旋转重测且保留阅读锚点 |
| C15 用户消息 | A 原文／附件事实，C 气泡 | text／富文本、选择复制；不修改原始字节 | 可加宽到 92%，长词换行 |
| C16 附件插图／预览 | A 附件元信息，B 授权，C 预览 | 图片加载／解码／缓存适配；远端路径不是本地路径 | 点开全屏预览，取消不改草稿 |
| C17 活动折叠组 | A producer facts，B disclosure，C 行 | 按稳定 block 身份保留展开，不从文本猜身份 | 触控展开，状态说明不依赖 tooltip |
| C18 工具行 | A invocation，B 配对／执行语义，C 行 | exact invocation ID + name；T04 | 主要结果先显，长载荷详情页 |
| C19 Working 状态条 | B 真实 working 状态，C 视图重写 | 生产已有 WorkTimer／working_row 对应实现；另验预览完整结构差距，不新增重复或假进度 | 真状态才占位；与顶部状态避免重复 |
| C20 代码／diff | A source，B 安全投影，C 排版 | Markdown／TextView／DiffView 候选；保留 source copy | 代码局部横滚，diff 默认 unified |
| C21 composer | A draft schema，B draft binding，C 输入 | TextArea／输入适配；受控 revision；T01 | 贴合键盘且一次 inset，保留发送按钮 |
| C22 输入动作 | B 同源 command，C toolbar | send／stop／attach 不由按钮私自决策 | 发送常显；Return 默认换行 |
| C23 模型／thinking | A 能力选项，B 校验，C picker | 根据 backend capability 显示，不把全局设置冒充会话设置 | 短 sheet／全屏搜索选择 |
| C24 上下文环 | A usage，C 状态图 | 小图形 + 数字／名称；未知不画假百分比 | 可用数字摘要，不只靠微小圆环 |
| C25 队列 | A Backend queue，B 操作语义，C 列表 | 不另建 UI-only queue；accepted 不等于已执行 | 折叠数量与首项，详情管理 |
| C26 附件栏 | A 附件 ID，B 删除／校验，C chips | source、权限、上传状态区分；失败保留 payload | 可横滚或折叠，删除有可见入口 |
| C27 选择器 popover | B 选中值，C overlay／焦点 | anchor、topmost dismiss、focus restore；T08 | 手机 sheet，复杂选择全屏 |
| C28 模型搜索 | A 数据，B filter／selected，C input/list | 稳定 key／空态，搜索不能覆写当前模型 | 搜索框保持可见，键盘不挡结果 |
| C29 @ 文件补全 | B query／exact target，C caret overlay | 过期请求拒绝；文件 authority 在宿主；T05 | 可用输入上方结果面，不依赖鼠标 |
| C30 / 命令补全 | A command metadata，B 执行资格，C list | 现行命令语义和权限；无预览 demo command | 同一列表支持触控／硬件键盘 |

## 4. 通用表面与场景 C31–C33

| ID／对象 | 复用与重写 | NSH 路径／改造约束 | 手机／平板投影 |
| --- | --- | --- | --- |
| C31 对话框 | B 决策／close，C modal | 原生 modal／组合 Dialog；焦点约束、层叠、恢复须实测；T08 | 短确认居中／sheet，复杂表单全屏 |
| C32 场景目录 | D 预览／开发参考 | 仅组件样例或测试入口，不注册演示 URL 为产品路由 | 做响应式样例，不新增主导航 |
| C33 Toast | A 文案意图，B 去重／真实结果，C 通知 | 不把 scheduled 说成 saved；关键错误留恢复入口 | 不挡键盘／发送，不能仅短暂出现 |

## 5. 文件与子代理 C34–C41

当前主要所有者：`crates/ui/ui-files`、`crates/ui/ui-subagents`、`crates/ui/ui-syntax`、
Desktop 文件适配器和 service／store；不得将文件写入权交给 renderer。

| ID／对象 | 复用与重写 | NSH 路径／改造约束 | 手机／平板投影 |
| --- | --- | --- | --- |
| C34 文件树 | A resource ID，B canonical／stale，C tree | Tree／虚拟列表；root generation、watch 可见门禁；T05 | 独立浏览页／暂时抽屉 |
| C35 文件头 | B focused-save／dirty，C header | 与 canonical editor 相同 owner；路径可截断但可查全 | 返回／文件名／保存常显，次要项更多 |
| C36 文档源码／渲染切换 | B mode preference，C 条件 toggle | 仅 Markdown 等有渲染结果的文档；一个 buffer，不分叉草稿；代码／纯文本不设冗余切换 | 阅读与编辑权限独立于预览模式 |
| C37 常规源码与文档渲染 | A 内容／资源，B mapping，C 高亮 source／Markdown | 代码默认高亮阅读／编辑，不归入富文本预览；本地图片、链接、语言资源须另验，Mermaid renderer 不自动授权 | 源码阅读仍高亮；编辑显式进入；unified diff |
| C38 子代理列表 | A full AgentIdentity，B hierarchy，C tree/list | 不按显示名合并；独立 steer draft；T06 | 列表进入详情，返回保留位置 |
| C39 子代理详情头 | A facts，B exact target，C header | 操作指向当前真实 child，不从标题猜 target | 返回 + 身份／状态 + 必要动作 |
| C40 事实区 | A usage／receipts，B source 语义，C summary | 无真实证据不推断成功、时长或进度 | 先摘要，详细元信息可折叠 |
| C41 步骤列表 | A child history/live，B handoff，C viewport | canonical replay／producer revision；T04/T06 | 同样的虚拟化、阅读暂停与展开策略 |

## 6. 设置 C42–C52

当前主要所有者：`crates/ui/ui-settings`、`crates/ui/ui-theme`、`crates/ui-app`、
Desktop persistence 适配与 store coordinator。

| ID／对象 | 复用与重写 | NSH 路径／改造约束 | 手机／平板投影 |
| --- | --- | --- | --- |
| C42 设置导航 | A category ID，B 选择，C nav | 桌面先保持现有入口，整窗替代单独验收 | 分类列表 → 详情；宽屏可双栏 |
| C43 设置搜索 | A 文案 key，B 搜索策略，C input | 结果需保留分类／范围，不拼接翻译句子 | 搜索与结果全屏，支持返回 |
| C44 分类头 | A 文案，C 文字组合 | 结构层级优先于彩色 badge | 可换行，系统大字不裁切 |
| C45 设置页 | B SettingsState，C layout | 同一 typed intent，无第二份隐藏状态；T07 | 全屏可滚动，底部操作可见 |
| C46 设置行 | A metadata，B intent，C 控件 | 标准 switch／select／input；label 与 hit area 一致 | 横向不够转上下排列 |
| C47 外观预览 | B theme 选择，C 缩略组合，D 材质 | 实际有效模式与所选偏好分开显示 | 默认实底，支持系统主题 |
| C48 字体设置 | A 偏好，B fallback／缩放，C picker | 字体发现按端提供；不得把宿主字体误作本机字体 | 系统文字比例／可用字体优先 |
| C49 语法主题 | A 资源注册／资产，B 映射，C preview | 现 parser 含 Kit Rope／Point，非整块直接复用 | 下载／缺失／回退状态清楚 |
| C50 资源设置 | A options，B capability，C row | 客户端资源和远程开发机资源区分 scope | 不暴露不存在的本地 runtime 路径 |
| C51 快捷键 | A 命令元数据，B dispatch policy，C list | Command／Control／硬件键盘提示按平台 | 无键盘仍有显式动作入口 |
| C52 重置确认 | B scoped reset，C dialog | 说明对象与影响；durable receipt 仍走 T07 | 不因 Back／旋转重复提交 |

## 7. 场景与任务 C53–C58

| ID／对象 | 复用与重写 | NSH 路径／改造约束 | 手机／平板投影 |
| --- | --- | --- | --- |
| C53 场景 Dock | D 演示结构，C 可借用配方 | 生产 Dock 仍由 T03 所有，场景 URL 不成为产品协议 | 单主视图样例，不保存为桌面树 |
| C54 新建工作区 | A command DTO，B admission，C form | 使用当前 Backend 创建语义与错误；不复制 demo 数据 | 全屏表单，连接／目标开发机明确 |
| C55 结果摘要 | A 真实结果，C summary | 真实功能才接入，主结果不能仅剩角落计数 | 优先展示可行动的主要结果 |
| C56 错误场景 | A error facts，B retry eligibility，C recovery | 断网／拒绝／未知回执不同；未知 mutation 不自动重发 | 可恢复、保留草稿，不仅 Toast |
| C57 任务列表 | A 实际任务，B filter／authority，C list | 仅注册现有已授权能力，预览任务不造新业务模型 | 列表 → 详情，虚拟化 |
| C58 队列卡片 | A 现有 queue，B T01，C summary | 是 C25 的另一个呈现，不是另一个 queue owner | 折叠摘要／详情复用同一操作 |

## 8. Git C59–C70（条件范围）

当前生产已通过 DaemonGit → FilesSurface 接入、Shell 条件挂载与 `git-commit.v1` 注册／打开，
不再将全部行标记 D。按 [当前源码核对](../research/source-registration-2026-11-08.md#3-git-的生产组合证据)
区分已有 A/B/C 与仍开放的能力；保留 stage／unstage，不新增提交、切分支或创建 worktree 权限。

| ID／对象 | 可复用边界与 NSH 候选 | 响应式规则／门禁 |
| --- | --- | --- |
| C59 三分 inspector | 复用真实 repo identity／选择；分割＋详情重写 | 手机按对象导航，不挤三列 |
| C60 Git 模式切换 | 受控模式＋统一 segmented／picker | 窄屏明确模式选择 |
| C61 分支头 | 真实 branch／dirty 状态＋header | 长分支名可查全，不覆盖正文 |
| C62 变更分组 | 分组事实／选择策略＋虚拟列表 | 单列分组／折叠 |
| C63 变更行 | exact file resource／status＋row | 触控进入 diff，更多操作显式 |
| C64 提交区 | 当前提交动作禁用；已有 stage／unstage 不等于可提交 | 不默许提交；commit 页 restore factory 仍缺；键盘避让 |
| C65 历史列表 | revision identity／分页＋virtual list | 列表 → 提交详情 |
| C66 分支列表 | branch identity／资格＋list | 切分支属于独立写入授权 |
| C67 worktree 入口 | 精确 worktree 目标＋menu | 创建／删除另走功能门禁 |
| C68 上下文弹层 | 同源 command＋context menu | 长按只是增强，有更多入口 |
| C69 提交比较 | exact revisions＋选择／diff | 默认 unified，宽屏可并排 |
| C70 只读 diff | source／hunk identity＋DiffView 候选 | 只读不等于禁用，保留选择／复制 |

## 9. 清单之外但阻塞完整替代的能力

| 能力 | 当前入口 | NSH 改造要求 |
| --- | --- | --- |
| 终端 | `crates/ui/ui-terminal`、`apps/octarium-desktop/src/workspaces/terminal` | 复用 PTY／Alacritty 语义，重写 grid／selection／IME／键盘；T09，独立硬门禁 |
| 多窗口／原生菜单 | `crates/ui-app`、`apps/octarium-desktop` | action 同源、原生关闭事务、每窗偏好 fan-out，不移植 `Entity` |
| 连接／离线／重连 | `apps/octarium-client`、`crates/transport` | T10；手机后台恢复、浏览器传输不是换皮自动获得 |
| 图片／剪贴板／附件选择 | text／composer 与平台适配器 | 本机／宿主资源权限分开，移动平台 API 和上传协议实测 |
| 可访问性／测试 | 各 UI feature 与现有测试 | 重用测试语义，不直接复用 GPUI harness；真实系统树另验 |

每批实现必须列出：复用符号、提取位置、重写 view、平台差异、原测试意图、新端证据。
矩阵不以“组件已存在”替代对实际键盘、焦点、生命周期和性能的验收。
