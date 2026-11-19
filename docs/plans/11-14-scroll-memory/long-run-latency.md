# 长时间运行后的响应退化：2026-11-15 只读观测

状态：热点观测与可证伪的原因排序，不是已复现并修复的根因报告。
本轮没有改生产代码、触发用户操作、读取会话内容或重启进程。
当前没有能自动对用户所述延迟判红的 controlled repro；只读采样能确认正在
消耗资源的位置，不能测出点击到显示的延迟或证明“时间”本身是原因。

## 1. 当前观测

17:13 左右：UI PID 7717，GPUI，已运行约 61 分钟；daemon PID 7710。
5.05 秒进程累计 CPU 差分：UI 389.3%，daemon 128.2%（100% 为一个逻辑核）。
UI footprint 约 2.6G，峰值 2.8G；malloc allocated 约 2.1G／5,737,279 blocks，
IOSurface resident 约 325.9 MiB。VM 分类不相加作为业务对象预算。
进程 RSS 约 2.87 GiB；RSS 和 physical footprint 不是同一指标。

UI sample 在所请求的采样窗口内只得到每线程 180 个样本，不能按每个样本 1 ms
把它换算成完整三秒的工作时间或单帧耗时。独立外分支计数：

| 线程 | 样本 | 主要路径 |
| --- | ---: | --- |
| main | 180 | 176 paint/draw，其中 175 位于 NSH draw_view/draw_content 子树；1 layout、1 scene finish、1 Metal present、1 run-loop |
| nsh-engine | 180 | 178 reconcile_region→forget_released，另外 2 个 region 管理分支 |
| octarium-nsh-client | 180 | 166 sleep、7 projection、4 queue polling、2 controller polling、1 files view clone |
| 两条 nsh-tasks | 各 180 | 等待／I/O park |

daemon 两条 subscription 线程各 520 样本：chunk 编码分别 421／407，snapshot/event
serialization 各 50，enqueue sleep 19／34；其他少量分支未列。不是把父子栈相加。
整数格式化、内存复制为明显叶子热点，没有明显 PTY 或 hashing 热点。

同一 5 秒系统 VM 差分：Swapins/Swapouts/Pageouts/Compressions 均 0，Decompressions
3 页，Pageins 31 页。系统已有 4044.38 MiB swap 使用不代表窗口内发生换页风暴。
这不排除更早／间歇性 memory pressure，也不能归属其他进程。

原始有界观测位于临时目录：
`/var/folders/z1/x_q902n155vc8_nypm6nw_sc0000gn/T/octarium-latency-readonly-gxrwgi6m/`
包含 sample.txt、daemon-sample.txt、vmmap.log、vmstat.log、swap.log、processes.log。
源码检查时 main HEAD 为 f7f5821da9c672dcd0fef0a1cb85e606c6b095b6，有并行 dirty
修改；运行二进制未与当前源码锁定，下面源码机制与二进制符号只能分别陈述。

## 2. 原因排序

### A. 引擎每次 region 更新反复清理整个 host 的登记集合：当前最强热点

锁定 NSH 0.5.1：
`nsh-core-0.5.1/src/core/views.rs:625–647` 在 match_children 后无条件调用
`self.forget_released(host, &mut inst);`；`:760–775` 依次 retain handlers、
event_handlers、responders、bound。前三个为 Vec，后者 HashMap。
即使这次没有释放节点，也没有相应 no-release fast path。

这是每个 region 对 host-wide 登记集合的扫描，不是扫描全局 owners map：全局
owners 等在谓词中作 lookup。若一次 publication 触发 K 个 region，host 有 B 个
登记项，则这部分约为 K 次全集合清理；K 和 B 同随历史／节点数增长时可接近平方
放大，尚未测出实际 K/B。某些 adopted lookup 另有实例深度成本。

这一机制与 engine 178/180 清理样本高度吻合。下一步应优先用同一个 host 下
固定 K／变化 B、固定 B／变化 K 的小型真实 region benchmark，核对 no-release
更新是否仍显著变慢，再评估每 commit 合并清理、释放代际／dirty-set 或反向索引。
任何延迟清理都必须验证旧事件/Responder/binding 及时失权，不能先删 retain 求快。
不直接修改 cargo registry 缓存，框架修复需要版本化依赖及独立 A/B。

### B. 全量挂载＋逐帧绘制工作量：另一条当前直接热点

`apps/octarium-client/src/nsh/ui/conversation.rs` 对全部 row keyed each；隐藏／
折叠不普遍等价于 owner 释放。每次有效 paint 的树遍历成本随挂载量增加。
main 176/180 位于绘制支持它是当前热点，但不能证明 repaint 的触发频率、帧数、
哪一棵树最大，或者静止页面也一直绘制。需要画帧次数、dirty 原因、访问节点数、
可见/屏幕外比例与帧时间，不能把180样本解释为180帧。

此外 `crates/ui/ui-message/src/view.rs:479–489,510–516` 的多个 section computation
订阅整个 current rows，并调用 `crates/ui/ui-message/src/rows.rs:632–639` 的递归
线性 find_row。很多 section 同时失效时具有 sections×rows 的放大条件。
本次 sample 没有 find_row 热点，因此只是次级候选，不能代替已看到的 cleanup。

### C. 大会话完整快照＋JSON 分块再编码：当前 daemon 的直接热点

`crates/wire/src/lifecycle.rs:398–420` 的 SessionChanged 携完整 WireSessionSnapshot；
`crates/wire/src/session.rs:585–663` 和 `crates/wire/src/conversation.rs:1776–1894`
映射完整当前保留 timeline、streaming、metadata 等，不是 text/history delta。
`apps/octarium-daemon/src/ipc/connection.rs:195–213,260–289` 先序列化 event JSON，
再逐片 framing。`crates/protocol/src/chunk.rs:160–169` 的 `data: &[u8]` 经普通 serde
JSON 表示为数字数组：每 raw byte 再变成十进制数字＋分隔符，而非二进制直传。

因此大事件经历一次业务 JSON 序列化，再经历字节数组 JSON 编码。数字数组每字节
约 2–4 个字符，具体比例未测；这里不是重复拷贝整个 chunk 原始 buffer 的旧问题，
当前 split_borrowed 已借用片段、prepare_payload 也会 drop wire DTO 与 trim capacity。

每次匹配更新传输完整保留历史，成本随 history 增长；重叠订阅还可能分别编码。
两 subscription 热点不证明两个订阅重叠，更不证明重复订阅泄漏。
先记 event 原始/encoded bytes、事件频率、revision 距离、订阅范围、耗时与 resync
次数。之后分别评估可安全合并的 state snapshot 和版本协商的二进制/其他 chunk
表示；可靠 outcome、ACK、permission、terminal input 等不能统一 latest-only。
协议迁移必须覆盖混合版本、错误、上限、恢复，不能单改字段破坏线上 reader。

### D. 生产速率逼近处理速率后的排队：可能解释“突然变得非常慢”

每次更新服务时间随规模增长，同样频率下利用率可能接近饱和；随后即使队列有界，
用户最新动作也会等待旧工作。overflow→resync→重传完整快照还可能追加恢复成本。
这是排队模型，不是当前已测出的 backlog。

client worker→UI Model 为覆盖单槽，IPC/event/writer 也有上限；不能泛称所有
队列无限增长。writer 上限不包括每个 poller 已持有的待发完整 JSON 与在途 frame。
GPUI 自己批量 drain messages/native commands，与 AppKit deferred FIFO 不同，
不得将 AppKit 队列实现直接套到当前 GPUI。

须分段记录 publication sequence、revision age、enqueue→dequeue→apply、bytes、
superseded、overflow/resync。当前 worker 166/180 在 sleep 使“worker投影一直占满”
优先级下降，但不排除瞬态投影尖峰和全量快照传输造成尾延迟。

### E. 周期性全局复制／扫描与内存压力：放大项，未证明为首因

`apps/octarium-client/src/nsh/window/lifecycle.rs:140–142,172–226` 每16ms轮询并
多处 reconcile hosts；`window/session/hosts.rs:151–158,452–530` 有 model clone、
host×session 查找和 ACK fanout。即使 publication 单槽，也不能免掉这些 CPU/分配。
已有 cursor/equality guards；不能说每16ms都 setModel 或每个host都重绘。

大量存活对象增加 allocator/cache 工作集；但当前 malloc frag 约3%，本窗口也无
明显 paging。Rust 没有统一 GC 停顿，本证据不支持“GC越来越频繁”这一解释。
降低 retained nodes 与 payload 会同时改善这些放大项，但清空 cache 不等于根因修复。

## 3. 对修改计划的优先级调整

1. 保留 main-memory-plan 的测量/authority 门禁，不同时改多个链路后声称找到根因。
2. 在 P0 加两个较小的可判红性能实验：region cleanup K×B scaling；full-snapshot
   serialize/chunk encode 大小 scaling。先明确阈值和运行二进制，再收三次基线。
3. 同时记录 paint 原因/访问节点数和更新 revision age，建立真实交互的延迟闭环。
   受控输入、固定频率/内容/工作负载；不能向用户运行中的会话注入操作。
4. 证实后，framework cleanup 与 transport 编码各自独立补丁；可先于完整虚拟化
   实施，不必等待整个通用滚动模块。但窗口化/parked disposal 仍是限制长期规模的
   结构性工作，框架热点修好不会自动解决 GB 级占用。
5. 无新内容反复导航与持续流式增长分开；前者若仍变慢才追未释放 owner/订阅/任务，
   后者先量化规模成本。内存、吞吐、延迟三项分别验收，不用低CPU或少MiB替代。

结论：当前最有依据的是 UI engine 清理与 main 绘制的 CPU 饱和，加上 daemon
完整快照/分块编码的传输放大。它们解释了“规模增长→每次更新更贵→响应退化”的
机制，但缺少冷/热固定负载对照及端到端延迟，尚不能宣布单一最终根因。

## 4. 启动期追加观测与第一项修改

用户补充刚启动即存在交互延迟。17:39 观测到新的 UI PID 47251，运行约 59 秒，
CPU 318.4%，RSS 约 2.05 GiB；daemon PID 7710 已运行约 86 分钟。因此这是新 UI
连接既有后台的场景，不是空白资料、全新后台的 cold-start 基线。
随后只读 vmmap 显示 footprint 约 2.2G、malloc allocated 约 1.9G、
4,807,280 blocks，IOSurface resident 268.5 MiB。没有读取用户会话内容。

启动期 sample 每线程仅 169 样本，不能按请求间隔换算交互耗时：

| 线程 | 互斥外分支计数 |
| --- | --- |
| main | 168 Mach-message wait，1 dispatch cleanup |
| nsh-engine | 151 release subtree，14 child construction/render，4 released-view cleanup |
| octarium-nsh-client | 109 sleep，45 session/transcript projection，14 queue/snapshot disposal，1 unresolved |
| 两条 client reader | JSON ChunkFrame decode 分别 106、114，其余以 transport wait 为主 |

引擎本次主要在 `match_children → release_expanded / release_region`，不同于
17:13 的 `forget_released`。主线程空闲不等于交互链路空闲：依赖引擎的更新仍可能
等待。但没有事件到 handler/layout/paint 的关联时间，不能宣布已证明排队位置。
新旧 sample 不能合并百分比，也不能把运行时间作为唯一解释。
原始记录：
`/var/folders/z1/x_q902n155vc8_nypm6nw_sc0000gn/T/octarium-startup-latency-t7h0vlzx/`。

### 已落地：从未展开的活动组延后挂载子消息

`crates/ui/ui-message/src/view.rs` 原先递归创建全部 children，再隐藏父容器。
生产 renderer 的 headless Core 测试先判红：未展开的 1-child group 为 48 nodes，
100-child group 为 1,434 nodes；初始批次已有隐藏的 child text。

现改为 owner-local 的单调 visited gate：group 第一次展开才构造 children each；
非 group 和已恢复为 open 的 group 立即构造。一旦访问，后续 collapse 不销毁
已挂载子树。源行、投影、独立 disclosure 状态和 activation-time Copy 校验不变；
首次打开读取最新 children。不会清理历史、终止执行或卸载输入 owner。
这只延后 group children，不是完整 transcript 虚拟化，也不延后所有 standalone
collapsed section。首次打开仍可能昂贵；已访问组仍占内存。

最终 fixture 增加一个用于更新冷数据的测试按钮，因此其绝对 node 数不能与上面
旧 fixture 直接作百分比比较：当前 1-child 和 100-child 均为 35 nodes。
四项新增测试覆盖冷节点数不随 children 增长、冷更新后首次展开读取最新内容、
展开后反复折叠保留 child NodeId，以及 initially-open / non-group 立即挂载。
测试通过不是实际用户点击延迟或 native selection 的验收。

验证：package ck/ckt、178/178 ui-message lib tests 通过；独立只读 scoped review
无正确性发现。workspace fmt/check/all-features Clippy 通过；完整 wrapper 测试在
独立 subprocess HOME/TMP/XDG 下通过，合计 3,018 passed、0 failed、11 ignored。
日志 `/private/tmp/octarium-lazy-groups-test-bvno_m79/workspace.log`，结果
`/private/tmp/octarium-lazy-groups-test-bvno_m79/result.json`。这些门禁针对当时 dirty
工作区，不代表并行工作已冻结。未重启用户 UI/daemon，也未对当前运行实例进行
受控二进制 A/B；尚无 footprint 节省或端到端延迟改善数值，500MB 目标仍未验收。

下一步仍需独立验证：

1. 使用固定历史和源身份，统计重建/释放的 NodeId 与 region，找到启动时反复拆建
   的触发源；payload-keyed Copy/image 等局部替换不能直接解释整个 transcript 重建。
2. 建立同 host 的 K×B region cleanup benchmark，保留旧事件及时失权的回归门禁。
3. 对固定大小完整快照测 chunk 编解码、revision age 与吞吐，再决定是否版本化修改
   transport。禁止直接修改生产协议或对可靠 ACK/命令做 latest-only 丢弃。
4. 在隔离真实窗口补齐事件到应用/绘制的延迟闭环，分别测 startup 与固定负载长跑。
   只有这些 A/B 才能判断本补丁对用户报告的延迟有多少帮助。

## 5. 可复现的尾部更新慢路径与局部修复

新增 `apps/octarium-client/src/nsh/scroll_memory/interaction.rs`：provider-free，
使用实际 `nsh-engine`、生产 transcript renderer、1180×780 viewport 和
`ApproxTextEngine`。测试线程独立入队 Press，一次仅一个未完成事件；记录相同
sequence 的 handler、投影结束、marker layout 和 `MountSink::handled` 提交确认。
marker-only 和 cumulative committed-tail replacement 分开测量。后者使用同一
projector，断言全部 RowId 保持、非 tail 的记录共享不变、tail 确实更新。
不读取用户会话、不启动 daemon，不涉及原生窗口或 OS 输入；post-commit 不是
native draw/present ACK。投影阶段的时间包含测试用身份/共享断言。复现：

```sh
OCTARIUM_INTERACTION_MESSAGES=1000 cargo nextest run -p octarium-client --lib \
  -E 'test(transcript_queue_to_commit_latency)' --run-ignored all \
  --locked --offline --success-output immediate
```

默认 100 rows；允许偶数 2–1000。`OCTARIUM_INTERACTION_BUDGET_MS` 默认 250，
属于诊断门槛而非已获批的产品 SLO。验收对比不得为通过而放宽它。

1000 rows、debug profile 的阶段结果（不同进程；不是原生产品 A/B）：

| 状态 | 第一次尾部更新的 enqueue→commit |
| --- | ---: |
| 修改前，两次判红 | 862.2 / 853.3 ms |
| section 展示事实改为 owning-row 读取 | 442.6 ms，仍超过暂定 250 ms 门槛 |
| 再共享 reply index，但 action 直接依赖整个 index | 431.8 ms，仍判红 |
| 再添加逐回复相等性过滤，三次通过 | 32.5 / 41.6 / 30.1 ms |

最终一次后续五次更新为 16.8–18.0 ms；前两次通过的后续更新分别为
17.9–18.7 ms、21.7–23.2 ms。1000 rows 的 marker-only 后续事件为
0.069–0.103 ms。首次输出的 21,005 Create 包含尚未消费的初始挂载批次，不能
解释成第一次更新创建了这么多节点；后续五次均为 0 Create / 0 Delete。
这些不是统计学稳定的 p95、release benchmark 或完整用户场景。

修复分别消除了：

1. 每个 section 为展示 Copy/AX 事实订阅全量 rows 并递归查找自身。现在从 keyed
   owning row 读取展示事实；activation-time source 校验仍针对当前完整 reading。
2. 每个 reply action 独立扫描整段历史。`view::Reading` 在 keyed list 外构造一次，
   为 session 与 child reading 共享一次线性 reply ownership 投影。
3. 共享 index 变化后，所有 action 的 `each` 重新协调。逐回复 `computed` 比较
   Option<Reply>，相同 owner/payload 不再重跑 action region，避免 host-wide
   registration cleanup 被逐行放大。框架 cleanup 本身未删改，registry 未改写。

Copy 仍以当前 tree 的原始 `for_owner` 重新校验 owner、section keys 和 raw text，
不以缓存结果授权。新增 625 种 user/assistant/footer/empty/inset 边界组合与原算法
对比，以及无关尾部更新不通知旧回复、选中回复变化及 retirement 的 reactive 回归。
单行 `view::message_row` convenience 仍存在，但会创建独立派生状态；生产两处
列表均使用共享 `Reading`，README 标明不得把 convenience 当作共享列表缓存。

### 验证和未完成项

- 最终 scoped ck/ckt 通过；ui-message + ui-subagents lib 225/225，client 的
  scroll_memory / reading-state 30/30，两个 ignored latency diagnostics 均通过。
- ui-message + ui-subagents 全 target/features Clippy 通过；独立只读 review 无阻断项。
- 完整 workspace check 通过。workspace fmt、Clippy 与全量测试没有全部通过：
  并行修改的 composer 文件有格式问题、`too_many_arguments`；完整测试执行至
  ui-sessions，累计 2,718 passed、1 failed、13 ignored 后中止，失败为
  `composer::view::queue::tests::invalidation::native_candidate_and_caret_updates_do_not_recompute_unchanged_control_properties`
  （期望 `(0, 0)`，实际 `(4, 0)`）。未修改或跳过该测试来制造通过。
  后续 scoped client Clippy 被并行修改的
  `crates/ui/ui-sessions/src/composer/state.rs:21` unused `send_gate` 阻断。
  本轮诊断代码自身两项 Clippy finding 已修复并通过 ck/ckt。
- 全量日志 `/private/tmp/octarium-interaction-gates-tpi01ptb/`；最终 scoped 测试、
  lint 与两项延迟诊断日志 `/private/tmp/octarium-interaction-final-2kzx9ued/`。

本补丁证明并修复了一条随历史长度放大的 engine 更新慢路径，不证明启动时所有
交互迟滞已解决。尚未重启用户进程、部署 release binary、测 native event→paint，
也没有新 footprint A/B，500MB 仍未验收。下一步保持原计划：原生窗口闭环、初始
挂载/释放触发源、reading viewport 与 inactive byte budget，以及 transport 缩放。
