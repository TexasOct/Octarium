# 共享资源重复构造审计与第一轮适配

日期：2026-11-15。状态：**审计出 7 类候选，其中 4 类已完成安全适配；根 UI
context 迁移、文件快照与图片准备共享尚未完成。**

本轮接续 [I18n 所有权评估](i18n-assessment.md)，检查“应共享的不可变资源是否
被每个消费者重新构造”，并实施低风险修复。这里的 7 类是源码候选分类，不是
运行中实例数量，也不是对整个仓库所有分配点的穷尽统计。没有重启用户 UI、
读取用户会话、修改实际 PTY，或取得优化前后原生内存 A/B。

## 1. 候选清单与处理结果

| 类别 | 发现 | 本轮处理 | 保留的独立状态／后续边界 |
| --- | --- | --- | --- |
| I18n | 每个 catalog 重复解析两份 FTL；parent 切语言会拆散共享 formatter；child 请求与 refresh placeholder 各建 formatter | 进程内共享两份不可变解析资源；parent 保留同一 formatter；一个 `Inspections` 的 Reader 与 placeholder 共用其 locale handle | UI、worker formatter、memoizer、diagnostics 不做全局合并；根响应式 context 尚未迁移 |
| Syntax bootstrap | bundled 资源已构造，但初始空指纹为 `None`；缺失／空资源目录被视为变化而重新构造 syntax 与 theme | bundled 初始指纹记录为已接受的空集合；无变化的空目录不再替换资源 allocation／revision | 目录发现、真实资源变化、失败诊断与恢复继续执行 |
| Settings fallback | App 随后会安装根本地化 callback，但 panel 构造时已建备用 catalog | 备用 formatter 首次实际格式化时才构造，后续复用 | 独立使用 Settings 仍有英文 fallback；logger 捕获时点相应变为首次使用 |
| Font inventory | 每次构造 picker items 先 clone 整个 `Vec<String>` | 在 tracked borrow 内投影，去掉中间 inventory clone | item ID、拥有所有权的 label 仍需分配；不合并各 picker 的输入／IME／popup 状态 |
| Editor snapshot | `EditorView` 整体 clone 包含 document Strings，poll 和 admitted view 会复制快照 | 本轮未改 | 需窄查询或不可变快照发布；编辑 buffer、pending edit、composition custody 不能改为一个全局可变对象 |
| Theme tokens | executable root 和 App component 都有 token 构造调用位置 | 本轮未改；仅确认两个调用位置，未证明某个宿主实际执行两次 | 需先验证 development-host／standalone 生命周期，再考虑共享；不是按 pane 倍增的实测结论 |
| Image preparation | 原始图片 bytes 已是 `Arc`，但不同 mount 仍可能分别 decode／PNG／base64 | 本轮未改 | thumbnail 与 full-size 是不同表示；共享必须保留像素、编码、in-flight 预算及 lease／取消语义，不能只增加无界全局 cache |

定位入口：

- `crates/i18n/src/catalog.rs`；`crates/ui/ui-message/src/transcripts.rs`；
  `crates/ui/ui-subagents/src/reading.rs`；`crates/ui/ui-sessions/src/controller/inspections.rs`。
- `crates/ui/ui-syntax/src/service.rs:1283–1290` 与
  `crates/ui/ui-syntax/src/registry.rs:146–161,231–288`。
- `crates/ui/ui-settings/src/view/copy.rs` 与 `crates/ui/ui-settings/src/view/fonts.rs`。
- `crates/ui/ui-files/src/editor.rs:392–394,857–864`、
  `crates/ui/ui-files/src/editor/document.rs:21–35,393–423`、
  `crates/ui/ui-files/src/view/editor/body.rs:59–70` 与
  `crates/ui/ui-files/src/view/editor.rs:248–252`。
- `crates/ui/ui-theme/src/style.rs:49–84`、
  `apps/octarium-client/src/nsh.rs:84–87` 与
  `apps/octarium-client/src/nsh/ui/app.rs:23–28`。
- `crates/ui/ui-text/src/image.rs:27–42`、
  `crates/ui/ui-text/src/image/native.rs:44–62,291–335` 与
  `crates/ui/ui-text/src/image/native/viewer.rs:30–47,74–75`。

行号是本次检查时的定位，不替代当前源码。mutable parser、terminal grid、draft、
selection、原生 binding 和操作 receipt 不是仅因“实例很多”就应全局合并的资源。

## 2. I18n 的共享层级

### 不可变解析资源：进程内两份

`catalog.rs` 使用 `OnceLock<[ParsedResource; 2]>` 保留英文和中文的
`Arc<FluentResource>`。正常 shipping 路径首次需要时各解析一次，后续 catalog
只添加共享 resource 到自己的 bundle。测试专用 malformed／fallback 资源仍能
独立构造，不污染 shipping cache。

这统一的是 FTL 源文与解析 AST，不是整个 `I18n` 单例。两份 FTL 当前合计
98,283 字节；该数字只是源文大小，不是节省的堆字节。bundle 的索引、formatter
memoizer、locale 和 diagnostics 仍有独立成本。两份 AST 有意保留到进程结束，
有界但不随窗口关闭释放。

`Diagnostics::default` 仍在每个 catalog 创建时捕获其 logger；资源 parse-error
标记在各 catalog 的 diagnostics 中分别报告，去重也分别进行。没有把可变
`FluentBundle`、全局 locale、logger 或 diagnostics 放进这个 `OnceLock`。

### Formatter：按拥有者共享，不按 session／inspection 数量复制

- `Transcripts::set_locale` 修改原有 `SessionLocale` 并把所有 projector 标脏，
  不再为 owner 和每个 projector 分别创建 formatter。projector 仍保留自身
  presentation、namespace、source fence 与 projected rows。
- `Reader::with_locale` 接受共享 handle。每个 Reader 独立记录
  `applied_locale`，因为 formatter 已变不代表它的旧投影已变。
- `Inspections` 自己保留当前 locale；即使尚无 request，切换也会记录下来。
  新 Reader 和 refresh 后留下的 placeholder 都克隆该 handle，而不是新建
  英文 formatter。refresh 移交仍移动原 reader／baseline，不共享可变 replay。
- 对共享 formatter 的切回同时检查 handle locale 与本地 applied locale；
  `adopt` 会同步其他 reader 引起的 locale 变化。`Unavailable` 的空 rows 在切
  语言时保持为空，不能把 retained presentation 的旧内容重新发布出来。

本轮修复了“中文已应用后才创建 child Reader，仍从英文开始”的初始化缺口。
没有改动 inspection admission、target／epoch 校验、receipt、ACK、IME、draft 或
retired request 的 custody。

### 仍未完成的树状派发

多数 UI 已通过同一根 `Rc`／signal 共享本地化对象。把所有参数换成 context 并
不是这次资源减重的必要前提。本轮没有完成 root context adapter、detached owner
初始化顺序或 locale generation mailbox 的接口迁移；原评估中的 53 个既有生产
Rust 候选也不是本轮实际改动数量。

后续继续按 [I18n 评估](i18n-assessment.md) 处理：根 UI 提供 tracked locale
context，worker 使用显式快照；不要把 UI 的 `Rc`／signal 跨线程传递。AppKit 与
GPUI 共用此次修改，但两端原生切语言与 retained pane 行为仍需分别验收。

## 3. 机制验证与边界

新增回归先在旧逻辑下失败，再修复：

- 两个 catalog 的 shipping message pattern 共享地址，跨线程仍共享同一解析
  resource；不同参数格式化与 diagnostics 去重保持独立；缓存的 parse failure
  分别进入各自 diagnostics。
- 32 个 parent projector 切 locale 后保持同一 formatter owner；真实 tool 状态
  EN→ZH→EN、切换后新建 projector、RowId 稳定与重复无变化读取均有覆盖。
- 共享 child Reader 分别失效一次，保持 status、refresh note 和 keys；共享
  formatter 切回、同证据 adopt、Unavailable→切语言→恢复有独立回归。
- `Inspections` 在首次 submit 前切到中文，真实 command admission／correlated
  reply／refresh 仍继承 locale，并移交同一 retained rows。
- syntax 缺失目录、空目录、重复空目录及错误后恢复保持已接受资源 allocation
  与 revision；并继续运行既有非空资源、失败候选与 service 测试。
- Settings fallback 在首次使用前为空，之后复用；font picker 继续运行搜索、
  选择、IME 等既有测试。去除 inventory 中间 clone 由借用路径确认，未声称
  item label 或 native 字体对象零分配。

这些测试证明共享关系和失效机制，不证明进程 RSS／physical footprint 降幅，
也不把所有 formatter 或诊断日志行为当作只剩一个全局实例。

## 4. 验证记录

构建使用已安装的原始 nightly cargo／rustc／rustdoc、显式同一 toolchain、
`CARGO_BUILD_JOBS=2`，并把输出隔离在已有 `target-integration`。没有更新依赖、
覆写用户 release binary／dSYM 或重启实际 UI。

- 六个受影响包 `check --tests` 通过；通过 daemon wrapper 的 scoped nextest
  **398／398 通过**。检查 no-capture 日志，没有意外被 Core shield 吞掉的
  assertion；已识别的 panic 是既有 invalid-key 测试与刻意验证 panic 传播的
  composer fixture。
- client 默认宿主与 `--features nsh-gpui` 的 `check --tests` 通过。
- workspace fmt 和 `check --workspace --all-targets` 通过；独立只读复核通过，未发现
  本轮引入的剩余 correctness blocker。173 个本地文档链接目标和 diff whitespace
  检查通过。
- 除 ui-message 外，另外五个受影响包 strict scoped clippy 通过。包含
  ui-message 的 scoped／workspace strict clippy 均被三处已记录的
  `collapsible_if` 阻塞：`crates/ui/ui-message/src/presentation.rs:266:5`、
  `crates/ui/ui-message/src/presentation.rs:267:9` 与
  `crates/ui/ui-message/src/view/header.rs:52:5`。没有改写这些代码以掩盖结果。
- full workspace test **未全绿**：
  `isolation::one_registration_host_isolates_fresh_sessions_and_retains_stopped_identity`
  在 `crates/acp/tests/runtime/isolation.rs:65:5` 报
  `A mutation cannot publish B facts`，该 suite 为 10 passed／1 failed。
  随后的 exact isolated rerun 通过；不以单测重跑覆盖整仓失败，也不据此断言
  它与本轮修改绝对无关。

日志：`/tmp/octarium-shared-combined-check.log`、
`/tmp/octarium-shared-combined-tests.log`、`/tmp/octarium-shared-hosts.log`、
`/tmp/octarium-shared-workspace-{fmt,check,tests,clippy,acp-rerun,scoped-clippy}.log`。

## 5. 后续优先级

1. root locale context／worker 快照迁移完成“统一入口、树状派发”，保持 window
   隔离、detached owner 继承和完整语言切换失效，不牺牲 inspection custody。
2. 文件编辑器先窄查询／不可变快照发布，避免轮询复制全部 document 文本；不要
   让编辑与 ACK 变成同一共享可变 buffer。
3. 图片按表示、尺寸／策略与 bytes 身份设计 single-flight 和有界 transport
   sharing，预算同时覆盖 encoded、decoded、native transport 与 in-flight。
4. 验证 theme 两调用位置的实际生命周期，再决定是否值得消除重复。

这些工作与 [通用滚动模块及第二个非消息消费者](generalization.md) 的目标并行，
不以资源 cache 替代窗口化／按需释放。独立 terminal 切窗故障诊断也不在本轮
共享资源补丁中，不能把它的阻塞模型与缓存优化混为一件事。
