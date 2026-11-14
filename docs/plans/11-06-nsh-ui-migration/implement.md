# 分阶段实施、验证与发布门禁

状态：**当前**门禁。进展汇总见 [current-status.md](current-status.md)；下文阶段记录不表示本次重新验收。

状态：P0-B 的 Backend 前置切片已实施并记录定向证据；NSH 已迁回现有 client 并接管默认
`octarium-ui` 入口，GPUI 回退 executable 已移除。当前按用户最新要求直接替换 GPUI 强耦合实现，
保留原 UI 业务／阅读行为并用 NSH 等价抽象接替；不长期维护两套产品，也不以删功能代替移植。
当前 workspace 使用 crates.io NSH `0.5.0`，版本／默认 feature 定义集中在根
`[workspace.dependencies]`，client 与 `ui-text` 统一继承，精确解析以 lockfile 为准。
此前 `0.4.0` 的批准、API 试验与 git revision 记录保留为历史证据，不据此选择当前 API。
用户已澄清视觉参考为原计划的
Modern preview（`docs/previews/modern.html`）；统一 tokens 与 native 配方已进入实现。
已实现切片不代表完整 NSH／原生／多端验收通过，每项分别记录实现与验证证据。
各阶段是依赖顺序，不是工期承诺；原生终端、材质与多端打包结果未知，不能按组件数估算完成比例。

## 当前任务入口

逐项开发跟踪见[UI 页面／组件／交互清单](ui-development-backlog.md)：包含页面树、当前挂载状态、
具体缺口、owner、依赖、建议顺序与最小验收。该清单引用本页门禁，不另建阶段／发布标准。
本页早期路径、试验和历史计数保留其原语境；继续开发以当前源码和有效契约为准。
2026-11-12 文件模式澄清已采用：[常规高亮源码与可选文档预览](../../spec/ui/file-presentation-contract.md)。
代码高亮不是富文本 Preview，当前普通输入＋通用切换的实现差距列为 UI-FIL-02／03／06。

## 1. 阶段与退出条件

### P0 — 锁定基线与边界

已补 [2026-11-08 部分基线](research/baseline-2026-11-08.md)：当前源码／工具链已实测，
历史注册映射仅文档级核对；另补 [当前生产源码注册核对](research/source-registration-2026-11-08.md)，
纠正 Git／Working 旧映射。[T01–T10 回归证据](research/behavior-evidence-2026-11-08.md) 已实际执行 22 项代表性测试，
全部通过；不是完整覆盖率或 NSH 原生证明。性能、首发范围、完整测试与原生证据仍未齐备，以下不据此整项勾选。

- [ ] 记录 Octarium commit／dirty diff、NSH 精确版本／源码、工具链和目标 OS；核对当前远程重构进展。
- [ ] 保存生产任务路径、原测试、失败／ignored、原生待验项和 C01–C70 的注册状态。
- [ ] 确定首发范围：桌面功能等价要求、手机／Web 子集、是否需要真实桌面穿透材质。
- [ ] 在当前 GPUI 与预览记录真实内容的时间／内存／CPU／滚动／首屏基线；
  明确数据集、机器、字体、图像数量、流速和测量方法，再定每端性能预算。
- [ ] 决定中立状态的实际归属；不新建与旧计划重叠的远程、文件、Git 或终端服务任务。

退出：有可追踪的范围表、依赖图、当前失败清单和性能预算；提案数值不混写成生产契约。

### P0-B — 会话 Backend 职责收敛（GPUI／NSH 共用前置工作）

目标：减少“Backend 已持有业务状态，但后续推进或清理仍依赖某个 UI controller 存活”的流程。
执行、启动／停止、真实队列调度、历史和设置校验已经由 Backend 所有，不重复迁移。
业务状态归 `service`／`sessions`，daemon 提供认证连接身份与断线信号，`api`／`wire` 负责协议；
不是把 `ui-sessions` 整体搬入 daemon 可执行程序。对应 [行为复用](design/behavior-reuse.md) T01／T02／T03／T10。

| 顺序 | 切片／当前所有者 | Backend 边界与验收 | 进度 |
| --- | --- | --- | --- |
| B01 | 关闭准备生命周期；`controller/authority/close.rs` | 连接持有未提交 preparation；断线撤销其 fence，不自动关闭、不复活已拒绝 prompt。覆盖排队／等待 capture／已准备时断线、异连接不能 finish、旧 token 与重连隔离、已开始执行的 commit 继续 exact release。本地非连接调用保留原语义。 | 已实现；定向通过，全量门禁未绿（见下） |
| B02 | 队列恢复消费权；`controller/authority.rs::adopt_late_recoveries` | 明确多客户端 claim／稳定 transfer identity／匹配 ACK／断线重领；两客户端不同时导入。跨崩溃不丢不重复还需持久导入凭证或 Backend inbox，不能只加 claim 就宣称 exactly-once。 | B02-a 与同一客户端 namespace 的 B02-b 已实现、定向通过；独立客户端共享证明及未导入 Backend ledger 跨重启仍开放，全量门禁未绿（见下） |
| B03 | 权限 consumer 生命周期；`domain` guard 与 `RemoteBackend` grant | 最后一个真实响应者退出时撤销远端资格，重新获取使用新 epoch；连接仍在但 controller 失效、两客户端、断线／重连、旧决定均需测试。不得自动批准。 | 已实现；定向通过，全量门禁未绿（见下） |
| B04 | 输入投递策略；`input_policy.rs` | 评估共享纯策略或 Backend availability projection，最终命令仍独立校验；用户模式和草稿槽留 UI。 | 已评估：保留现有纯 UI 策略；定向 6 项通过，不新增 Backend projection（见下） |
| B05 | 补全与切换 agent；`panel/completion.rs`、`panel/settings/agent.rs` | `/` 发现允许启动 runtime；项目默认 agent 更新／新会话创建必须原子化。由 Backend 高层意图拥有完整流程，保留客户端呈现和旧结果过滤。 | 已实现；service／store／UI／真实 socket 定向通过，全量门禁仍单独记录（见下） |

B01 的断线与 commit 以 service 的执行准入为界：仍排队／等待 capture 的 commit 可被撤销；
已经进入执行的原始 commit 不因 EOF 取消。清理不能依赖公共 command 队列的空位、UI 重试或结果成功送达。
本切片只处理会话关闭，不将 workspace release 或普通 mutation 隐式变成可撤销工作。

保留客户端：面板／Dock／焦点／滚动／折叠、本地草稿与失败载荷合并、文件／剪贴板导入与预览、
用户确认、snapshot cursor／旧结果过滤／重订阅、原始回执观察、渲染预算与缓存回收。
B02 中 flush editor、选择草稿槽和合并文本／每个图片 occurrence 也必须留客户端。

退出：每项先有 service 确定性测试，再有真实 socket（fixture agent）断线／多客户端证据；
更新适用契约和 crate README。未执行项继续开放；不把 B01 完成写成 B02／B03 或 NSH 已完成。

#### 已批准的产品决定（2026-11-08）

用户批准此前列出的三项决定：

- B02 允许未发送文本、原始编码图片及导入凭证在客户端本地持久化。
  payload 与 receipt 必须同事务提交，提交成功才 ACK；保留／清理沿用已接受的生命周期规则。
  普通面板关闭、controller 替换、workspace release 不视作丢弃草稿；发送后清空 payload 不得抹掉防重复凭证。
  先实现同一本地 namespace 的重建／进程重启恢复，不隐式开启跨客户端同步或共享。
  Backend 重启前未被客户端导入的 ledger 载荷仍需单独持久 custody，不能据此标记为已保证。
- `/` 补全发现可以启动 runtime，执行由单一 Backend 高层意图持有。
- 更新项目默认 agent 与创建新会话必须原子化；不得用两次独立提交加补偿冒充原子事务。

批准不是验收证据；以上持久化及 B05 功能仍须分别完成故障、重启与真实连接验证。

实现与验证记录（B01–B05，含日期、证据与当时未完成项）见 [records.md](history/records.md)；
本节只保留阶段范围、边界与退出条件。

### P1 — 高风险试验与响应式原型

NSH 固定版本，正式入口不启用 GPUI UI feature。早期隔离脚手架已搬入现有 client，
[`src/nsh.rs`](../../../apps/octarium-client/src/nsh.rs) 与
[`src/nsh/`](../../../apps/octarium-client/src/nsh/README.md) 是当前实现 owner，
不再保留 `octarium-ui-nsh` package、独立 workspace 或第二个应用。`crates/<crate>/` 扁平原则不变。
默认 `octarium-ui` 启动 NSH；历史上的 `octarium-ui-gpui` 临时回退已移除，
不再是当前可运行入口。
原生入口／文本／权限／transcript 的逐切片记录已移入 [records.md](history/records.md)，保留各切片交付时的
历史状态；其中独立 lockfile、attach-only、旧文件路径和 GPUI 默认入口的结论已由正式入口迁移取代。

各 P1 切片的实现与验证记录见 [records.md](history/records.md)；下列门禁仍以实际证据为准。

- [ ] 真实 Backend 会话：可变高虚拟 transcript、streamed Markdown／工具行、composer。
- [ ] 输入／IME：中日文 composition、Enter／Shift+Enter、触屏 Return、硬件键盘、拒绝／busy。
- [ ] 同一数据集实现 Compact／Medium／Expanded／Wide；反复旋转／缩放／开关辅助面板，
  保留 draft、scroll anchor、selection、queue、文件 buffer 和 exact child target。
- [ ] overlay：嵌套 modal／popover／sheet、焦点限制、topmost Esc／Back、恢复触发器与失效锚点。
- [ ] Dock：unsaved close、取消／拒绝、同 key 替换后旧 close、unknown leaf／saved-slot restore。
- [ ] 文件（UI-FIL-01～06）：代码／纯文本采用常规源码阅读／编辑，支持的代码直接高亮；
  Markdown 才切换同一 buffer 的源码／渲染预览。验证 save-inflight-edit、冲突、canonical alias，
  不能把只读 Code preview 冒充正常高亮编辑器，或只有静态 Editor demo。
- [ ] 终端：独立原生 grid／IME／输入／resize 小试验，明确 renderer 路线和功能差距。
- [ ] 材质：窗内背景与真实桌面穿透分开；macOS 原生宿主验证，GPUI 嵌入不计材质通过。
- [ ] 手机连接至少一个受控开发机：网络断开／恢复、后台挂起、凭据／权限失败可理解。
  远程安全 lane 尚未交付时可做受控测试适配，但不能据此开放公网或发版。

退出：以下“硬问题”各有通过证据或获批准的缩小范围：IME、滚动身份、close 前置准入、
文件保存、移动键盘与导航、远程认证／恢复。完整桌面替代还必须有终端方案。
材质失败可降级实底；不能降级身份、保存安全或 uncertain receipt 语义。

### P2 — 中立策略与 tokens 提取

首批抽象分离的实现与验证记录见 [records.md](history/records.md)。

- [ ] 按 [11-11 最简边界设计](design/client-ui-ownership-boundary.md) 收敛 client 与 UI crates：
  client 仅装配／连接／IPC，feature 拥有 worker／状态／NSH view，删除浅层 crate 与重复 host／legacy owner。
  2026-11-11 已完成第 1 步（四个浅层 crate 删除，共用配方进 `ui-theme::style`），以及第 3 步中的删除部分
  （`SessionController` 去掉 host 泛型，legacy／`native_` 双路径合并为一个 `SessionHandle`，未挂载行为见
  [账本](../../../.archive/nsh-client-ui-boundary/README.md)）。同日完成第 2 步：唯一行 DTO／投影／渲染器归
  `ui-message`，子代理 reader／evidence／view 归 `ui-subagents`；随后 inspection 原始请求并入
  `SessionController` 的同一 custody；composer 协议（native 请求／事件、binding、edit FIFO／EditAck、
  completion 状态）已下沉到 `ui-sessions::composer`；随后 composer 状态（`Composer`）、视图与 macOS host
  也已下沉，第 3 步完成（`SessionRow`、`SessionPort` 同归 `ui-sessions`）。同日完成第 4 步的结构切换：
  Syntax service／highlighter 归 `ui-syntax`，Settings worker／custody／页面归 `ui-settings`（opener 由
  client 注入），Files 树／editor／Git 与面板归 `ui-files`，Wire 编解码留 client IPC adapter，闲置
  FilePolicy 删除；Settings 与 App 共用 coordinator scheduling 因 App 尚无写入者记为开放项。
  随后第 5 步：Terminal controller/leaf 归 `ui-terminal`，经单一 `pty` seam 访问 PTY（通用
  factory/runtime 宿主层未拆，开放）；第 6 步：会话 worker 逻辑下沉为 `ui-sessions` mailbox，
  `ui-files` 编辑器接入 `ui-syntax`，契约与守卫同步。这些不替代下面的行为与运行门禁。
- [ ] 按 T01–T10 逐项补纯测试，抽出 draft／input policy、panel identity／close、message projection、
  settings state 等；保留 feature 边界和单一所有者。
- [ ] palette／语义 tokens／布局快照与 NSH 样式适配分开；迁移对应 renderer 时直接替换 GPUI 强耦合，
  保留同一行为 owner，不以兼容旧 painter 为目标。
- [ ] 中立客户端依赖闭包分别检查桌面、移动、wasm；无 GPUI 不等于跨目标已编译。
- [ ] `ui-syntax` Rope／Point、message SharedString 等工具包类型显式转换，不能隐藏在所谓中立 API 中。
- [ ] 同一 PR 更新适用契约／crate README／代码索引；不批量重写现有 view。

退出：原有策略经 NSH 等价适配验证，没有第二个 draft／queue／setting／close authority；
不要求维持 GPUI 兼容 renderer，也不据此批准行为降级。

### P3 — Shell、导航与会话首个完整切片

- [ ] C01–C18、C20–C31、C33：系统窗口／导航、workspace switch、会话阅读／发送与 picker。
- [ ] C19 沿用当前 WorkTimer／working_row 的真实状态来源，另验预览差距，不新增重复 Working 行；
  C32／C53 作为开发样例不进入产品导航。
- [ ] 桌面菜单／快捷键与触屏入口同源；手机列表 → 会话 → 辅助详情的 Back 路径完整。
- [ ] 断点、短屏、软键盘、connection 状态／错误、主题／大字作为首个切片验收条件，不延期补做。
- [ ] 每个迁移组件登记 A/B/C/D、T 编号、新 view、平台差异与证据。

退出：至少桌面原生与 iOS／Android 真机各一个代表设备完成真实会话任务；
不以浏览器 390px 截图替代手机验收。尚未具备真机／签名环境的项明确保持开放。

### P4 — 文件、子代理、设置与工作区恢复

- [ ] C34–C52 对照 UI-FIL／SUB／SET 逐项验收：文件树、正常高亮源码、Markdown 渲染预览、
  子代理观察／独立子会话／steer、四类设置及资源接入与持久化；不把 syntax 归入富文本预览。
- [ ] 桌面 Dock 的 tab／split／restore／close 与手机投影分开保存；未知 panel 无损往返。
- [ ] 文件图片／相对链接／Mermaid／syntax resources 单列差距和验收；不重复认证历史未验项。
- [ ] 终端按 T09 达到约定桌面等价；远程终端未交付时手机明确不开放而非假实现。
- [ ] 设置 live fan-out、hydration、flush／failure；window close 与应用退出都经原协议。
- [ ] C54–C58 只接现有授权功能和真实数据；桌面全窗口设置／扁平导航等变更单独批准。

退出：目标桌面功能对照表无未说明缺失；移动端子集边界与不支持原因可见。

### P5 — Git 与其他条件能力

- [ ] 按 UI-GIT-01 验收当前 NSH 只读状态、历史和提交 diff；历史生产适配及 commit Dock 记录
  只作为迁移输入，不能据此标当前入口已挂载。
- [ ] C59–C70 与 UI-GIT-02 核对既有 stage／unstage 授权及待定写能力；当前 NSH 不挂载写动作，
  C64 提交动作不因本计划解锁，commit 页恢复仍待证据。不从 branch／worktree 列表推断
  checkout／创建已交付；新增写操作与范围变更须先批准。
- [ ] 补各尺寸 diff、长历史／路径与选择复制；恢复完整真实功能测试后才关闭条件门禁。

P5 可晚于首个手机会话版本；但不得让 UI 导航出现无功能承诺的入口。

### P6 — 分平台 beta、发布与 GPUI 退场

- [ ] 分平台构建／签名／安装／升级／卸载／首次运行；复用现有桌面发行规划而非换掉 UI 后丢弃产线。
- [ ] 手机后台被杀／重连、Web 刷新／缓存版本、host 不同版本／capability 缺失的兼容验证。
- [ ] 发布隐私／权限／远程执行说明；按产品实际形态复核商店政策，完成所需商店产物。
- [ ] 只有相应端通过门禁才声明该端 beta／可发布；不能一个端通过就称“多端已就绪”。
- [ ] 默认入口已接管；按用户批准直接替换 GPUI 强耦合实现，逐项验证原行为和数据／偏好安全。
  GPUI 兼容不是退出条件，完整桌面功能与各端发布门禁仍须独立通过。

## 2. 关键试验的失败处理

| 试验 | 必需事实 | 失败时允许的退路 |
| --- | --- | --- |
| IME／提交 | composition 不发送，事件只触发一次，不丢新编辑 | 修输入适配／上游；不能以更换快捷键掩盖桌面回退 |
| Dock 关闭 | application close 在移除前决定，旧事务不影响新实例 | 受控 tab／layout 或上游扩展；不足则阻止完整替代 |
| 流式列表 | 暂停阅读、prepend、换宽、重测、复制正确 | 自定义 transcript renderer；不能退为全量重建／强制滚底 |
| 文件保存 | edit revision、canonical alias、冲突与 stale 完整 | 完成 NSH 等价适配或延后该端发布，不能删掉冲突合同或恢复双产品作为完成依据 |
| 原生材质 | 减少透明效果、深浅色、失活、resize 下可读 | 实底；真实桌面穿透需求未达时明确记录，不声称等价 |
| 终端 | 真实 PTY、IME、控制键、cleanup 正确 | 独立 native renderer／明确不开放手机终端；桌面替代仍被阻塞 |
| 移动后台／网络 | cursor 恢复、未知结果不重发、draft 不丢 | 暂缓该端发布，不伪装为一直在线 |

## 3. 响应式与交互验证矩阵

下列尺寸为逻辑点测试样例；还要覆盖每个断点前后 1pt、显示缩放和自定义大字。
设备像素分辨率不直接当布局宽度。

| 场景 | 必测内容 |
| --- | --- |
| 手机 320／360／390／430 宽 | 长中英文／URL、附件、queue、触控目标、页级返回；无根横滚 |
| 手机横屏与 <600 高 | composer 最大高度、键盘覆盖、短屏菜单、发送／停止可达 |
| 平板 768／820 竖向 | 单主视图、设置列表／详情、抽屉与硬件键盘 |
| 平板 1024／1180 横向 | 主＋辅助两栏；旋转／系统分屏后保留 exact object 与 scroll anchor |
| 桌面 1200／1440／1920 | 导航／多面板预算、拖拽／非拖拽等价动作、系统菜单、窗口 close |
| 桌面窄窗／浏览器缩放 | 自动收栏但不关 runtime；200% 字体可操作，无文字裁切 |
| iOS 真机 | 安全区、VoiceOver、软／硬键盘、交互收键盘、挂起／杀进程恢复 |
| Android 真机 | TalkBack、48dp 目标、返回／预测返回适配、IME、edge-to-edge、旋转／进程重建 |
| 浏览器 | Chromium／Firefox／Safari／移动 Safari 的输入、clipboard、权限、滚动与认证恢复 |
| 桌面原生 | macOS／Windows／Linux 键盘焦点、屏幕阅读器、显示缩放、系统外观与安装依赖 |

每条真实任务至少包含：正常、空、加载、拒绝／权限不足、失败、离线、unknown receipt、
只读、取消；深浅色、长文案、字体 fallback、减少动态效果／透明效果分别检查。
视觉验收记录静态截图，输入／焦点／滚动／关闭记录事件或视频证据，系统辅助技术单列。

## 4. 性能验收

不凭“原生”“细粒度响应式”承诺一定更快。P0 建预算，P1／P3／P4 在同一数据集对比：

- 长会话不同高度行、连续 token、折叠／展开、历史 prepend、图片与代码块混合。
- 滚动帧耗时分布／主线程停顿、首屏和切换时延、常驻／峰值内存、CPU／移动端耗电。
- window resize／字体缩放／键盘弹出时重测成本；不可见页面更新、订阅和图片缓存是否有界。
- 长文件、Tree／subagent 历史、diff 与终端同时存在时的资源竞争。

预算须记录端、设备、构建 profile、样本、基线和允许差异；未测不标通过。
若只有部分端满足预算，先收缩该端能力／实底策略或延后发布，不删除基线断言。

## 5. 执行与证据要求

实现内循环遵守仓库 AGENTS：`cargo ck -p <crate>`；触及测试再 `cargo ckt -p <crate>`；
scoped tests 用 `cargo nextest run -p <crate> --lib`，doctest 用 `cargo test -p <crate> --doc`。
不在每次编辑后跑整个 workspace／all-targets，不用 clean／release build 作为调试手段。
NSH UI 适配的 headless 测试与 GPUI harness 分开，复用事件／状态断言而非原 harness 类型。

代码交付前按根 [README](../../../README.md) 完成完整验证；跨目标额外记录实际 target 的
构建、原生窗口／真机和打包测试。无法运行的原生项保持开放，不把主机 cargo check 冒充多端通过。
纯文档切片检查内容、链接、编号和 diff；P0-B 涉及源码，必须执行对应 scoped tests 与交付前完整验证。
不能沿用之前文档合并或其他工作树的测试数字。

每个验证回执至少包含：commit + dirty diff、NSH 版本、OS／设备／输入法／字体比例、
命令／任务步骤、输入数据、实际结果、日志／截图引用、失败与未执行项、测试人员和日期。
已有历史通过数字不得搬来认证本轮工作树。

## 6. 发布门禁（每端独立签收）

- [ ] **macOS**：目标功能闭环、本地 Node／Pi 前提、权限／退出／物理清理、签名／notarization／安装更新。
- [ ] **Windows**：原生依赖闭包、本地进程／PTY／路径／watch、系统窗口、签名安装与升级。
- [ ] **Linux**：发行版／glibc／GTK／图形依赖、实底回退、IME／clipboard、打包安装与升级。
- [ ] **iOS**：安全网络 lane、凭据、真机输入与后台恢复、远程功能范围、签名／TestFlight／审核。
- [ ] **Android**：安全网络 lane、凭据、权限／键盘／生命周期、release 签名和目标 SDK；
  如上 Play，AAB／商店产线与政策验收，APK 不能代替该门禁。
- [ ] **Web**：浏览器 transport、认证／origin／会话安全、wasm 依赖闭包、Safari、部署与缓存版本兼容。
- [ ] **GPUI 退场**：目标桌面全功能与数据回滚通过，终端／文件／Dock／关闭无隐藏缺口，
  默认 NSH 入口获批准后才删除旧 UI 依赖；保留不可逆数据迁移的独立审批。

## 7. 交付与回滚

每阶段可独立合并：中立提取、NSH 适配、平台入口、测试证据分清，避免巨型框架替换提交。
GPUI 与 NSH 并行验证期间必须使用隔离测试配置／明确的单写者，不能让两个 app 同写同一 store。
持久 schema 保持可读和未知字段／leaf 无损；新增字段版本化。

回滚是恢复旧入口和兼容配置，不是删用户数据、回退 runtime 身份或自动重发未确定命令。
阶段未过可停在可运行切片；不把“文档已合并”写成“迁移完成”。
