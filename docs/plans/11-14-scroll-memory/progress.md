# P0／P1 实施进度与测量记录 — 2026-11-14

**状态：AppKit／GPUI 共用的诊断工具与 runner 已实现；AppKit 固定二进制
1000 条／30 轮单次观测通过，GPUI 1000 条短测通过；完整 Gate A 仍未通过，
P1 已落地子代理无变化投影复用、宿主窄模型，以及 2026-11-15 的 immutable
row／文本请求共享增量；composer 窄字段借用与 terminal 保守绘制复用也已实现。
三路交付、独立评审、基线对照与整仓验证见 [integration.md](integration.md)。
P1 整体、P2–P4 和通用虚拟化模块尚未完成，
未取得优化前后原生内存 A/B 结果。**

最终交付新增硬约束：两端复用通用几何／窗口／锚点模块，并由第二个非消息列表
实际接入。架构、依赖边界与验收见 [通用化方案](generalization.md)，不把当前
共享测量代码当作已完成通用优化。

2026-11-15 后续已完成 [I18n 实例、资源所有权与树状派发评估](i18n-assessment.md)，
并实施 [共享资源审计的首批适配](shared-resources.md)：7 类源码候选中处理了 I18n
解析资源／formatter 所有权、syntax 空目录重建、Settings 备用 catalog 与字体列表
中间 clone 共 4 类。398 个相关测试通过，双宿主 check 通过；完整 workspace
测试有一次 ACP isolation 失败，exact 重跑通过，strict clippy 仍有既有阻塞。
根响应式 context／worker locale 快照接口迁移、其余资源候选和原生 A/B 尚未完成。

2026-11-15 终端 release 预留槽修复已整合到 `main` 工作树；后续统一在该工作树
修改、使用同一构建缓存验证，不再维护第二条候选验证线。受影响包 check、72 个
库测试、3 个默认 native 场景及 strict scoped clippy 通过。普通队列积压与旧错误
文字仍是开放问题，64→256 的临时扩容只推迟复现；详情与验证范围见
[terminal-queue-pressure.md](terminal-queue-pressure.md)。

本记录接续最初的只读分析，不能用来宣称内存优化收益、无泄漏或完整原生验收。
原始非受控进程观测保留在 [records.md](records.md)，后续要求仍以
[implement.md](implement.md) 的完整门禁为准。

## 已实现的边界

- `apps/octarium-client/Cargo.toml` 默认 features 为 `nsh`、`scroll-memory`。
  **默认编译不等于默认运行**：只有显式 `--scroll-memory` 才启动诊断。
- `apps/octarium-client/src/nsh/launch.rs` 纯解析启动计划；诊断分支在 profile、
  preferences、backend 和正常 App 初始化之前执行。拒绝与 `--socket` 混用、
  重复参数、无效数量或未指定诊断模式的数量选项。
- `apps/octarium-client/src/nsh/scroll_memory/fixture.rs` 生成确定性的 S1 固定文本
  快照，复用真实 `Transcripts` 投影和 `conversation::transcript` 挂载路径。
  不读取用户历史、草稿、配置，不连接 daemon 或 provider。
- `apps/octarium-client/src/nsh/scroll_memory/driver.rs` 使用 2 轮预热、每方向
  8 步的顶部→底部→顶部路径；每轮包含初始顶部，共 17 个完成步骤。
  预热允许有界的文字尺寸修正重试；额外命令不伪装成完成步骤。
- `apps/octarium-client/src/nsh/scroll_memory/metrics.rs` 流式输出 NDJSON，常量空间
  保留计数和极值；文本字节数是 UTF-8 估计，不是分配字节或唯一共享内存。
  macOS 当前 physical footprint/resident 来自 `proc_pid_rusage(RUSAGE_INFO_V0)`，
  不是 `getrusage` 的历史峰值。
- `apps/octarium-client/src/nsh/ui/conversation.rs` 只在真实诊断 Probe context 内
  禁止自动 follow 与协议争用滚动；普通产品启动保留原 follow 行为。
  顶层行作用域注册 cleanup，用于检查固定内容的创建/释放守恒。
- fixture 构造、投影、全部行作用域构造分别输出阶段记录；Metrics 与阶段记录
  统一使用 fixture 构造前的起点。native scroll、engine scroll 与 content-root
  layout 的尺寸变化分开记录，仅保留最近 32 条几何证据，不新增布局 wrapper。
- `scripts/scroll_memory.py` 与 `scripts/test_scroll_memory.py` 提供 stdlib runner
  及测试：显式指定已有 binary，使用临时 HOME/XDG/client data，约每 250 ms
  采集当前内存；可选对自己启动的进程做 3 秒 CPU sample。不构建、不附着用户进程。
  严格校验配置、2 轮预热、全部测量轮、summary 与最终成功结果；内存缺失、
  非法／缺失协议、超时、1 GiB 上限或 binary 变化均失败。输出有单流／总量预算，
  app、git、sampler 使用自有进程组并在失败／中断后清理子孙进程。
- `scroll_memory/host.rs` 只适配 AppKit／GPUI 窗口启动和安全退出。GPUI 的
  诊断分支同样位于 profile／backend 初始化之前；fixture、driver、transcript
  和 metrics 共用，配置与 runner 产物记录 `appkit`／`gpui`。历史无 host 字段的
  轨迹标为 `legacy-unrecorded`，不根据 binary 名字猜测。正常完成在 owner-bound
  timer 内请求 `desktop::quit()`；不从任意 OS 线程调用依赖 ambient owner 的 API。
- 独立 watchdog 每 100 ms 检查 1 GiB physical footprint 上限和 660 秒期限；
  测量不可用也中止。异步退出无响应时，2 秒后只终止该隔离诊断进程。
  主协议另有 15 秒步骤超时及 600 秒运行期限。

实际新增模块为 `launch.rs`、`launch/tests.rs`、`scroll_memory.rs`，以及
`scroll_memory/{driver,fixture,host,metrics}.rs`、对应的三个 `*/tests.rs` 和
`scroll_memory/tests.rs`，另有 `scripts/{scroll_memory,test_scroll_memory}.py`。
没有为本任务新增依赖或修改锁文件。本记录不把并行工作树中
其他功能的修改算作 scroll-memory 变更。

## 2026-11-15 lane 3：immutable row／文本请求共享增量

本节是独立可审查的安全 P1 subset；不修改后文历史 P0 数据或 latest-evaluation，
不把 headless 测试等同于原生内存收益。实现位于 `ui-message`、`ui-subagents`、
`ui-text`，另按授权适配一个 client synthetic metrics fixture。没有修改
ui-sessions／terminal／composer custody、Manifest、锁文件或 framework。

### Implemented

- `ui-message/src/rows.rs` 的 `TranscriptRow` 成为 immutable `Arc<RowRecord>` handle。
  同一 `Arc<Vec<_>>` 解包后给 `each` 的 Vec clone 只复制顶层 handles；单行／child
  clone 为 O(1)，不会递归复制 sections、字符串和后代容器。生产不导出可变接口。
- `rows::project_reusing` 始终执行完整参考投影，再以 exact RowId 索引和完整值
  相等从底向上共享旧 record。父 `Transcripts` 和 child `Reader` 均接入；typed tool、
  timestamp、locale、source/namespace、Markdown context 和 image allocation identity
  全保留。仍使用 `ActivityGroups::rebuild`，没有启用不等价的 refresh。
- `view::section_document` 在 source-keyed owner 内只因 display source／完整 Markdown
  context 改变创建新 `TextDocument`。label／layout kind／metadata 仍各自响应，不清空
  lazy ANSI／Markdown。Arc source 直接转 NSH 0.5.1 SharedString，去掉 String 中转。
  `TextDocument::has_terminal_controls` 与渲染共用 positive／negative terminal cache。
- user／section Source Copy 的文档创建、user source join 移到点击且精确 revalidation
  成功后；原始全文不截断、不转显示文本，stale callbacks 继续拒绝。

### Verified：确定性收益与契约

- 同一含 child 的 row/list clone：旧回归实际红测 text Arc owners 从 4 增至 6；
  新实现维持 4，`same_record` 为真。这个数字描述递归 owner clone，不是 allocated bytes。
- 固定 1000 行仅尾行内容变化：旧值型 DTO 每次投影与旧记录分离；新结果与 fresh
  `Presentation → ActivityGroups → project` 全值完全相等，RowId 不变，999／1000
  records 与上一份共享；重复不变输入继续复用外层 rows Arc。
- mounted 文本 owner 的请求数：初次 1，label／presentation／kind 变化仍 1，完整
  context 变化为 2，display source 变化为 3；reference URL 解析同步变化。旧实现的
  whole-section memo 在 metadata 更新时也会创建新请求。ANSI routing/render 指向
  同一 cached projection，plain negative 也只保留一份结果。
- prepend/remove／group split、metadata without counter/text change、same-revision
  tool output/state/duration、locale、service epoch/opening incarnation/remove、child
  unavailable recovery、同字节新 image allocation／distinct occurrences/source keys，
  全部有参考／identity 回归。>1MB 单消息保留整段 CRLF Unicode fence 与末尾 definition。
- 三 crate ck／ckt 通过，nextest 242／242 通过。AppKit 默认与 `nsh-gpui` 产品 check
  通过；client ck／ckt 通过，两 feature 下 wrapper reading fixture/metrics 各 10／10
  通过（包含 1000／5000 fixture）；没有启动 GUI 或用户服务。
- scoped rustfmt 与 `git diff --check` 通过。普通 scoped Clippy 通过；`-D warnings`
  被基线未改 `ui-message/src/presentation.rs:266/267`、`view/header.rs:52` 的三个
  `collapsible_if` 阻断，没有为了通过检查修改无关代码或禁用 lint。

### Complexity／remaining gates

完整投影、payload 比较与 keyed reconciliation 仍 O(N + payload comparison)，新行
暂存和 old RowId index 为 O(N)；每轮完整投影仍会创建临时 Arc record。没有声称
整条 pipeline O(delta)，没有字节预算／row-owner virtualization／native view 上限。
owner-local request 随原阅读 owner 保留，不是全局 cache，也还没有 hidden 释放策略。

按 supervisor 决策不扩大到无 fenced-ready 的 demand gating；业务 evidence／draft／
ACK／Unknown 持续 live。下一阶段 source fence、atomic Ready、show-before-ready shield、
Copy/selection/anchor/follow 规则、具体文件和回归门禁见 [generalization.md](generalization.md)。
通用几何核心、真实第二个非消息消费者和 `octarium-ui-scroll` 提取仍是最终开放目标。
两个宿主只做 feature/headless 验证，完整 Gate A、冻结源三次 A/B、5000 native/full
interaction、live-native-object/heap attribution 与内存收益全部保持未验收。

## P1 首批共享路径优化

本节为 P0 后的实施增量，不回写前面历史测量为优化后的结果。

### 子代理相同读取不再重建行投影

`crates/ui/ui-subagents/src/reading.rs` 仍完整处理 `ChildConversation`、
`Presentation::update_read`、状态和 carried／refresh 标记；只在 presentation
报告无变化且上一份 reading 不是 Unavailable 时复用原 rows Arc。canonical 与
live 文本直接借用，不再先复制两个 String。locale 更新和 unavailable 恢复仍重建，
typed tool 输出／状态／耗时、canonical 内容变化也不能被 revision 相等短路。

确定性测试使用仅测试编译的投影计数：初次读取加 32 次相同读取，实际
`rows::project` 从旧实现的 33 次降至 1 次；测试同时检查外层 reading／rows
身份、刷新标记消除、内容变化、语言、工具状态和可用性恢复。这里只减少无变化
路径的投影、临时分配与比较，不代表有变化时已经增量投影或总内存下降 32/33。

没有直接启用 `ActivityGroups::refresh`：当前该路径的子行 `sent_at`／聚合头
等元数据不能在所有变化上替代完整 rebuild。需要先补拓扑与元数据守恒契约，
不能用 changed-row 提示代替完整正确性条件。

### 每个会话宿主只复制所需模型

`apps/octarium-client/src/nsh/window/session/hosts/model.rs` 新增 app-local
`HostModel`，`hosts.rs` 改为借用 published model、先按 workspace／key／
incarnation／retirement 筛选，再复制匹配会话。保留 request、connected、
workspace、service、permission watermark 和 error，不复制／保留其他会话、
registry、files、Git、session-tabs 等应用负载。正常唯一 key 的 publication
对应 0 或 1 行；不改变原先对输入行的过滤语义。

这消除了每个宿主先完整 `Model::clone` 再 retain 的临时复制，以及该宿主长期
保留非 composer 数据的问题。仍需按宿主扫描源 sessions、复制匹配行，并保留
composer 原有 custody；不能称为 O(delta) 或有界的整个阅读器。

`conversation.rs` 从原 app model 读取 opening 状态，从窄模型读取宿主空态。
retired 信号在源为空时仍被订阅；本地错误继续桥接回 app。草稿／精确 ACK／
IME／原生撤权与关闭保护逻辑没有搬进缓存或通用模块。16 项宿主协议测试通过，
包括两个新增模型回归；空投影本身不是 native Adopted 或允许销毁的证明。

上述两个补丁均位于当前 AppKit／GPUI 共享 NSH 路径，不新增平台算法。
它们不是通用滚动虚拟化；独立 `octarium-ui-scroll` 与第二个消费者仍为最终门禁。
S1 的纯滚动 fixture 不含宿主 publication／子代理重复读取，不能用其旧结果
验收这两个补丁的内存收益；后续需要 S2／S3 与 inspection 重复读取的双宿主 A/B。

## 如何运行

默认构建即可使用，不需要再传 `--features scroll-memory`：

```sh
cargo run -p octarium-client -- --scroll-memory --messages 1000 --cycles 30
```

`--messages` 范围为 1–5000，默认 1000；`--cycles` 是测量轮数，范围为 1–30，
默认 30，另有固定 2 轮预热。消息数量太少导致没有正滚动范围时会明确失败。
先使用小规模试跑，再运行大规模场景；不要对现有用户进程驱动该实验。

建议以独立 runner 保存产物，而不是只观察终端输出。先构建，再把 executable
复制到不会被并行 Cargo 命令替换的位置；确认复制前后与副本 SHA-256 一致后运行：

```sh
cargo build -p octarium-client --bin octarium-ui --features scroll-memory --locked --offline
# 将该 executable 固定到自己的测量目录，核对 SHA-256；不要与正在被构建的路径共用。
PYTHONDONTWRITEBYTECODE=1 python3 scripts/scroll_memory.py \
  --binary /absolute/path/to/fixed/octarium-ui \
  --messages 1000 --cycles 30 --runs 3 --timeout-seconds 690 \
  --output /absolute/path/to/new-artifact-directory
```

`--binary` 必须为显式已有 executable；`--output` 必须不存在。runner 不代替构建，
`--runs` 范围为 1–3，首个失败即停止。可用 `--stack-after-seconds 10` 在隔离子进程
运行期间捕获一次 CPU sample；这不是分配栈。大规模首次挂载应使用较短安全期限
渐进试跑，不因默认上限允许 5000 条就直接在用户进程上运行。

GPUI 使用同一个 runner 与参数，不再拒绝诊断模式：

```sh
cargo build -p octarium-client --bin octarium-ui-gpui --features nsh-gpui,scroll-memory --locked --offline
# 同样固定并核对 executable 副本，然后替换上面的 --binary 路径。
# 最小 GPUI 诊断构建可以使用 --no-default-features --features nsh-gpui,scroll-memory。
```

两端按 host 分目录保存；同一 fixture 不保证相同文字度量或实际 viewport。
诊断配置中的 `viewport_points` 是请求的外窗尺寸，实际几何在最终 driver 记录中。

不带诊断参数的启动仍走正常产品路径。`--no-default-features --features nsh`
可明确排除诊断模块；`--no-default-features` 仍保留原 headless IPC 构建边界。

## 反馈证据与失败条件

初始锁定的 NSH 0.5.0 与当前 0.5.1 公共 `ScrollEvent` 均不提供命令应用
watermark。计数名称因此为
`matched_scroll_observations`，含义是发出请求之后收到目标位置匹配的观测，
**不是 applied-command ACK**；无法排除延迟到达的同位置旧回调。

引擎 `watch_scroll` 几何变化单独使稳定窗口失效，不冒充 native 回调。
新的 native/layout 观测后要求至少 250 ms 无变化；测量阶段冻结内容与视口尺寸。
最终采样后仍复核稳定窗口和顶部目标；预热中正滚动范围塌缩也会失败。
固定内容每轮要求精确的正行作用域数量，完成后卸载阅读树并要求全部释放。

这些条件比任意 sleep 强，但仍不能证明原生队列排空、render-idle 或实际 paint。
计数对象只是顶层行作用域，不是全部 NSView、CoreText、订阅、图片或分配块。
未测跨视口选择、物理滚轮、帧时间、输入延迟、完整原生对象存活或 heap stack。

## 持久测量产物

每个目录含 manifest（HEAD、dirty tree、源文件/二进制 SHA-256、dev 构建命令、
OS/硬件/字体/视口/配置）、NDJSON 和 stderr。fixture 使用版本化的
FNV-1a 64 位校验，不作为密码学身份。主题为 Modern adaptive tokens，未固定
OS appearance；这些运行不能用于严格 A/B 比较。工作树另有并行变更，manifest
记录运行前快照，并非对并发修改期间构建来源的原子证明。

后续 `scripts/scroll_memory.py` 还保存运行后的源文件／binary 指纹及有界的
外部内存轨迹；binary 前后不一致会使整体失败。source 前后快照会同时记录，
但当前不会因 source drift 单独判失败，`complete: true` 只表示该 executable
通过观测协议，不表示固定源码／appearance 的 Gate A 已通过。OS appearance
仍未固定；其他进程与并行构建也可能干扰耗时。外部 250 ms 样本的最大值只是
观测最大值，不保证捕获瞬时峰值。

### 默认构建短测：1000 条，2 轮预热 + 1 轮测量

产物：[2026-11-14-default-1000-canary](artifacts/2026-11-14-default-1000-canary/manifest.json)
及 [summary](artifacts/2026-11-14-default-1000-canary/summary.json)。

- 退出码 0，`complete: true`，外部耗时 33.865 秒。
- 1000 行、1000 sections；源文本 105500 字节，投影文本估计 108000 字节；
  fixture checksum 为 `8956500581902752316`。
- 总计 69 次命令、51 次匹配观测；额外 18 次命令发生于预热修正。
- 采样时 created/live 为 1000、disposed 为 0；卸载后 created/disposed 为
  1000、live 为 0。
- 启动 footprint 31556664 字节；唯一测量样本为 288703784 字节
  （约 275.33 MiB）；卸载后样本为 188318992 字节（约 179.59 MiB）。
  卸载前后 resident 分别为 414416896、414973952 字节，不能混同 footprint。
- 这只是工具和基本生命周期的 canary，不是 30 轮 plateau、峰值采集或泄漏结论。

### 较早的 1000 条 / 30 轮尝试：未完成

产物：[2026-11-14-1000-30cycles](artifacts/2026-11-14-1000-30cycles/manifest.json)
及 [summary](artifacts/2026-11-14-1000-30cycles/summary.json)。

请求三次隔离运行，但第一次失败后即停止；不是三次结果。
该次约 61.710 秒，仅完成 2 轮预热和 6 个测量周期，第 7 个测量周期
（零基 cycle 8、step 15）以 `measured engine layout geometry changed` 中止。
引擎内容高度从冻结的 `109850.5` 变为 `109822.5`，差 28 点；当时 native
仍报告 `109850.5`。这提示还有迟到的布局修正，具体 owner 尚未归因。

六个测量样本的 footprint 首/末为 284378360 / 284345592 字节，最大为
285426936 字节。此前顶层行作用域保持 1000，但不能据此排除其他对象增长。
失败时没有完成正常卸载检查，不把该次结果当作稳定基线。

### 5000 条首次挂载试跑：外部超时，未开始滚动

产物：[2026-11-14-5000-ramp](artifacts/2026-11-14-5000-ramp/manifest.json)。

外部执行环境在 160 秒超时终止了这次尝试。NDJSON 只有启动样本、零条滚动
命令，没有最终协议结果或 summary；终止后确认没有遗留该隔离 UI 进程。
启动 footprint 为 56181792 字节，不能代表挂载峰值或超时前的最后内存。
状态为 **ABORTED / INCOMPLETE**，不是 OOM 证明，也不是没有泄漏的证据。

### 固定二进制：1000 条／30 轮单次完成

产物：[manifest](artifacts/2026-11-14-fixed-enabled-690s-1000-30cycles/manifest.json)、
[summary](artifacts/2026-11-14-fixed-enabled-690s-1000-30cycles/summary.json)、
[运行 summary](artifacts/2026-11-14-fixed-enabled-690s-1000-30cycles/run-1.summary.json)。

- runner 与子进程均成功：`complete: true`，1 次隔离运行，2 轮预热 + 30 轮
  测量，退出码 0，总耗时 311.560816125 秒。
- 固定 executable 为 `/tmp/octarium-scroll-enabled.K7001p/octarium-ui`；前后
  SHA-256 均为 `c662f124f74f315272a34af3f362bfe4af5a7e2fb7c06655874ae4d9bd1dab46`。
  dev 构建后复制并校验，不依赖临时副本长期存在，manifest 保留身份。
- 562 次滚动命令、544 次匹配观测；其中 18 次额外预热修正，不是 applied ACK。
  测量期内容高度 `109850.5`、视口 `1180 × 780` 未改变。
- 30 个测量样本 footprint 首／末为 288556328 / 292324648 字节；
  最小／最大为 288556328 / 293127464 字节（约 **275.19–279.55 MiB**），
  中位数 292914472 字节。首末增加 3768320 字节（约 3.59 MiB）。
- 外部 1222/1222 次内存采样可用，观测最大 footprint 为 293963048 字节。
- 固定测量期间 created/live 为 1000、disposed 为 0；卸载后 created/disposed
  均为 1000、live 为 0。卸载后的 footprint 为 191235344 字节（约 182.38 MiB），
  resident 为 419987456 字节；不能据此把 resident 不下降解释为对象未释放。
- 源码前后快照不同；binary 身份固定但构建期间源码不是原子快照。只完成一次，
  没有固定 OS appearance，没有 native live-object／分配栈和帧时间证据。
  不把它称作已接受的平台、无泄漏或完整基线，也不据此宣称优化收益。

两次紧邻的失败尝试同样保留：

| 产物 | 结果与原因 |
| --- | --- |
| [hardened-1000-30cycles](artifacts/2026-11-14-hardened-1000-30cycles/summary.json) | 子进程 30 轮完成、退出 0，但运行期间 binary SHA-256 改变，整体明确失败 |
| [fixed-binary-1000-30cycles](artifacts/2026-11-14-fixed-binary-1000-30cycles/summary.json) | 复制到的 executable 恰为排除 feature 的并行构建；stderr 为 `--scroll-memory requires a build with --features scroll-memory`，零协议记录，不是测量结果 |
| [fixed-enabled-1000-30cycles](artifacts/2026-11-14-fixed-enabled-1000-30cycles/summary.json) | binary 固定，但在 420.030 秒仅完成 28 轮，外部 deadline 中止；未冒充 30 轮成功 |

### 5000 条分阶段试跑：首次引擎 commit 热点

产物：[run summary](artifacts/2026-11-14-stages-5000-ramp/run-1.summary.json)，
详细阶段、CPU 栈与锁定源码机制见 [引擎归因](engine-attribution.md)。
fixture／投影／行作用域构造累计为 32.195 / 89.146 / 103.507 ms，随后在首次
引擎 commit 期间长时间未到达滚动。90.063 秒外部期限中止，零命令、零测量轮；
354 次外部观测的最大 footprint 为 1011582800 字节（约 964.72 MiB）。

engine thread 的 1766 个 CPU 样本中，1689 个落在 `reconcile_region` 的
release-bookkeeping 分支；`forget_released → HashMap::retain` 为 1537 个。
这是 CPU 热点归因，不是分配／保留栈，不能证明泄漏或 O(N²)。下一步应在
可维护的上游／独立源码中核对 region 次数、host 集合规模和真实释放量，
再决定是否优化清理或应用侧 owner 窗口；不修改 registry 缓存或盲目升级。

### 当前 NSH 0.5.1 双宿主短测

两端 20 条的 2 轮预热 + 1 轮测量均通过，产物分别为
[GPUI](artifacts/2026-11-14-dual-host-gpui-20-canary/summary.json) 和
[AppKit](artifacts/2026-11-14-dual-host-appkit-20-canary/summary.json)。
两端均验证 20 个行作用域创建／释放、最终 live 为 0；这是接线与退出验证，
不代表选择、IME、无障碍或完整性能验收。

GPUI 1000 条短测见 [manifest](artifacts/2026-11-14-gpui-1000-canary/manifest.json)、
[summary](artifacts/2026-11-14-gpui-1000-canary/summary.json) 和
[运行 summary](artifacts/2026-11-14-gpui-1000-canary/run-1.summary.json)：

- 固定 binary SHA-256 为
  `a97d7223d00fdc0da90395a58d864a23c6f728b633f1f61350a07f8a46e5a2d3`，
  29.890 秒，2 轮预热 + 1 轮测量，退出 0、协议成功。
- 68 次命令、51 次匹配观测；1000 个作用域创建／释放，最终 live 为 0。
- 测量 footprint 507807088 字节（484.28 MiB），外部 117/117 次内存观测可用，
  最大 footprint 507856240 字节；卸载后 footprint 406603096 字节。
- 实际 viewport 为 `1180 × 752`，内容高度 `109962.5`，不同于此前 AppKit 的
  `1180 × 780`。字体 fallback、appearance、构建和宿主不同；不能拿这些绝对值
  作公平 A/B、计算某端优化收益，或当作 30 轮／三次完整基线。
- 5000 条 CPU 归因和 1000 条完整 30 轮记录属于此前 0.5.0／AppKit；当前宿主
  与版本不能直接继承结论。GPUI 完整 30 轮、5000 条和 S2–S8 仍开放。

## 验证结果与限制

### P1 首批补丁的当前验证

- 默认与 `nsh-gpui` 的 client ck／ckt、ui-subagents／ui-sessions 检查通过；
  受影响包的 all-features、no-deps clippy（`-D warnings`）通过。
- 使用隔离 daemon wrapper 运行受影响包全部 lib 测试：
  `python3 scripts/test_client_daemon.py -- cargo nextest run -p octarium-client
  -p octarium-ui-subagents -p octarium-ui-sessions --lib --locked --offline
  --no-fail-fast`：**421/421 通过**。其中包括 16 项宿主协议测试、子代理投影
  计数／内容／工具状态／locale／恢复回归。最初未用 wrapper 的运行有 8 项
  测试明确要求 wrapper；补齐测试环境后全部通过，未修改测试来跳过检查。
- 最新 workspace fmt 与 `cargo check --workspace --all-targets --locked --offline`
  通过。完整工作区 clippy／测试尚未通过：并行变更的
  `crates/ui/ui-message/src/view/tests/compact_items.rs:601:1` 产生
  ``error[E0428]: the name `typed_item` is defined multiple times``，此前定义于
  `crates/ui/ui-message/src/view/tests/compact_items.rs:572:1`。workspace clippy
  另仍报告该包 presentation/header 的三处 collapsible-if；未覆盖他人修改。
- 以上确定性与编译结果不替代双宿主原生内存 A/B；本轮没有新增原生 footprint
  收益记录，也没有完成通用滚动模块或完整 Gate A。

### 历史 P0 验证记录（不是当前 P1 阻塞清单）

以下保留各次执行当时的结果和计数；最新状态以上一小节为准。

- 默认配置 `cargo ck -p octarium-client`、`cargo ckt -p octarium-client` 通过；
  client scoped clippy（all-targets、all-features、no-deps、`-D warnings`）通过。
- 双宿主接入后、并行工作树再次变更前，scoped nextest 共 37 个
  launch／scroll_memory 测试通过，覆盖
  确定性、隔离、输出失败、常量空间聚合、几何冻结、最终采样后位置变化、
  预热正滚动范围塌缩、32 条几何尾迹及统一阶段时钟。它们不替代原生验收。
- `PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s scripts
  -p test_scroll_memory.py -q`：39 个测试通过。新增 host 元数据／历史兼容验证；
  覆盖严格协议、内存缺失、
  hash/FIFO/路径和 deadline、流量预算、超时／中断／子孙进程清理等；
  Python 合成 executable 不替代真实 NSH 试跑。
- `--features nsh-gpui` 的 ck／ckt、双 binary 构建和
  `--no-default-features --features nsh-gpui` 检查通过；此前
  `--no-default-features --features nsh` 和 headless `--no-default-features`
  检查也通过。headless 有原有 `set_wake`/`parsed` dead-code warning。
- 默认构建原生短测及后续固定 binary 30 轮观测如上；所有 native 试跑均为
  显式诊断模式，没有启动默认产品 App 来接触用户状态。
- GPUI 接入前的一次 `cargo check --workspace --all-targets --locked --offline` 通过；
  本任务 launch/scroll_memory Rust 模块 scoped rustfmt 通过。workspace fmt 因
  并行变更中的 `crates/ui/ui-message/src/view.rs`、`view/media.rs`、`view/reading.rs`
  与 `view/tests/compact_items.rs` 未通过；未改写这些文件来掩盖结果。
  全 workspace clippy 曾通过，但最终重跑因并行工作树中非本任务的
  `crates/ui/ui-message/src/presentation.rs:266:5`、
  `crates/ui/ui-message/src/presentation.rs:267:9` 和
  `crates/ui/ui-message/src/view/header.rs:52:5` 的
  `error: this if statement can be collapsed` 未通过；不覆盖这些修改。
- 完整工作区测试**未全绿**。第一次在
  `apps/octarium-client/src/nsh/window/tests/files/drag.rs:49:9` 失败：
  `assertion failed: editor.view().documents == before_documents`。
  随后该测试单独复跑通过。最后一次完整运行在
  `apps/octarium-client/src/nsh/window/tests/terminal.rs:52:13` 失败：
  `terminal navigation stalled`；client suite 为 248 passed / 1 failed。
  该终端测试单独复跑也通过。较早一次完整测试运行已执行 861 passed / 1 failed /
  11 ignored，在 `octarium-host` 停止：
  `backend_host::binding::tests::runtime_dependencies::production_recovery_uses_fresh_adapter_after_actual_failed_candidate_join`
  于 `crates/host/src/backend_host/binding/tests/runtime_dependencies.rs:450:9`
  触发 `assertion failed: Instant::now() < deadline`，未跑完后续全部包。
  保留失败事实，不宣称工作区全绿，也未修改其他任务代码。

### 历史 P0：通用化设计补入后的复核

- 39 个 Python runner 测试通过；本任务 Rust 文件的 scoped rustfmt 与
  `git diff --check` 通过；142 个本地文档链接目标及产物 JSON 校验通过。
- 此时重跑 client `ckt` 和 workspace check 被并行变更阻塞：
  `apps/octarium-client/src/nsh/tab_activity.rs:147:1` 的
  ``error[E0583]: file not found for module `tests```。
  缺少 `apps/octarium-client/src/nsh/tab_activity/tests.rs`。
  这次 scoped nextest 没有执行，不用此前 37 个通过替代本次验证。
- 完整工作区测试停在编译阶段：
  `crates/ui/ui-sessions/src/composer/macos.rs:83:52` 报
  ``error[E0308]: `?` operator has incompatible types``，实际为 `Retained<NSFont>`、
  预期 `NSFont`；`crates/ui/ui-sessions/src/composer/macos.rs:92:9` 报
  ``error[E0560]: struct `EditorMeasure` has no field named `minimum_height```。
  这些是编译器诊断的摘要，不是本任务改动或原生行为结果。
- workspace fmt 被 `crates/ui/ui-sessions/tests/composer_metrics.rs` 等并行文件
  的格式问题阻塞；workspace clippy 仍因前述 ui-message 三处 collapsible-if
  未通过。没有为了获取全绿而修改其他任务文件。

## 运行中 UI 复核

最新一轮见 [有符号 UI 复核](latest-evaluation.md)：PID 5699 的一分钟 footprint
约 1.87–2.03 GiB，malloc allocated 约 1.9G／600 万块。匹配的 executable／dSYM
已解析出 terminal 网格绘制、composer 单行 clone／drop 和 NSH region 清理三条
路径；它们是 CPU 样本归因，不是 retained memory 的类型归因。没有优化前后 A/B。
composer 窄字段借用、terminal 保守 run／有界 draw-local 复用及共享行安全子集
已实现并通过独立评审；后续继续原生测量与通用窗口；
不能把当前负载全部解释为消息滚动。详见报告中的进程边界与数值口径。

以下是较早一轮 [现场评估与路线优先级](live-evaluation.md)，与最新进程分开：
该轮只读观测 AppKit UI，
未重启或驱动交互：footprint 约 1.5–1.6G、malloc allocated 约 1.7G／540 万个
块，一分钟差分 CPU 平均约 46% 单核。没有固定源码与旧新 executable 的 A/B，
因此不证明两个 P1 补丁已降低进程内存，也不将未控制交互的采样称为空闲。
已实现的共享行子集及后续按需释放与通用窗口仍对准当前 eager／retained ownership，
先补有符号构建及聚合计数以确定具体收益。daemon 留页单独分析。

## 下一步与推进条件

1. 保留 1000 条固定 binary 的首次完整结果；冻结源码／构建、OS appearance
   和测量环境，再完成三次同配置运行。source drift 记录不等于固定源码验收。
2. 沿 [引擎归因](engine-attribution.md) 验证 5000 条首次 commit 的协调／清理
   工作量，补操作次数与规模对照，再选择可维护的候选；不放宽几何阈值、取消
   安全上限或把 CPU sample 当作内存分配栈。
3. 1000 条尾迹已确认引擎 content-root 真实尺寸修正，尚缺文字 leaf 归因和较早
   测量期 28 点变化的单独复现；补真实 native live owners、分配栈及响应时间。
4. P1 首批两个小补丁已实现，后续补 S2／S3 与 inspection 重复读取的
   双宿主测量；共享不可变行安全子集已实现，仍需测量；5000 条完整滚动与
   S2–S8 仍未覆盖。共享行／文本请求与 lazy Copy 子集不等于按需阅读资源、
   虚拟化或图片共享；后三者仍未实施，不能报告原生内存收益或关闭其正确性门禁。
5. AppKit 与 GPUI 各自完成当前版本基线；P3 用同一纯几何 interface 完成首个
   阅读器，再通过第二个非消息列表验证复用，最终提取 `octarium-ui-scroll`。
   不为了提前抽象新增空 crate；最终也不能只停留在会话页私有实现。
