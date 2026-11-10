# NSH 界面迁移与 Modern 响应式设计

状态：**NSH 已迁入现有 client 并接管默认 `octarium-ui` 入口；统一 Modern 样式、六模块表面及 Composer／只读 Git 接入已落地，完整功能与响应式迁移仍在进行，未完成原生验收**。更新：2026-11-10。

本计划合并原现代工作区样式迁移与本轮 NSH 可行性分析，包含桌面、平板和手机布局。
旧样式迁移计划已移除，不再同时维护一条 GPUI 全量换肤实施队列。
[P0-B 会话 Backend 职责收敛](./implement.md)已交付定向前置切片，
目标是将现有应用的 UI 框架由 GPUI 替换为 NSH，不是长期维护两个产品。
原隔离脚手架已迁入 [`octarium-client/src/nsh`](../../../apps/octarium-client/src/nsh/README.md)，
默认 `octarium-ui` 直接启动 NSH；GPUI 回退 executable 已移除，不自动降级。
现有 Backend、持久化协议与纯 `octarium_api::session_delivery` 策略继续复用，不新增业务权威。
当前可选择已注册工作区、读取 retained session 的结构化行与 assembled streaming preview、
持久化文本草稿、显式发送及响应精确权限请求；原业务回执不因重连重放。
默认启动复用既有 daemon manager，显式 `--socket` 仅连接外部 daemon。
依赖已纳入原 workspace／lockfile；固定 NSH revision 不变，仅允许接入所需依赖变更。
入口切换不等于完整 Markdown／工具配对／图片 renderer、滚动、原生或新平台发布验收。
各切片的实现与验证证据按日期集中在 [records.md](records.md)，阶段门禁只以 [implement.md](implement.md) 为准。
当前 Composer 已接入广告驱动的 Agent／Model／Thinking、安全 agent slash 补全及已有图片的
metadata／逐 occurrence 移除；Git 接入仅含只读状态、历史和 immutable commit diff。
本轮 25 个生产源码文件及当前输入的三项生产检查通过独立复审，不代表 tests、native、
真实 Backend／Git 或持久化验收；测试仍暂停。详见 [Composer／Git 交接](composer-git-current-handoff.md)。

## 目标与边界

- 用 **Rust-first NSH 客户端**实现 Modern 视觉与响应式界面；优先复用领域、Backend、
  文案、持久化语义与纯交互策略，不逐行翻译 GPUI `Entity`／`Render`。
- 桌面保留本地运行能力；手机、平板和 Web 首先作为远程开发机的客户端。
  平板横屏可以双栏，但不是缩小的桌面 Dock。
- 同一套对象、命令、状态、语义 tokens 和组件配方；布局随可用空间和输入方式改变。
  不承诺六端像素一致，也不把 UI 能运行等同于后端、打包和商店就绪。
- GPUI 回退 executable 已移除；剩余 GPUI 模块仅作为行为迁移输入，不是可运行的第二产品。
  最终删除 GPUI 依赖；当前未迁移能力须明确记录，不能以删功能代替移植。
- 用户已澄清视觉参考为原计划的 **preview**，对应 [Modern 预览](../../previews/modern.html)，
  不是另一个待提供的 preview1。统一规则见 [design.md](design.md)，公共数值由
  [`ui-theme::design`](../../../crates/ui-theme/src/design.rs) 维护，NSH adapter 不另建调色板。
  原 [C01–C70 清单](../../previews/modern-components.md) 继续用于功能核对。
  **功能、权限、身份和数据格式跟随当前源码与有效契约**，不跟随预览脚本。

## 阅读顺序

默认只读契约层；证据与历史记录是按需材料，不要让一次改动加载整条迁移史。
阶段门禁只以 [implement.md](implement.md) 为准，交付证据集中在 [records.md](records.md)。

**契约（改动前按范围读一条）**

| 文档 | 用途 |
| --- | --- |
| [ui-architecture.md](ui-architecture.md) | 目标 UI 架构、嵌套与复用、B0–B6 并发批次／次序分层图与 PNG、状态所有权 |
| [design.md](design.md) | 统一样式、组件规则、桌面／平板／手机响应式规范 |
| [component-reuse.md](component-reuse.md) | 全部 C01–C70 的 NSH 实现路径、复用与重写边界 |
| [behavior-reuse.md](behavior-reuse.md) | 源码所有者、逻辑提取、不可退化的交互与数据语义 |
| [implement.md](implement.md) | 阶段、退出条件、响应式矩阵、性能与分平台发布门禁（门禁唯一权威） |
| [nsh-feasibility.md](nsh-feasibility.md) | 框架能力、平台差异、关键风险与公开证据 |

**记录与证据（非默认路径，按需打开）**

| 文档 | 用途 |
| --- | --- |
| [records.md](records.md) | 按日期记录的切片实现与验证证据；不是门禁，也不代表当前构建／测试状态 |
| [composer-git-current-handoff.md](composer-git-current-handoff.md) | 当前选择控件、agent slash、已有图片 tray 与只读 Git 的 25 文件组合、生产检查及开放边界 |
| [design-host-trait-and-startup-seam.md](design-host-trait-and-startup-seam.md) | 两处待做的中立 seam 设计（ui-sessions host trait、startup 接缝）；草案，未实施 |
| [research/behavior-evidence-2026-11-08.md](research/behavior-evidence-2026-11-08.md) | T01–T10 已执行的 22 项回归种子与 NSH／原生待验边界；不是完整覆盖率 |
| [research/baseline-2026-11-08.md](research/baseline-2026-11-08.md) | 本机源码／工具链的历史采集、证据缺口；不是冻结构建 |
| [research/source-registration-2026-11-08.md](research/source-registration-2026-11-08.md) | 生产组合与 C01–C70 源码核对；不替代原生验收 |
| [research/gpui-material-feasibility.md](research/gpui-material-feasibility.md) | 搬入保留的 11-04 GPUI 材质调查；仅作历史对照 |
| [research/gpui-removal-feasibility.md](research/gpui-removal-feasibility.md) | 保留样式前提下移除 GPUI crate 的可行性、路径与顺序；不是删除授权 |

## 已定方向与仍需试验的事项

1. NSH 原生窗口是目标宿主；GPUI 内嵌适合隔离试验，不作为材质或移动端验收依据。
2. 先证明真实会话闭环，再扩大到工作区、文件、子代理和设置；终端是独立替代阻塞项。
3. 手机上一次只有一个主要工作表面；导航和辅助信息通过列表、详情、抽屉或全屏页呈现。
4. 材质是可降级的外观能力，不是功能前置条件；默认实底，受支持且验收后才启用模糊。
   预览的默认 `blurred` 不自动成为生产默认。
5. 保留现有分组导航、会话行为和 **760px 逻辑阅读宽度基线**；不自动采用预览的扁平列表、
   52rem 阅读宽度、全窗口桌面设置、额外 Working 行或演示场景路由。
   手机全屏设置是空间适配，不改变设置命令和保存语义。
6. Git 已有生产适配、条件挂载与 commit Dock 页，按 C59–C70 的实际能力逐项迁移验收，
   不再统一视为未注册。已有 stage／unstage 不代表 C64 提交动作已开放；切分支、worktree 创建和
   commit 页恢复仍须各自的功能证据，不由预览按钮授权。
7. 手机／Web 的网络传输、认证、凭据保存、后台恢复与宿主文件／终端协议必须另有实际交付，
   本计划引用现有远程规划，不复制一套服务端实现。

## 源码核对基线

2026-11-06 主工作树以 `bd4529f` 为 HEAD，含尚未提交的远程重构及预览修改；
这是静态核对范围，不是可复现的冻结构建或测试通过回执。
2026-11-08 已补 [当前部分基线](research/baseline-2026-11-08.md)：Octarium `574fde94` dirty，
本地 NSH 仍为 `0.4.0`／`f8cfd1a6`，源码 clean；P0 性能与原生证据仍开放。
另补 [当前生产源码注册核对](research/source-registration-2026-11-08.md)，纠正 Git 全未注册及 C19 完全预览专用的
旧判断；这不是发布或原生验收。下列条目保留原静态核对语境。

- `crates/api/src/backend.rs` 已提供 `BackendHandle = Arc<dyn Backend>` 边界。
- 当时工作树 **已有** `RemoteBackend` 及完整操作适配；当前路径为
  `apps/octarium-client/src/ipc/backend.rs`，不再是原核对时的 `src/backend.rs`；
  不能继续按早期“只有 backend.info”描述安排重复开发。
- 已核对传输仍以 memory／Unix／本机连接为主；未找到已交付 TCP TLS／QUIC 的依据。
  `RemoteBackend` 存在不等于手机、浏览器可安全联网。
- `host`、`service`、`store`、`sessions` 等原生服务不依赖 GPUI，但这不证明它们可在 wasm／手机运行。
  移动端共享的是经验证的客户端依赖闭包，而非整套桌面本地宿主。
- NSH 核对版本为 **0.4.0**；本地源码 `/Users/texas/Workspace/nsh`，核对 HEAD `f8cfd1a6`。
  版本升级后必须重跑关键试验；0.4.0 不承诺冻结兼容性。

## 契约优先级

生产继续遵守 [DESIGN.md](../../../DESIGN.md)、[UI 契约入口](../../spec/ui/README.md)
和各 feature 契约。NSH 正式入口采用本计划的 Modern 契约；未替换的 GPUI 视图仍维持原
Quiet 兼容实现，不因新增共享 tokens 被批量换肤。默认实底与既有业务／身份／数据安全
契约继续有效。阶段进入实现时同步更新适用的设计／所有权契约、源码及代码索引，
分别记录验证范围，不让两套取值在同一 feature 内暗中混用。

## 交付定义

“完成”分别记录：文档完成、NSH 试验通过、某端功能闭环通过、某端可安装、某端可发布。
Backend 前置切片、NSH 原生入口与 UI／平台门禁分别记录；当前草稿／发送、权限响应与结构化行切片不满足完整会话门禁，相关验收项仍未勾选。
浏览器预览、headless 测试、编译通过均不能代替原生窗口、
真实软键盘、辅助技术或签名安装验收。

**移动端响应式是首个会话切片的必验项，不是桌面迁移完成后的补充工作。**
手机单主视图、平板收放栏、触控、键盘／安全区、旋转／分屏与状态保留须随切片一起交付；
未通过手机／平板验收时只能记录已完成的桌面范围，不能将整版响应式标记完成。
布局规则见 [design.md](design.md#3-响应式判定模型)，具体门禁见 [implement.md](implement.md)。
