# NSH 页面、组件与交互开发清单

[迁移入口](README.md) · [当前状态](current-status.md) · [阶段门禁](implement.md) · [UI 契约](../../spec/ui/README.md)

状态：**当前**开发导航。条目基线：2026-11-12；导航整理：2026-11-13。
本页保留稳定任务编号、owner 和验收要求；具体行状态尚未按 11-13 全部源码重新核定。
后续实现进展先看 [当前状态](current-status.md)，领取任务时复核对应 owner，不把旧行状态或历史 PASS 当作当前结果。
本轮只整理文档，不新增完成项或业务权限。

## 使用与更新

- `implement.md` 仍是阶段／发布门禁唯一权威；本页维护页面树、交互缺口、owner、依赖和逐项验收。
  C01–C70 用于查漏，历史 handoff／测试数字不能直接更新本页完成度。
- 状态列：**已挂载／待验**（存在入口但任务闭环未签收）、**部分／待补**、**待接入**、
  **条件／待决定**。这里是任务进度，不替代文档的当前／历史／提案分类。
- 顺序建议：**A** 基础与数据安全／原生阻塞；**B** 在依赖满足后补完整任务链；
  **C** 后续范围或条件能力。不是工期承诺；交互细节和新增产品能力不能由执行者自行扩权。
- Owner 是代码职责，不是人员指派。每次领取任务记录负责人、实际依赖、源码基线、平台范围；
  未领取前负责人均为待分配。表中的依赖是前置能力，不表示依赖项所有验收必须串行完成。
- 每项从“待验”改成已验收，须补交付记录和证据：源码／dirty 基线、NSH 解析版本、平台与输入方式、
  实际命令／步骤、结果、日志／截图、未执行项。实现、headless、原生和发布分别签收；无证据不勾完成。
- 用户于 2026-11-12 明确的文件模型见[文件呈现契约](../../spec/ui/file-presentation-contract.md)：
  **语法高亮代码是常规源码视图；只有 Markdown 等有独立渲染结果的文档才提供源码／预览切换。**

## 页面派生树

节点括号内是任务前缀；页面可按空间投影，不是 URL 路由或新增导航授权。
文件、终端、子代理是工作区对象，不是某个父会话的附属数据。

```text
Octarium
├─ 应用外壳／工作区（SH）
│  ├─ 标题栏、侧栏、项目组、添加项目、工作区选择／独立创建
│  ├─ 主内容区
│  │  ├─ 会话（SES）
│  │  │  ├─ tabs／新建／历史列表 → 会话阅读
│  │  │  ├─ 消息 → 工具／Thinking／代码／图片详情
│  │  │  ├─ Composer → Agent／Model／Thinking／补全／附件／上下文用量（CMP）
│  │  │  └─ 权限／队列／恢复／扩展请求／关闭
│  │  ├─ 文件（FIL）
│  │  │  ├─ 代码／纯文本 → 常规源码阅读／编辑
│  │  │  ├─ Markdown → 同一 buffer 的源码 ↔ 渲染预览
│  │  │  └─ 保存／磁盘检查 → 冲突／删除／重新创建／安全关闭
│  │  └─ 终端（TER）→ 启动／附着／输入／恢复／结束进程确认
│  ├─ 辅助面板
│  │  ├─ 文件树（FIL）→ 打开／聚焦 canonical 文件
│  │  ├─ 子代理（SUB）→ 详情／真实对话／输出／证据
│  │  │  └─ 独立阅读面板／指定目标后续指令
│  │  └─ Git（GIT）→ 状态／历史 → 提交文件／只读 diff
│  │     └─ 分支／worktree／上下文只读浏览（条件项，不含写入）
│  └─ 分栏／激活／安全关闭／布局恢复
├─ 设置（SET）
│  ├─ 分类导航／分类搜索
│  ├─ 外观、字体、代码高亮、语言
│  └─ 本页重置／保存状态／失败重试
├─ 跨页面控件与生命周期（UX）
│  └─ 菜单／弹层／确认／空错态／命令反馈／共享命令与快捷键／IME／焦点／可访问性／退出
└─ 平板／手机／Web 投影与发布（PLT）
   └─ 列表 → 主页面 → 辅助详情；返回／软键盘／旋转／后台恢复
```

## Owner 与契约路线

| 简称 | 实现职责与读取入口 | 关键行为依据 |
| --- | --- | --- |
| Client | [NSH App](../../../apps/octarium-client/src/nsh/README.md)：装配、导航、窗口、IPC 与开页 | [工作区契约](../../spec/workspace/README.md)、[布局](../../spec/ui/ui-layout-contract.md) |
| Sessions | [ui-sessions](../../../crates/ui/ui-sessions/README.md)：单一会话 custody、草稿、Composer、权限与命令 | [会话契约](../../spec/sessions/README.md) |
| Message / Text | [ui-message](../../../crates/ui/ui-message/README.md)、[ui-text](../../../crates/ui/ui-text/README.md)：投影与原文阅读 | [Markdown](../../spec/ui/markdown-rendering-contract.md) |
| Files / Syntax | [ui-files](../../../crates/ui/ui-files/README.md)、[ui-syntax](../../../crates/ui/ui-syntax/README.md)：canonical buffer／Git 只读／语法 | [文件呈现](../../spec/ui/file-presentation-contract.md)、[语法绑定](../../spec/ui/syntax-resource-binding-contract.md) |
| Subagents | [ui-subagents](../../../crates/ui/ui-subagents/README.md)：观察、子历史、详情；Sessions 负责请求 custody | [子代理契约](../../spec/sessions/subagent-observation-contract.md) |
| Terminal | [ui-terminal](../../../crates/ui/ui-terminal/README.md)：原生终端 leaf／controller；Client 接 PTY seam | [PTY／Dock](../../spec/workspace/workspace-dock-snapshot-contract.md) |
| Settings | [ui-settings](../../../crates/ui/ui-settings/README.md)：四类页面、偏好与 worker；Client 注入 opener | [客户端持久化](../../spec/workspace/client-preference-persistence-contract.md) |
| Shared | [ui-theme](../../../crates/ui/ui-theme/README.md)、[i18n](../../../crates/i18n/README.md) 与各 feature | [共享控件](../../spec/ui/ui-controls-contract.md)、[样式](../../spec/ui/ui-style-system.md) |

下面每项的“交互／缺口”是开发目标，“当前”是源码观察；两者不得混写。
每个 ID 继承本页证据规则和对应阶段门禁，表中验收是额外的最小检查，不是完整测试替代物。

## Shell、工作区与面板

| ID／顺序 | 页面／组件与当前状态 | 交互／具体缺口 | Owner；依赖 | 最小验收 |
| --- | --- | --- | --- | --- |
| UI-SH-01／A | 标题栏、项目导航：已挂载／待验 | 侧栏、项目折叠、工作区选择、系统文件夹添加项目；补加载／空态／失败／重复操作反馈 | Client；UX-01、UX-04 | 选择真实目录后注册项目与首个工作区；不冒充任意新工作区创建；IME 时不偷换对象；失败保留上下文 |
| UI-SH-02／A | 会话 tabs／双 pane：已挂载／待验 | 激活／关闭第二栏、调整宽度；重复选择另一栏已有会话时聚焦，不复制 Composer | Client + Sessions；UX-04 | 窄窗和分栏切换保留草稿、焦点、阅读锚点；键盘可替代拖拽 |
| UI-SH-03／A | 安全关闭：部分／待补 | 会话 tab 关闭、工作区关闭、未保存／拒绝／取消；区分隐藏、释放观察与破坏性关闭 | Client + Sessions / Files；SES-07、FIL-04、UX-05 | 关闭前准入；取消不丢数据；旧关闭事务不能移除同 key 新实例 |
| UI-SH-04／B | Dock／恢复：部分／待补 | 当前两会话 pane 不等于任意文件／终端自由分屏；补布局、激活、unknown leaf 与恢复 | Client + feature owners；SH-03、UX-05 | 重开恢复身份与 buffer；手机投影不覆盖桌面树；未支持项不伪恢复 |
| UI-SH-05／A | 连接与重连反馈：部分／待补 | 显式重连、重新观察与快照；区分断开、拒绝、过期与命令结果未知 | Client；UX-02 | 新 epoch 不继承旧命令资格；不重发发送／保存／停止等 mutation |
| UI-SH-06／B | 独立新建工作区：部分／待补 | Add Project 已注册首个工作区；独立表单未挂载，接既有 `register_workspace` 的精确项目／目录／名称与 admission，不扩展成 worktree 创建 | Client + service；SH-01、SH-05、UX-02 | 按当前 API 允许范围验目标、重复／拒绝／断开；取消不创建；未知结果不重发；未支持形态明确禁用 |

## 会话、阅读与生命周期

| ID／顺序 | 页面／组件与当前状态 | 交互／具体缺口 | Owner；依赖 | 最小验收 |
| --- | --- | --- | --- | --- |
| UI-SES-01／B | 历史会话：待接入 | 历史列表、打开、加载更多；当前 tabs 只反映已观察会话，不冒充历史浏览器 | Sessions + Client；SH-05 | 精确打开目标、分页去重、空错态；前插历史保留阅读锚点 |
| UI-SES-02／A | 消息与滚动：已挂载／待验 | 用户／助手、工具配对、Thinking／活动折叠、真实 Working、跟随／暂停 | Message / Text + Sessions；UX-04 | 长流、前插、改宽、折叠后身份与锚点稳定；不编造状态／进度 |
| UI-SES-03／A | 原文、代码、图片阅读：部分／待补 | 原文 Copy 与可见文本选择分开；图片弹层、安全链接、长代码／表格 containment | Text + Message + Client；UX-01、FIL-05 | 原始 payload Copy 精确；原生跨块选择／焦点另验；未授权内容不执行／加载 |
| UI-SES-04／A | 权限卡片：已挂载／待验 | 只显示 Backend 提供的选项，精确对象响应；待处理／已响应／过期反馈 | Sessions；SH-05、UX-02 | 两客户端、断线、旧 grant／epoch 不串；不新增永久允许选项 |
| UI-SES-05／B | 队列：部分／待补 | 已有状态展示；补指定项编辑／删除／归还及恢复动作，不另建 UI queue | Sessions；CMP-01、SH-05 | 指定 item／receipt 操作；失败保留 payload；恢复与 ACK 不重复导入 |
| UI-SES-06／B | 重命名、扩展回复、输入投递模式：待接入 | 显式作用于指定会话／请求；投递模式不等于多一套执行队列 | Sessions；CMP-01、UX-02 | 真实类型化动作；扩展回复不冒充普通发送；过期请求拒绝 |
| UI-SES-07／A | 会话关闭／恢复：待接入 | 接回关闭 preparation、确认、取消／拒绝和资源释放；不靠移除 tab 完成 | Sessions + Client；UX-05 | 排队／capture／prepared 断开与旧 token 均隔离；草稿不因隐藏丢失 |

## Composer

| ID／顺序 | 页面／组件与当前状态 | 交互／具体缺口 | Owner；依赖 | 最小验收 |
| --- | --- | --- | --- | --- |
| UI-CMP-01／A | 输入、发送、停止与草稿：已挂载／待验 | 当前 Enter 换行、显式 Send；保持 edit FIFO／ACK、持久草稿、失败保留，不在视觉改造时改键位 | Sessions；UX-04、UX-05 | 中文／日文 composition 不误发；拒绝／busy／未知结果不清空新编辑或自动重发 |
| UI-CMP-02／B | Agent／Model／Thinking：已挂载／待验 | 广告驱动选项；选择 Agent 创建对应新会话，Connect／Retry 真实可用 | Sessions + Client；SH-05 | 新建与项目默认 Agent 更新遵守原子意图；过期选项不提交 |
| UI-CMP-03／B | 补全：部分／待补 | Agent `/` 已有；补应用级 `/` 与 `@` 文件补全；确认建议是插入，不是执行／发送 | Sessions + Files / Client；CMP-01、FIL-01 | 精确 caret/query／target；取消保留输入；过期查询拒绝，路径权限不绕过 |
| UI-CMP-04／B | 附件：部分／待补 | 已有图片 metadata／逐 occurrence 移除；补导入、校验、失败反馈及真实发送链 | Sessions + Text + Client；CMP-01、UX-01 | 编码／解码／权限边界有界；取消不改草稿；失败保留原始 payload 与 occurrence |
| UI-CMP-05／B | 上下文用量：待接入／数据能力待核对 | 当前无用量控件；只展示目标会话实际提供的 token／context 事实、范围与时效，不把子代理 Context metadata 或估算值当实际用量 | Sessions + Message；CMP-02、UX-02 | 数据缺失／部分／过期可辨；单位与分母来源明确；无真实数据不画假百分比或进度 |

## Files

这里的源码高亮是正常文件体验，**不是富文本预览功能**。以
[文件呈现契约](../../spec/ui/file-presentation-contract.md)为准。

| ID／顺序 | 页面／组件与当前状态 | 交互／具体缺口 | Owner；依赖 | 最小验收 |
| --- | --- | --- | --- | --- |
| UI-FIL-01／A | 文件树与 canonical 打开：已挂载／待验 | 展开／折叠／刷新／打开；从树、链接、恢复入口复用同一 buffer | Files + Client；SH-05 | 真实目录/watch 失败可见；别名去重；stale root 与旧请求不打开另一工作区 |
| UI-FIL-02／A | 常规源码阅读／编辑：部分／待补 | 当前为普通 multiline input；接入 retained 高亮源码面、语言／主题与真正同步的编辑能力；代码／纯文本不提供 Preview 开关 | Files + Syntax；FIL-01、SET-04、UX-04 | Rust／TS／JSON 等直接打开即为正常源码高亮；未知语言可编辑；源字节、undo、selection、IME 不因着色改变 |
| UI-FIL-03／A | Markdown 源码／渲染预览：部分／待补 | 当前通用 Source/Preview bar 改为只对有渲染结果的文档提供；Markdown 从同一 pending buffer 渲染，不分叉草稿 | Files + Text；FIL-02 | 编辑未保存 Markdown 后双向切换；source undo／dirty／selection 保留；代码文件无冗余模式栏 |
| UI-FIL-04／A | 保存、磁盘检查、冲突、安全关闭：部分／待补 | 已有 Save／Check disk／冲突／recreate；补 App Cmd-S、明确反馈及完整关闭链 | Files + Client；FIL-01、UX-02、UX-05 | 保存中继续编辑、外部改写、删除／重建、失败／未知保存不丢数据或重放 |
| UI-FIL-05／B | Markdown 链接／锚点／图片：待接入 | 接授权文件 host、真实 heading 导航、受限异步图片；Mermaid 保持代码，专用渲染另定范围 | Files + Text + Client；FIL-03、UX-01 | 原相对目录和 workspace authority；stale owner 拒绝；不自动远程请求／执行内容 |
| UI-FIL-06／B | 语法资源与语言绑定：部分／待补 | service／highlighter 存在；补每文件 binding、已接受资源／主题和持久语言 override 的源面接入 | Syntax + Files + Settings；FIL-02、SET-04 | exact source／edit revision／incarnation／grammar 拒绝旧结果；失败保留 accepted registry；换主题不重置文本 |

## 子代理

| ID／顺序 | 页面／组件与当前状态 | 交互／具体缺口 | Owner；依赖 | 最小验收 |
| --- | --- | --- | --- | --- |
| UI-SUB-01／B | 层级、详情、步骤与证据：已挂载／待验 | 选择、展开、Inspect／Refresh；区分真实 facts、canonical/live 阅读和有界 returned evidence | Subagents + Sessions；SES-02、SH-05 | exact child identity 不按名字合并；无证据不推断进度；有界输出不冒充完整对话 |
| UI-SUB-02／B | 工作区浏览／独立子会话面板：待接入 | 找目标、打开／聚焦独立阅读对象，返回保留列表位置 | Subagents + Client + Sessions；SUB-01、SH-04 | 重复打开聚焦同对象；关闭阅读不停止 runtime；不借父会话权限伪装 child |
| UI-SUB-03／B | Steering 后续指令：待接入 | exact-target 独立草稿与明确发送；区分已派发、已接受、拒绝和未知 | Subagents + Sessions；SUB-01、CMP-01、UX-02 | 目标／lease／epoch 变化拒绝旧意图；断开不丢草稿、不对未知结果直接重发 |

## 终端与 Git

| ID／顺序 | 页面／组件与当前状态 | 交互／具体缺口 | Owner；依赖 | 最小验收 |
| --- | --- | --- | --- | --- |
| UI-TER-01／A | 原生终端：已挂载／待验 | Start／Attach、grid／输入／滚动／resize、真实 Agent 状态；不能因旧 handoff 未挂载而重做入口 | Terminal + Client；SH-05、UX-04 | 真实 PTY／控制键／IME／选择／尺寸／a11y；已有 retained replay 不误报永久 gap |
| UI-TER-02／A | 恢复观察与结束进程：部分／待补 | Resume／错误；关闭 tab 只退出展示，终止进程单独确认、取消优先 | Terminal + Client；TER-01、UX-02 | 隐藏／断开不 kill；精确目标结束；旧关闭不作用于新进程，未知结果不重发 |
| UI-GIT-01／B | 只读状态／历史／提交 diff：已挂载／待验 | Observe、变更分组、选提交及文件、只读 diff；补长列表／过期／空错态 | Files / Git + Client；SH-05、UX-02、UX-04 | immutable revision/file fence；失败保留并标 stale；宽窄屏可读可复制 |
| UI-GIT-02／C | Git 写操作：条件／待决定 | 当前 NSH 不挂载 stage／unstage／commit／checkout／worktree 写动作；核对历史已授权范围后另行签收 | Files / Git + service；GIT-01、独立权限决定 | 历史 stage／unstage 不证明当前可用；禁用 commit 不解锁；新增写能力须先批准 |
| UI-GIT-03／C | 分支／worktree／上下文只读浏览：条件／待接入 | snapshot 有 branches／worktrees／remotes，但当前只显示 HEAD／路径组；先核对只读能力与范围，再接列表、精确目标／revision 比较和合资格菜单 | Files / Git + Client；GIT-01、范围确认 | 空错／过期与目标身份明确；不把 checkout、创建／删除、fetch／push 藏入浏览入口；缺能力不造假数据 |

## 设置

| ID／顺序 | 页面／组件与当前状态 | 交互／具体缺口 | Owner；依赖 | 最小验收 |
| --- | --- | --- | --- | --- |
| UI-SET-01／B | 分类导航／搜索：已挂载／待验 | 四页导航、按分类名搜索、返回工作区；不是全设置项搜索 | Settings + Client；UX-04 | 搜索不改偏好／自动选另一分类；长中英文、窄屏与键盘可用 |
| UI-SET-02／B | 外观：已挂载／待验 | Light／Dark／System、强调色预设；选中偏好与有效外观分开 | Settings + Shared；SET-06 | 系统变化和重开保持正确；无能力时不宣称材质／透明可用 |
| UI-SET-03／B | 字体：已挂载／待验 | Unified／UI／Terminal／File 的字体族输入、Apply、System／Inherit；当前无字体列表或字号页 | Settings + feature owners；SET-06、UX-04 | requested/resolved/fallback 诚实；阅读、终端、文件均应用；改字体不丢编辑状态 |
| UI-SET-04／A | 代码高亮／语法资源：部分／待补 | 已有浅／深色主题 ID、Default；补资源目录／catalog、导入／重载及源编辑器绑定 | Settings + Syntax + Client；SET-06 | 无资源能力不画假按钮；非法资源保留 accepted；主题改变影响常规代码源面而非仅 Preview |
| UI-SET-05／B | 语言：已挂载／待验 | System／中文／English，响应式更新；不新增缺少能力的无障碍设置页 | Settings + i18n；SET-06、UX-04 | 切换不丢输入、不重发命令；长短文案与选择器／错误文案同步 |
| UI-SET-06／A | 本页重置／落盘／退出：部分／待补 | 只重置当前页；pending／saved／failed 与 eligible Retry；补 App coordinator／退出协同 | Settings + Client + store；UX-05 | scheduled 不冒充 durable；离开页不冒充落盘；失败保留 intent，关窗沿用共享期限 |

## 共享交互、原生与平台

| ID／顺序 | 页面／组件与当前状态 | 交互／具体缺口 | Owner；依赖 | 最小验收 |
| --- | --- | --- | --- | --- |
| UI-UX-01／A | 菜单、补全、弹层、确认：部分／待补 | topmost dismiss、取消优先、焦点回触发器、锚点失效；图片 modal 同样遵循 | Shared + 各 feature；无新增业务能力 | 嵌套 Esc／Back 只关顶层；键盘／触控可达；销毁后不派发到旧对象 |
| UI-UX-02／A | 空错态与命令反馈：部分／待补 | 区分加载／无内容／断开／拒绝／过期；submitted／accepted／completed／failed／unknown | 各 feature + i18n；现有 typed receipts | 保留上下文和真实下一步；unknown 不显示成可自动重试的失败 |
| UI-UX-03／A | 可访问性与外观：部分／待补 | 名称、role、selected／expanded、非纯颜色状态；高对比、大字与减少动态效果 | Shared + 各 feature；UX-01 | 原生辅助技术与完整键盘任务路径，不用 headless 树冒充 OS 通过 |
| UI-UX-04／A | IME／焦点／布局连续性：部分／待补 | composition、caret、菜单、导航／切页／改宽、软键盘；保留稳定输入宿主 | Client + 所有输入 owner；布局契约 | 中文／日文和硬键盘；不误发、不丢新编辑、不抢焦点；真实窗口／设备证据 |
| UI-UX-05／A | 草稿、文件、设置、布局退出：部分／待补 | 统一安全退出协调，分清普通隐藏、view 销毁、显式丢弃与持久资源释放 | Client + 各持久化 owner；既有共享 writer／期限 | 关窗／退出／重开、失败／超时／取消；不靠 Drop 假定保存成功，不引入第二写者 |
| UI-UX-06／A | 共享命令／快捷键路由：部分／待补 | Domain 已有 command/default/context 规则，但生产共享路由未接；接 Client 安装与 feature dispatch、平台提示和无键盘显式入口，不等于新增快捷键设置页 | Client + 各 feature + Domain；UX-01、UX-04 | 全局／文本／终端／文件树上下文不抢键；IME 不误发；平台 Command／Control 正确；用户覆盖编辑／持久化尚未交付，不画成可用 |
| UI-PLT-01／A | 响应式投影：部分／待补 | 手机列表→会话→辅助详情；平板收放栏；设置分类→详情；代码阅读仍是高亮源码 | Client + features；SH-02、UX-04 | 断点、短屏、旋转、安全区、大字；保留对象、草稿、滚动和桌面树 |
| UI-PLT-02／C | 远程／移动／Web：条件／待接入 | 复用远程计划的认证／网络／恢复，不造另一套后端；未支持终端明确说明 | Client + remote owners；[远程任务](../11-10-quic-direct-remote/tasks/00-index.md)、PLT-01 | 真机／浏览器、凭据／挂起／断线；本机 socket 不冒充远程安全交付 |
| UI-PLT-03／A | 性能基线：待补证据 | 长流、长文件、多面板／diff／终端同时存在的 CPU／内存／滚动／输入延迟 | 各 owner；可重现数据集与机器基线 | 记录 profile、NSH 版本、字体、流速、预算与实测；无测量不判通过 |
| UI-PLT-04／C | 各端打包／发布：条件／待验 | 分平台功能范围、构建、安装／更新／签名与发布门禁 | 发布 owner + Client；[发布门禁](implement.md#6-发布门禁每端独立签收) | 每端独立签收；源码／check 通过不等于全端可安装／可发布 |

## 建议执行批次与阶段映射

这些是建议的切片顺序，不是人员／工期承诺，也不新增独立后端工作。
原生、IME、响应式和失败路径随每个切片验证，不留到最后统一补测。

| 批次 | 任务组合 | 对应阶段与退出关注点 |
| --- | --- | --- |
| 1：先修基础与文件模型 | FIL-01～04／06、SET-04、UX-01～06；并行验证 TER-01／02 与长会话 | P1／P2：普通代码无需 Preview 即高亮；安全保存、输入连续性与原生阻塞有证据 |
| 2：会话完整任务链 | SES-01～07、CMP-01～05、SH-01～03／05～06、PLT-01 | P3：浏览→打开→发送／权限／队列→关闭／恢复；跨尺寸不丢状态 |
| 3：工作区协作与恢复 | SUB-01～03、SH-04、FIL-05、SET-01～06 | P4：子代理观察→独立阅读／后续指令；文件富文档能力、设置与布局安全落盘 |
| 4：条件范围及分平台交付 | GIT-01～03、PLT-02～04 | P5／P6：写权限与支持范围另签收；各端安全连接、性能、安装和发布证据独立 |

## 历史矩阵查漏与范围

- C24 → CMP-05；C51 → UX-06（共享命令路由不是一个已交付的快捷键设置页）；C54 → SH-06。
- C66～C69 → GIT-03，属于条件只读浏览／比较；GIT-02 独立跟踪写权限，不能混成“浏览即获准写入”。
- C32／C53 为开发演示，不新增产品导航；C55／C56 结果／错误反馈归 UX-02 及各具体任务。
- C57 任务列表没有据此新建业务页：先核对真实已授权任务能力；没有 owner／协议／产品范围前保持条件／暂缓，
  不从演示场景生成任务业务模型。C58 仍是 SES-05 的同一 queue，不新增第二所有者。

## 证据与范围决定

本次只建立清单及文件呈现规则，**没有新增任何功能完成或验收回执**。
既有验证失败、未执行项仍按各实际记录保留；不复制旧 PASS 数字认证本页。

待产品／平台进一步决定：首发端与移动子集、完整 Dock 的交付范围、Git 写操作范围、
Markdown 之外的专用渲染器、远程终端支持。未决定前标为条件项，不交给模型自由发挥。

每项后续交付在[记录](history/records.md)追加 `UI-…` ID、实际范围和证据链接，并在本页更新状态；
若一项只有 headless 或只通过某个平台，状态需写清该范围而不是笼统“完成”。
