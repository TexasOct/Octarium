# Main：常驻内存与长时间绘制延迟修改计划

状态：2026-11-15 源码复核后的实施计划；本轮只修改计划文档。
目标：在明确、可复现的产品工作负载下，UI 进程常驻 physical footprint
低于 **500 MB = 476.84 MiB**，同时消除固定内容反复使用时的持续 owner 增长，
避免以丢历史、破坏选择／IME 或冷返回长时间阻塞换内存。

最新响应退化观测见 [long-run-latency.md](long-run-latency.md)：当前采样将
framework region cleanup 与 daemon snapshot/chunk 编码提升为 P0 独立 scaling
实验，证实后的修复可先于完整虚拟化；不能仅优化 reader heap。

本文件是下一轮工作的排序入口；通用滚动的长期职责与交付门禁仍以
[generalization.md](generalization.md) 为准，测试不变量仍以
[implement.md](implement.md) 为准。不把已有规划重新标为已实现。

## 1. 当前证据与结论边界

### 1.1 已有观测，不是 A/B

[reading-updates.md](reading-updates.md) 的 PID 7590 快照显示 footprint 中位数
1824.07 MiB，malloc 已分配约 1.2G／340 万块，IOSurface 驻留约 355.9M。
它不是当前所有时刻的内存，也不是本次计划执行后的结果；进程与源码版本没有
锁定对应，不能用它计算优化收益。不同 VM 分类有交叠，不能相加作为对象预算。

如果只把 footprint 从 1824.07 MiB 压到 476.84 MiB，差额约 1347 MiB；
这只是目标规模，不是任何一项修复可以节省的量。仅堆优化也不能保证达标：
当前观测中的图形驻留已很大，必须独立解释 surface 数量、尺寸和生命周期。

### 1.2 当前源码支持的高优先级问题

| 层 | 当前行为与定位 | 对计划的影响 |
| --- | --- | --- |
| 会话宿主 | `apps/octarium-client/src/nsh/ui/app.rs:461–517` 为 retained host 创建 conversation，切换主要改变显示与几何 | 不可把 hidden 当作 reading 已卸载 |
| 阅读树 | `apps/octarium-client/src/nsh/ui/conversation.rs:473–479` 对全部行 keyed `each`；`crates/ui/ui-message/src/view.rs:107–163,223` 保留 section／子行，折叠主要隐藏 | 屏幕外与折叠后仍可能存在 Rust／响应式 owner；native culling 不能替代卸载 |
| 投影 | `apps/octarium-client/src/nsh/runtime/projection.rs:87–107` 给全部 observed session 投影；`crates/ui/ui-message/src/transcripts.rs:43–46,82–124` 保留 projector，其他 workspace 不因普通导航清空 | 需要 reading demand 与可重建派生数据预算；不能直接停止业务 observation |
| 更新 | `crates/ui/ui-message/src/rows.rs:240–285` 全投影后复用相等 Arc，仍有遍历／比较；未变 revision 已跳过 rebuild | 共享已经存在，不能把它再次作为新优化；随后量化尾部更新成本 |
| 文本 | `crates/ui/ui-text/src/document.rs:18–24,61–63,74–109` 的 source／context 与 OnceCell 随请求 owner 存活 | 应优先释放无需求 owner，而非加一个更大的全局文本缓存 |
| custody | `apps/octarium-client/src/nsh/window/session/hosts.rs:419–497` 与 `crates/ui/ui-sessions/src/composer/state.rs:238–262` 明确约束 retirement | 阅读释放不得调用 session close、host retirement 或清空草稿／ACK |

以上是保留链路，不是已完成的 heap allocation 归属。先通过可失败实验验证
各层的贡献，再决定是否进入对应修改。

### 1.3 不重复、也不误判的现状

- 隐藏终端 display cache 释放、agent snapshot 复用已在 main；不重复实现。
- 阅读状态相等写入的防护已存在，三项回归证明少发通知；不是 GB 级收益证明。
- 128 retained hosts 是 admission 上限，不是字节预算或 LRU。
- row Arc、局部文本请求复用、窄 HostModel 已存在，不能宣称全管线 O(delta)。
- 本次核对的投影计数测试已将额外 group header 分开计数；旧记录中 actual 6／
  expected 4 的失败不再作为当前确认阻塞。本轮没有重新执行测试，不能据此报绿。
- 曾怀疑 locale clone 不更新；`crates/ui/ui-message/src/locale.rs:14–24` 实际共享
  `Rc<RefCell<I18n>>`，`Transcripts::set_locale` 修改的是共享值，因此不立该伪 bug。
- 主目录存在其他并行修改。每一步记录 dirty-tree 与二进制身份，不覆盖其他 owner，
  不依据随时变化的全仓快照给本计划归因。

## 2. 先定义验收口径

### 2.1 两个独立成功条件

1. **不累积**：固定 source 集合、无新业务内容时，完成 warm-up 后反复滚动／
   折叠／切换，活跃 row、section、text request、订阅／任务等数量进入平台期。
   卸载后 disposable owner 精确返回其基线；核心节点数允许已知壳层／池差异但必须
   解释，node-ID capacity 与 live nodes 分开。RSS 不下降不能独自判泄漏或无泄漏。
2. **低于目标**：在下述冻结 workload 的 quiescent checkpoints，UI physical
   footprint 每次运行都低于 476.84 MiB；报告运行中峰值和分布，不用中位数掩盖
   某次超标。峰值是否也必须低于 500 MB 尚未由产品定义，不将其偷偷放宽为常驻。

初始验收候选为单窗口、一个活动阅读面、1,000 条固定文本历史、8 个已访问会话、
无活动图片模态与文件编辑、一个停止输出的终端。**这是建议的最小量级，不是已经
批准的产品支持范围**。随后加 5,000 条、32 个会话、2 MiB 单项、图片与相邻面板。
须记录每档 source 字节数、实际 viewport、字体、缩放、surface 数和 terminal 尺寸。
若只在空页面达标，不算目标完成。

建议将以下参数写成版本化 fixture manifest，评审确认后冻结，再进入行为改动；
不是将这些新建议冒充现有 runner 已支持的参数：

- `workload_v1` 固定 seed `1`，按 index `% 20` 分配 16 项 512 B、3 项 4 KiB、
  1 项 32 KiB 的确定性 UTF-8 payload；角色与 Markdown／code／ANSI 路由序列也
  固定并入 checksum。记录最终投影／包装前后字节，不拿目标长度代替实测长度。
- S2 初始固定 1,000 项，60 秒内每 100 ms 替换同一尾项，共 600 次；尾项在
  512 B–32 KiB 之间按固定序列变化，始终有界，无新历史追加。再分开测真实 append，
  其合理 source 增长不能算泄漏。
- S3 固定 1／8／32 个 source，每个 1,000 项；顺序往返 20 周期，前 2 周期为
  warm-up。S4 对固定 2 MiB output 折叠／展开 20 周期，不能每轮新建内容源。
- checkpoints 为初挂载稳定后、每周期返回同一首源并稳定后、全部 reading 卸载后；
  S2 另在最后一个 revision 已处理并稳定后采样。固定 1180×780 logical viewport，
  font／scale／terminal rows×cols 取基线 manifest 精确值，后续不得随 candidate 改变。
- footprint 目标档默认无 selection／AX／modal pin、无活动 IME、无 pending 操作；
  正确性另测这些 pins，单独报告 pinned bytes 和无法驱逐原因，不能靠取消它们过门禁。

**行为改动前置**：产品确认支持工作负载及其交互要求，完成 `implement.md` Gate A
的三次原生 baseline 与适用场景矩阵；PR-1 的小档跑通只允许完善诊断，不能替代
Gate A 或授权直接进入 PR-3/4。

无限长原文、无限会话／终端与硬内存上限不相容。虚拟化只限制 view owner，不限制
UI 持有的 canonical snapshot。若 source 自身突破预算，需要单独设计按需历史读取／
分页与原文 Copy 通路；不可在本计划里截断历史来假装达标。

### 2.2 测量纪律

- AppKit、GPUI 分开验收，每例 baseline／candidate 各三次、固定二进制与 source
  checksum。主产品优先 GPUI，但不把其结果替代另一宿主。
- fresh HOME／XDG／data／TMP，provider-free；不附着现有 daemon，不读取会话正文，
  不重启或给用户 UI／PTY 发信号。负载进程必须由 runner 创建并拥有。
- 原有 1 GiB 安全 ceiling 与运行时间限制先保持；大型基线若中止，保留失败证据并
  先测较小档，不能调高 ceiling 后称性能改善。延长 soak 需同时调整 driver、runner、
  watchdog 与输出上限，禁止无限日志／无限 profiler。
- “安静”用 revision 不再变化、队列／任务排空、布局稳定等明示条件；GPU／平台
  完成条件不可获得时标记未知，sleep 本身不是证明。

## 3. 资源账本与测量最小补齐（PR-1，P0）

**假设**：当前 row-scope 指标遗漏 child／text／framework/native owner，因此无法
区分 owner 增长、几何容量高水位、malloc 空页和图形缓存。

修改落点：

- `apps/octarium-client/src/nsh/scroll_memory/metrics.rs` 及其 tests：分层计数、
  measured-only 周期变化、unmount 对照与 unavailable／stale 标记。
- `apps/octarium-client/src/nsh/scroll_memory.rs`、`fixture.rs`、`driver.rs` 及 tests：
  S2 固定 history 尾部 10 Hz／60 s；S3 1／8／32 source park/revisit；S4 折叠
  与 2 MiB 单项。S2 必须经过真实 worker→accepted model，不能只在 S1 signal
  上改文本后声称覆盖生产 publication；如需新 fixture mode，保持 source 算法共享。
- `crates/ui/ui-message/src/view.rs`、`crates/ui/ui-text/src/{document,native}.rs`：只在
  诊断 mode 安装 owner 生命周期计数；计数器不能捕获 DTO／Document 强引用。
- `scripts/scroll_memory.py`、`scripts/test_scroll_memory.py`：记录版本化 workload、
  冻结身份、每周期趋势、原始有界 trace 与缺失字段拒绝。

计数至少区分 canonical/source 引用、projector／row records、mounted row／section、
TextDocument／prepared request、framework live nodes／ID room、image leases／jobs、
terminal 数量及显示帧、native hosts／surfaces。共享 allocation 按身份去重；若无法准确
计唯一字节，报告 capacity／UTF-8 estimate 及误差，禁止贴上 heap bytes 标签。

优先接 NSH 现有 `Core::node_count`／`node_id_room` 与 PerfMonitor，不另造 node
registry。两宿主取样通路和 freshness 需要先做能力核验；读不到不能填零。
仅为诊断建立窄的可选 sink，不把 Rc owner 越线程传递、不引入每次 draw 的锁／IO。

**退出门禁**：

- 人工增长 owner、迟到快照、共享引用和缺失字段能让测试失败；collector 在固定
  容量内运行；全 reader unmount 后 owner conservation 可验证。
- S1/S2/S3/S4 至少小档可运行且证据能把两种以上竞争假设区分开。
- 从 owned fixture 的独立 profiling run 收集 malloc allocation stacks／surface
  创建与释放，采样开销与正式计时运行分开。不启用用户进程的分配栈记录。

## 4. 延迟分段追踪（PR-2，P0）

修改落点：`apps/octarium-client/src/nsh/runtime/projection.rs`、
`apps/octarium-client/src/nsh/window/lifecycle.rs`、诊断 `latency.rs`（拟新增）及
两宿主最小接入。先验证宿主能力，再写 Interface；不假定框架已有 presentation ACK。

记录有界 opaque sequence 和单调时钟：

```text
source observed → projection completed → accepted model
                → layout incorporating publication → draw incorporating publication
                → presented（仅当真有平台证据）
```

stage 必须携带 publication lineage，异步线程 draw 不只读“最新全局 revision”。
合并更新记录 superseded，不把没画出来的 publication 记为零延迟；跨线程采样使用
同一时钟基础。报告 p50／p95／max、覆盖率、drop／superseded 与队列高水位。
layout、scroll 反馈、GPUI CPU paint stats 均不能冒充已上屏。

Gate C 还需三条独立 responsiveness series：固定滚动轨迹的 native frame 间隔分布；
合成 fixture input 的 event-received→对应 model/layout/draw 延迟（不是物理键盘到
屏幕延迟）；cold reader 从激活 request→matching ready→首个可信 draw 的各阶段耗时。
保持固定路径、次数与冷/热定义，无法观测的阶段保留 unavailable。首个冷返回在诊断
watchdog 内没有对应 draw 视为失败，不能只统计成功样本；>10% median/p95 回退须
调查并解决或明确批准例外才过门禁。绝对 cold-return/input/frame 产品预算由 Gate A
测量和支持硬件确定，未批准前不得以“内存达标”宣布交互验收通过。

AppKit 分层异步 draw 与 GPUI 的 batch/present 不等价。如锁定版本没有支持的
callback，先交付 model→layout 和可信 model→draw，presentation 写 unavailable；
再以独立合成 marker／外部观测或上游 hook 补证据，不改 cargo registry 缓存冒充补丁。

**退出门禁**：乱序／迟到／重入／跳帧测试；collector 无内容、固定内存、非阻塞；
固定尾部更新时能判断时间主要耗在 projection、等待、layout 还是 draw。
>10% 的 median/p95 回退触发调查，不用少量 CPU sample 替代延迟分布。

## 5. Reading demand 与原子 ready（PR-3，P1，先立 seam）

**选择**：先分开“保留 composer/操作 custody”和“需要阅读显示”，不直接把 hidden
转成 session retirement，也不在当前 `SessionRow.transcript` 上塞不透明的旧行。

沿用 [generalization.md 的 demand seam](generalization.md#p1-后最小-demand-seam设计未实现)，
落点为拟新增 `runtime/reading.rs`、`runtime/{projection,lifecycle,workspace}.rs`、
`model.rs`、`ui/{app,conversation}.rs` 和 scoped tests。新增文件用正常 `mod` 注册。

Interface 收敛为一组完整 reading demand 与原子的 reading envelope：

- demand 由实际可见 panes 以及选择／AX／modal pins 合并，完整集合替换，带单调代际；
  不能只看 selected tab，也不让丢一个增删事件永久漏 demand。composer／ACK／
  Unknown custody 自身不是 reading demand；它们只约束业务 owner 的可退休性，
  不能因为有待完成操作就隐式保留整棵阅读树。
- envelope 带 request、完整 SessionKey、service epoch、incarnation、namespace／owner
  generation、demand 与 preparation generation、source cursor 和
  `Pending | Ready(rows) | Unavailable`。空 Ready 不等于 Pending。
- preparation generation 覆盖 locale、同 revision 的 typed metadata、tool timing／
  outcome／Markdown context，不能只用 stream revision 或文本相等作 ready authority。
- 原子发布 matching ready 与 rows；业务 observation、permission、ACK、draft 等即使
  reading 不 demand 也继续处理。show-before-ready 只显示当前源 preparing，不闪旧源。
- Copy、测量、锚点与迟到 callback 通过同一 fence 验证。旧 rows 的 Arc 存活不代表
  它们仍有动作权限；当前 composer 也不是 reading-ready 权威。

**退出门禁**：epoch／incarnation 切换、无新 cursor 的重新 demand、迟到 ready、
空 Ready、same-revision metadata、locale、所有 pane 的 demand 合并、hidden 时 ACK
仍完成。新 seam 未过门禁，不进入 projector eviction。

## 6. 停放阅读与折叠内容释放（PR-4a / PR-4b，P1）

两份独立补丁，不把阅读返回和 disclosure 行为混在一次 review。

**PR-4a：停放阅读树**

- 在 retained native composer 外，给 reading 独立可销毁 owner。未 demand 时卸载
  transcript/section/text/native-display；保留 composer、PTY、draft／ACK、follow 意图。
- 记录 source-fenced anchor；ready 且布局代际匹配后恢复，不能覆盖较新的用户滚动。
  现有 offset-threshold follow 不是 anchor 实现，不能只恢复旧 pixel offset 宣称完成。
- selection／焦点／AX／打开图片是显式 reading pins；首版 pin 可阻止卸载并报告
  over-budget，不通过丢选择硬压内存。pins 生命周期需要两个宿主实测。

**PR-4b：折叠 payload owner**

- header／summary 与详情内容分开；closed 时不创建昂贵详情 owner，退出动画结束后
  再释放已有 owner，不能在动画／选择／菜单 callback 尚活跃时任意切掉。
- 不删原文；保留完整 source Copy、独立 disclosure 状态、展开恢复、literal/ANSI/code
  路由和全文 Markdown definitions。巨大已展开项仍需下一阶段块级窗口，不能报有界。

**退出门禁**：S3 fixed sessions 第二轮后 reading owner 不随访问次数上涨；未 pinned
inactive reading 的 row／section／document 为零，业务 custody 不变；S4 collapse 后
详情 owner 回收，reopen 正确。framework/native counts 与 footprint 另列，不要求
malloc 即刻把所有页返还 OS，也不以释放计数替代真实原生释放证据。

## 7. 可变高度窗口化（PR-5，P2，通常是最大结构性改动）

### 7.1 先验证 NSH virtual_list，不先自建一套

锁定 NSH 0.5.1 已提供 `virtual_list`、测量高度、估计项、回收、锚点，以及
parent-viewport mode。行局部状态会随 recycled cell 移动，业务状态必须按稳定源
key 外置。这不是当前 conversation 已使用它的证明，也不是选择／pins 全部符合需求。

先做可丢弃的最小适配验证：

- 变高消息＋尾部更新＋前插／重排，recycled cell 不把旧 source 的 closure／Copy／
  request 绑定给新 row；content 与 layout generation 拒绝旧测量。
- parent viewport 不新建嵌套 scroll；远处 pins 不挂载中间整段历史；跨 viewport
  selection、键盘、AX、modal return 的生命周期可解释且可测试。
- 宽度／字体／缩放／disclosure／图片晚到使测量失效；暂停时稳定 anchor、follow
  时稳定末尾，无补偿反馈震荡。

能满足则优先复用；不满足则记录具体缺口，选择最小 app Adapter／可版本化上游
能力或纯几何实现。不能仅因已有虚拟列表就跳过 native 验收，也不能因为不知道能力
就先写第二套 Fenwick tree。若复用方案与独立 crate 交付要求冲突，先更新并确认
`generalization.md` 的决策，不能悄悄取消第二消费者／独立模块门禁。

### 7.2 消费者与规模门禁

- 先接会话 reader，UI scope 只随 viewport + overscan + pins 存活，不再随全部历史
  增长；保留全量 source／紧凑几何 metadata 的成本单列，不称全过程 O(visible)。
- 单个 2 MiB output 按有稳定 source identity 的 section／block 映射处理；不能任意
  把 Markdown 字符串切段，破坏定义上下文、UTF-8／ANSI、表格或全文选择。
- Copy 从权威完整源取值并重验，不从 mounted rows 拼接；search 若未来接入，需要
  reveal 某个 key，不用遍历当前窗口假装搜索全文。当前未发现 transcript search，
  不在本计划顺带新增产品搜索。
- 纯几何操作通过同一 Interface 与线性参考对照：insert/delete/reorder/measure、
  anchor 删除回退、zero/duplicate/NaN/巨大高度、旧回调、远处非连续 pins。
- 第二个非消息消费者用文件树／独立列表验证，不强行迁移已窗口化的 editor/terminal。
  两消费者证明复用后才提取 `octarium-ui-scroll`；不提前加空 crate／trait 注册系统。

**退出门禁**：1,000→5,000 rows 的 mounted owner 由窗口需求决定；S6 原生滚动、
选择／IME／AX 无回退；两宿主分别过 Gate A。不能用 headless 几何测试替代这些证据。

## 8. 派生数据预算与增量投影（PR-6a / PR-6b，P2）

**PR-6a：先做 inactive projector 的容量实验，再定默认预算**

- owner：`crates/ui/ui-message/src/transcripts.rs`、client reading demand/ready seam。
  只淘汰可重建派生 bodies/preparation，保留 authority、源 identity 和必要小元数据。
- 不能直接 `remove()` 然后重新 project：namespace／派生 display key／disclosure／
  callback identity 可能改变。先证明 reconstruction 的身份不变量，或显式 fence
  新 incarnation 并正确迁移 UI 状态，禁止按相同文本近似映射。
- 账本包含 Presentation、ActivityGroups、row records、prepared text 与共享引用；
  unique bytes 与 pinned bytes 分开，LRU 不能只统计 HashMap entry 数或 String.len。
- 64 MiB 沿用既有计划的 inactive-derived 实验值，不是已接受产品默认；对 0／32／64
  MiB 做冷返回与 footprint 对照再决策。活动与 pinned 超标显式报告，不静默驱逐。
- S3 跨 workspace 固定集合反复回访，验证预算平台期、同 cursor 重新准备与 stale Copy。

**PR-6b：按延迟证据做增量，而不是重做已存在 Arc sharing**

PR-2 若显示稳定拓扑尾部更新仍随 history 数线性增加，再动 groups/rows 的脏集合与
增量投影。对无变化 revision、locale／namespace／topology／definitions 失效分别计数。
目标是避免无变化项的重新投影／比较；必须报告仍存在的 O(N) 拓扑与索引工作。
若瓶颈实际是 draw 或 source snapshot clone，停止该补丁并转对应 owner。

## 9. 图形、图片与 source 底线（P0 并行调查，P3 条件实施）

不能把此部分排到“最后才测”。PR-1 时就对 owned fixture 盘点 surface：请求／实际
尺寸、scale、像素格式、drawable/backing 数、attach/hide/resize/close 后保留时长。
用 idle 空壳、reader、terminal、overlay 分别增量；IOSurface region 数不等于 surface
个数，更不等于泄漏对象数。zero-size／close 释放与画质／输入命中需各自验证。

若空壳＋必要图形资源已占掉大部分 476.84 MiB，提前报告目标阻塞，评估受支持的
surface 生命周期／宿主配置／框架修复；不私改 registry，也不默认降低 retina／文字
清晰度。框架变更要独立版本与 A/B，不能与阅读窗口补丁混做因果归属。

图片另分 encoded source、decoder scratch、RGBA reservation、PNG／base64 URI、
native raster、modal 和 in-flight：两个 128 MiB RGBA pool 不是整个图片预算。
只有 S5 证明确有重复时才做按源共享／编码字节 admission；先验证 last-listener
release、取消、失败与重试，再调 pool。终端／文件亦按实测单独预算，不关闭 PTY、
截断 scrollback 或清 undo 来满足 UI 指标。

若 source bytes 单独超预算，则下一份跨 owner 计划才讨论 UI history window／
分页／按需精确原文读取；必须保持 daemon authoritative 历史与权限/ACK，不把展示
cache eviction 偷换成业务数据删除。

## 10. 实施顺序、失败出口与 hand-off

```text
PR-1 资源账本 + 固定工作负载 ──→ owner/heap/graphics 归属
PR-2 publication 分段延迟 ────→ 更新或绘制瓶颈判定
                  ↓
PR-3 fenced demand / atomic ready（先不淘汰）
                  ↓
PR-4a parked reading dispose ── PR-4b collapsed payload dispose
                  ↓
          ├── PR-5 虚拟列表能力验证 → 会话窗口 → 非消息消费者 → 共享模块
          └── PR-6a inactive derived budget（身份重建门禁后独立实验）

PR-6b 由 PR-2 证据触发增量投影，不依赖 PR-5 模块提取完毕
```

图形调查与 PR-1 并行；发现图形底线阻塞时提前处理，不能盲目按序等到最后。
PR-6a 可在 PR-3/4 后独立实验，不必等通用模块全部提取；PR-6b 不以缓存实验结果
冒充更新 CPU 归因。每份补丁都有自己的 before/after、回退点和 scoped tests。

立即下一步只做 PR-1 的最小计数与小档 workload，不同时交付新 demand、虚拟化和
LRU。没有可信 measurements／readiness 或 selection 方案时，停在对应门禁，不清
业务状态绕过。任何省内存效果都由三次受控 native runs 解释，不能由代码行数估算。

每阶段记录：改动文件、source/dirty identity、binary hash、受控命令／环境、原始
有界 trace、三次 footprint/peak 与 owner 对照、latency 与正确性、未覆盖项。
每次修改只跑 affected package 的 ck/ckt/nextest；hand-off 前执行 root README 全仓
验证，其他并行修改的失败单独列出，不修无关代码或声称工作区全绿。

**完成定义**：下述全部满足才关闭目标：

1. 明确支持工作负载并在两宿主分别记录 current/peak footprint；目标档三次常驻
   checkpoints 均 <476.84 MiB，非只空壳／只一次最佳值。
2. 固定内容循环无未解释的 owner 增长，unmount conservation 与 native 释放成立。
3. 真实 model→draw/presentation 的证据级别和覆盖率明确；滚动 frame-time、input
   latency、publication p95 与 cold-reader first-return 分别有分布、失败/缺失率，
   无未解决的回退，符合已确认的产品预算；长时间响应不恶化。
4. 历史、Copy、选择、锚点、IME、ACK/custody、终端与 AX 门禁通过。
5. 通用滚动按既有决策完成第二消费者与独立提取，或另有明确批准的替代决策。

当前这些最终门禁都仍然开放；本文件不承诺任何单项 MiB 节省量或交付日期。
