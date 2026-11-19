# 最新有符号 UI 复核 — 2026-11-14

## 结论与范围

这次运行中的 AppKit UI 已能解析 Rust 函数和行号。相较
[上一轮无符号现场评估](live-evaluation.md)，新增的证据是：

1. **最新进程的主线程有明显的终端绘制热点**，不是只有 transcript／滚动负载。
2. **composer 的只读状态判断仍会复制并销毁整个 `SessionRow`**，包括与判断无关的
   settings 数据；窄 HostModel 没有消除该模型内部的这类复制。
3. **NSH 0.5.1 的区域清理扫描仍在真实运行中出现**，但占比随进程与采样窗口变化，
   不是一个固定的全局占比，也不能直接认定为主要内存 owner。
4. 当前仍约有 **1.9G malloc allocated、约 600 万个分配块**。共享行、按需 reading
   与通用窗口仍有必要；本次没有优化前后受控 A/B，不能计算已落地 P1 的内存收益。

本轮只做进程身份查询、CPU sample、vmmap summary、数值时间序列和源码核对。
未启动、重启、关闭、滚动或切换用户应用，未读取终端／聊天正文、草稿或存储。
用户交互、PTY 输出、后台 publication 未固定；不能称为 idle benchmark。
采样工具自身有开销。没有 heap allocation stack 或 live-object 类型普查。

## 1. 先分清两次运行

| 项目 | 第一个被观测进程 | 本报告主要研究的最新进程 |
| --- | --- | --- |
| PID | 91220 | 5699 |
| 启动时间（+0800） | 22:01:49.437 | 22:14:01 |
| sample 时间 | 22:12:01，5 秒 | 22:18:05，5 秒；22:19:41，3 秒 |
| loaded image UUID | `04F9324A-4292-3CD2-A48F-C100958C5F7A` | `AD13A88F-F81B-31D1-87F5-374A176CEE4A` |
| disk executable／dSYM UUID | 与 loaded image 一致 | 与 loaded image 一致 |

采样期间分别即时核对了 executable、loaded image、dSYM 的 UUID；早期磁盘核对
输出未单独落盘。最新进程在 22:47:44 再次核对，PID 5699 仍在运行，磁盘 executable／
dSYM UUID 与两轮 sample 的 loaded UUID 一致，输出另存为 `identity-check.txt`。
该次磁盘 executable SHA-256 为
`0a793ab67329115760eddefa38560b0fbf8e5f60da6e72dd9b11e74d957604cb`。
应用栈主要为 `???` 的限制已解除；系统框架仍可能有未知符号。运行时采样能看到
`Composer<...HostModel>`，因此至少窄模型类型已经进入这次 executable 的实际执行。
没有冻结源码／build manifest，不把 UUID 匹配扩大解释为“全部当前工作树均已打入”。

22:15:06–22:16:06 对 PID 91220 的 31 次内存查询全部 unavailable，
**没有可用的 UI 连续趋势**；该记录本身不证明 unavailable 的原因。
之后确认运行的是 PID 5699，不与 PID 91220 拼接。进程替换不是本研究执行的操作，
两轮进程也不与上一报告 PID 29355 合并。

## 2. 最新进程内存与一分钟负载

PID 5699 的时间序列为 **22:18:05–22:19:05 +0800**，每 2 秒一次，共 31 次成功
查询；同时核对 `ri_uuid` 与 `ri_proc_start_abstime`，没有 PID 复用或进程替换。

| 指标 | 本次观测 |
| --- | --- |
| 当前 physical footprint | 1912.02–2076.72 MiB（约 1.87–2.03 GiB） |
| footprint 起点 → 终点 | 2127514528 → 2154810296 bytes，约增加 26.03 MiB |
| 当前 resident | 2149.80–2199.16 MiB |
| 差分 CPU 平均／中位 | 203.50%／177.40%，一个核为 100% |
| 差分 CPU 范围 | 48.96%–330.36% |
| vmmap 生命周期 footprint peak | 2.3G |

CPU 用 `proc_pid_rusage` user／system Mach ticks 的差分乘以本机
`mach_timebase_info = 125/3` 转为纳秒，再除以实际间隔；不是把 ticks 当纳秒，
也不是把 `ps %cpu` 的平滑值当差分。min／max／平均不是同一时刻；resident 与
footprint 口径不同，不相加。

这一分钟存在上升和回落，不是持续单调增长。起终点增长不证明泄漏，回落也不证明
无泄漏；与上一进程的 46% CPU 不构成回归 A/B，现场终端／交互负载不同。

### malloc 与图形相关区域

22:18:05 → 22:19:40 的两次 vmmap summary：

- malloc allocated 都约 **1.9G**；总分配块 **5954498 → 6040826**，增加 86328。
- DefaultMallocZone allocated 约 **1.8G**。summary 报 total fragmentation 0K／0%；
  这是工具聚合口径，不解释为“绝无碎片”。
- Malloc Small resident 约 **1.5G**。Large(empty) resident **36.2M**；
  Small(empty) resident **21.1M → 49.2M**。empty 留页不是仍存活的业务对象。
- CoreAnimation resident **57.6M**；IOAccelerator graphics **10.4M → 10.1M**，
  另有普通 IOAccelerator **64K**；IOSurface resident **43.7M → 65.5M**。
- 另有 `owned unmapped (graphics)` resident **114.5M**，不能漏掉此图形分类。

这些分类不能简单换算为独立显存；图形与 malloc 表也不能当互不相关的业务 owner
直接求和。主要已分配体量仍在普通堆，但其中可能包括编码图像、绘制和文本数据，
不能凭 region 名称排除图片，或将 1.9G 全归给 transcript。

同一分钟 release daemon PID 16236 footprint 约 377–772 MiB，平均差分 CPU
15.50%。它是独立进程；没有在本轮确认 UI 当前连接身份，不与 UI 内存合算。
较早 daemon vmmap 仍显示 empty-large 留页和较高碎片，详见原始产物。

## 3. 真实 CPU 热点：三条路径

下面均为 **某个线程中带该调用祖先的 sample 占比**，不是函数调用次数、CPU 百分比
或分配字节数；父子节点不可相加。解析时只累计该函数本身的并列节点，没有再累计
它的 `retain`／`contains_key` 后代。

### A. 主线程：终端逐单元格绘制

| 包含的调用 | 22:18:05 主线程 524 samples | 22:19:41 主线程 452 samples |
| --- | --- | --- |
| `Ticker::tick` | 492／524 | 450／452 |
| `CA::Transaction::pop` | 396／524 | 394／452 |
| terminal `Grid::draw` | **371／524（70.8%）** | **364／452（80.5%）** |

第一轮按最外层 Grid 调用分支累计 267 + 81 + 23；不重复累计同一调用栈中再次
出现的 Grid 节点。早期即时汇总的 375 已在独立复核后更正为 371。

真实调用链包括：

```text
Ticker::tick → CA::Transaction::pop → NSViewBackingLayer display/draw
→ octarium_ui_terminal::view::platform::Grid::draw
→ NSColorSetWithFillAndStroke → ColorSync / color-profile checks
```

另有文本绘制、单元格填充等分支。它证明终端绘制在这些窗口中很热，不证明终端
占 80% 的整个进程 CPU，更不证明它保留了大多数堆对象。

当前源码与栈一致：

- `crates/ui/ui-terminal/src/view/platform.rs:348–350`：`Grid::draw` 忽略 `_dirty`，
  进入 paint；`crates/ui/ui-terminal/src/view/platform.rs:801–851` 遍历全量 frame
  单元格，逐格解析 background、`setFill` 与填充。
- `crates/ui/ui-terminal/src/view/platform.rs:760–775,1008–1015`：颜色解析调用
  NSColor factory，应用侧无颜色缓存。不能据此断言 AppKit 每次都新分配对象。
- `crates/ui/ui-terminal/src/view/platform.rs:867–924`：前景、文字属性和 decoration
  也按单元格处理，含无实际 decoration 时仍执行的 `setFill`。
- `crates/ui/ui-terminal/src/view/platform.rs:1169–1212`：拒绝 stale／相同 frame
  身份，否则 `setNeedsDisplay(true)`；没有 cell damage plan。
- `crates/ui/ui-terminal/src/view/host.rs:357–389`、
  `crates/ui/ui-terminal/src/controller.rs:925–939` 已有 unchanged／hidden 门禁。
  **不能仅因存在 16-ms timer 就声称每 16 ms 无条件重绘。**

近期应把 terminal 单独列为性能分支：先计数 draw／invalidation reason、dirty-area
比例、frame sequence 和绘制耗时，再验证可见区域／dirty 单元格限制、相邻同色
背景合并、避免无效颜色设置及有界颜色／文字属性复用。不要直接引入无界 glyph cache，
也不要为减少绘制破坏 IME、主题／缩放和 hidden→visible 刷新。

### B. 引擎线程：publication 与 composer 的 clone／drop

两次 `run_component_tasks` 分别为 **254／524** 和 **295／452**；包含应用
`with_connection` timer callback 的主要分支分别为 **246／524**、**289／452**。
这条分支包含 poll、batch 后的 reactive 更新与 composer 状态计算，不能都叫作
“16-ms 空轮询开销”。样本看不到每秒 publication 次数。

可解析到：

```text
with_connection timer / batch → reactive computations
→ Composer<HostModel>::send_disabled / attachment_remove_disabled
→ handoff_pending → desired_source
→ reactive read_value → SessionRow::clone
```

也有 `desired_source` 下销毁 `SettingsView`／`Vec<SettingChoice>` 的分支。
晚一轮单个分支在 `send_disabled` 为 144／452，其中 `desired_source` 下的
settings 销毁为 138／452；这些为嵌套样本，不再相加。

源码的具体问题：`crates/ui/ui-sessions/src/composer/state.rs:409–420`
`fn desired_source(&self) -> Option<Source>` 通过 `self.current.get().map(...)`
取得完整的 owned `SessionRow`，实际只需要 key 和 composer 的 slot／binding／
restoration。`crates/ui/ui-sessions/src/composer/state.rs:798–807` 的
`handoff_pending` 调用该函数，`crates/ui/ui-sessions/src/composer/state.rs:966–975`
的 `send_disabled` 又调用 handoff，并再次 get current 读取 sendable。

此处适合优先使用 tracked borrow／窄事实计算，避免只读判断临时复制整行；必须
保留原 reactive 订阅、authority、handoff／ACK／IME 语义，不把等待交接简单缓存为
永远可发送。其他 clone 栈还来自整个应用 Model 读取，需要分别量化。

这也是窄 HostModel 的边界：它避免 **跨会话／跨子系统** 的整 Model 复制，不保证
composer 读取 **单个匹配会话内部** 时不再递归复制。运行时类型栈明确包含该窄模型。

### C. 引擎线程：NSH 区域清理扫描

PID 5699 的 `forget_released` 为 **101／524（19.3%）**、
**61／452（13.5%）**。较早 PID 91220 同一路径为 **235／424（55.4%）**，
不可拼接成一个占比。该热点持续存在，但最新进程不只有它。

当前锁定版本 **nsh-core 0.5.1** 的确切机制：

- `nsh-core-0.5.1/src/core/views.rs:625–647` 的
  `fn reconcile_region(&mut self, region: u32, elements: Vec<RegionElement>)`
  在 `match_children(...)` 后调用 `self.forget_released(host, &mut inst);`。
- `nsh-core-0.5.1/src/core/views.rs:760–773` 的
  `fn forget_released(&self, host: NodeId, inst: &mut Instance)` 对该 host instance
  的 handlers／event_handlers／responders／bound 做 retain，predicate 查询
  host、owners、slot_hosts 和 adopted_host。不是只扫描变化区域，也不是全进程单表。
- `nsh-core-0.5.1/src/core/components.rs:3188–3196` 的 keyed Keep fast path
  只在 `match_children` 内提前返回；外层仍清理，没有 release-generation guard。

因此“稳定 key”不等于“此路径没有扫描成本”。是否采用 release-generation／精确
失效清理，需要 owner release、slot/adoption、callback 生命周期的上游契约测试；
本次没有改 Cargo registry、跳过清理或升级依赖。

## 4. 对优化顺序的修正

1. **最短闭环**：先针对 composer 的窄字段借用做确定性 clone／分配回归，原
   authority／ACK／IME 用例必须继续通过。这有真实运行栈支持，不必等待通用窗口。
2. **终端独立分支**：按固定可见 frame、持续输出、hidden 三场景度量绘制和
   invalidation；先降低单帧逐格颜色／文字处理，再判断需不需要 damage plan。
3. **publication 扇出与 region 扫描**：增加有界数值计数，关联 accepted publication、
   computed 更新、region patch、instance registry 大小及 cleanup 次数／耗时。
   先区分“更新太多”和“每次扫描太大”，不凭 sample 推导 O(N²)。
4. **共享不可变 transcript 行与文本准备复用继续推进**；P2 demand 与 P3 通用窗口
   解决 retained Rust owner 随历史增长，不能用 terminal 修补替代它们。
5. **内存收益验收**仍需固定 executable／源码、消息与会话规模、图片、viewport、
   PTY 输出和交互序列，补分配栈／live owner，并分别验证 AppKit／GPUI。

最终通用模块和第二个非消息消费者要求不变，见 [generalization.md](generalization.md)。
当前只是 AppKit 真机证据，不能声称 GPUI 出现同样占比或已完成其验收。

## 5. 可复核产物

仅本地目录 `/tmp/octarium-latest-ui-analysis.IcFTfa/`，未把机器二进制路径和完整
系统采样图提交进文档目录：

- `ui.sample.txt`、`ui.vmmap.txt`：PID 91220 的早期观察。
- `ui-5699.sample.txt`、`ui-5699-late.sample.txt`：最新进程的两轮有符号 call graph。
- `ui-5699.vmmap.txt`、`ui-5699-after.vmmap.txt`：最新进程 malloc／region 概况。
- `pid-5699/memory-timeseries.ndjson`、`pid-5699/timeseries-summary.json`：一分钟
  数值序列、进程身份与正确 Mach tick 换算。
- 根目录 `memory-timeseries.ndjson`／`timeseries-summary.json`：PID 91220 的
  unavailable 记录，只保留 daemon 连续数据，不作为 UI 趋势。
- `identity-check.txt`：22:47:44 的最新进程／磁盘 executable／dSYM UUID 与 SHA 核对。
- `daemon.vmmap.txt`：22:12 左右 release daemon 的独立 region snapshot。

报告没有分配栈或 retained-object 类型占比；“热点能解析”不等于“内存归因已完成”。
