# NSH 界面迁移与 Rex 响应式设计

状态：**NSH UI 提案未实施、未验收；Backend 前置切片已开始实现**。更新：2026-11-08。

本计划合并原现代工作区样式迁移与本轮 NSH 可行性分析，包含桌面、平板和手机布局。
旧样式迁移计划已移除，不再同时维护一条 GPUI 全量换肤实施队列。
目前先实施 [P0-B 会话 Backend 职责收敛](./implement.md)，
让 GPUI 与将来的 NSH 共用同一业务所有者。没有切换框架、修改依赖或证明任何新平台已经可发布。

## 目标与边界

- 用 **Rust-first NSH 客户端**实现 Rex 视觉与响应式界面；优先复用领域、Backend、
  文案、持久化语义与纯交互策略，不逐行翻译 GPUI `Entity`／`Render`。
- 桌面保留本地运行能力；手机、平板和 Web 首先作为远程开发机的客户端。
  平板横屏可以双栏，但不是缩小的桌面 Dock。
- 同一套对象、命令、状态、语义 tokens 和组件配方；布局随可用空间和输入方式改变。
  不承诺六端像素一致，也不把 UI 能运行等同于后端、打包和商店就绪。
- GPUI 生产入口在替代门禁通过前继续可用；试验入口隔离，禁止迁移中破坏当前工作流。
- 样式参考 [Rex 预览](../../previews/modern.html) 和 [C01–C70 清单](../../previews/modern-components.md)。
  **功能、权限、身份和数据格式跟随当前源码与有效契约**，不跟随预览脚本。

## 阅读顺序

| 文档 | 用途 |
| --- | --- |
| [ui-architecture.md](ui-architecture.md) | 目标 UI 架构、嵌套与复用、B0–B6 并发批次／次序分层图与 PNG、状态所有权 |
| [design.md](design.md) | 统一样式、组件规则、桌面／平板／手机响应式规范 |
| [component-reuse.md](component-reuse.md) | 全部 C01–C70 的 NSH 实现路径、复用与重写边界 |
| [behavior-reuse.md](behavior-reuse.md) | 源码所有者、逻辑提取、不可退化的交互与数据语义 |
| [behavior-evidence-2026-11-08.md](behavior-evidence-2026-11-08.md) | T01–T10 已执行的 22 项回归种子与 NSH／原生待验边界；不是完整覆盖率 |
| [nsh-feasibility.md](nsh-feasibility.md) | 框架能力、平台差异、关键风险与公开证据 |
| [implement.md](implement.md) | 依赖阶段、试验、回滚、测试与分平台发布门禁 |
| [baseline-2026-11-08.md](baseline-2026-11-08.md) | 本机源码／工具链的历史采集、证据缺口；不是冻结构建 |
| [source-registration-2026-11-08.md](source-registration-2026-11-08.md) | 当前生产组合与 C01–C70 源码核对；更正 Git／Working 的旧映射，不替代原生验收 |
| [gpui-material-feasibility.md](gpui-material-feasibility.md) | 搬入保留的 11-04 GPUI 材质调查；仅作历史对照，不是第二条实施计划 |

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
2026-11-08 已补 [当前部分基线](baseline-2026-11-08.md)：Octarium `574fde94` dirty，
本地 NSH 仍为 `0.4.0`／`f8cfd1a6`，源码 clean；P0 性能与原生证据仍开放。
另补 [当前生产源码注册核对](source-registration-2026-11-08.md)，纠正 Git 全未注册及 C19 完全预览专用的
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
和各 feature 契约。本计划是下一版提案，不提前覆盖生产 Quiet／实底策略。
阶段进入实现时，同一变更中更新适用的设计／所有权契约、源码、测试及代码索引，
不让当前规则和下一版规则在 feature 内暗中混用。

## 交付定义

“完成”分别记录：文档完成、NSH 试验通过、某端功能闭环通过、某端可安装、某端可发布。
Backend 前置切片与 NSH UI／平台门禁分别记录；NSH 实施项仍未勾选。
浏览器预览、headless 测试、编译通过均不能代替原生窗口、
真实软键盘、辅助技术或签名安装验收。

**移动端响应式是首个会话切片的必验项，不是桌面迁移完成后的补充工作。**
手机单主视图、平板收放栏、触控、键盘／安全区、旋转／分屏与状态保留须随切片一起交付；
未通过手机／平板验收时只能记录已完成的桌面范围，不能将整版响应式标记完成。
布局规则见 [design.md](design.md#3-响应式判定模型)，具体门禁见 [implement.md](implement.md)。
