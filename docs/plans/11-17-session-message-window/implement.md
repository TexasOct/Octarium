# 实施与测试门禁

**截至 2026-11-18，P1 的生产 FIFO 防丢失回归已验收，B5 仍开放。**

## 当前实施范围（2026-11-17）

只实施 session message stream 的接收、状态合并、canonical 交接、增量传输与
展示，以及这些更新直接影响的 follow／anchor／阅读范围恢复。

会话列表、搜索、摘要、未读／读游标、Index／Focus 和跨工作区导航已从计划及
依赖图删除，不保留为暂停批次。通用宿主／草稿／Dock 改造也不单独排期；消息流
只保留不丢既有状态、不重复执行的回归约束。历史上已执行的其他内容只见
[records.md](records.md)，不回滚代码，也不作为继续接线的授权。

以下 A–E 是消息流端到端正确性门禁；范围以[入口](README.md#当前范围2026-11-17)
为准。旧 W1／W2／W3 编排不再用于后续实施。

[设计](design.md) · [已执行证据](records.md)

## 交付规则

用户要求测试覆盖从数据底层到业务表现。不能以分页单测、静态设计、编译通过或
一段真实 Pi SDK 观察代替完整交付。每阶段先固定不变量和失败用例，再实现；
前一阶段不能证明可恢复／身份／连续性时，后一阶段不得假装成功。

每批从当前源码确认整合基线与 owner。并发执行按文件划分写入范围并保留既有回归。
生产入口与测试共用查询、reducer、投影和导航协议，测试 seam 限于受控 I/O、时钟、
任务调度和测量结果。

## 阶段 A：底层范围与身份协议

**所有者**：`crates/api`、`crates/wire`、`crates/pi/src/history`、
`crates/pi/src/protocol`、`crates/domain/src/session`。

- 冻结 Latest／Before／After／Around 的请求与双侧边界、连续性证明、locator、
  reader/source fence；只读历史不具执行权限。Pi 的 parent/branch 不能套线性 ID。
- 先实现可中止、分段扫描、有磁盘／内存预算的 branch/locator 索引；未覆盖范围
  明确 Loading/Gap。现有 tail/older reader 不能仅改枚举就声称支持 After/Around。
- producer facts 贯通；明确缺失、迟到、重用、多 producer、runtime epoch 作用域。
  对不提供充分身份事实的适配器定义可观察的 unresolved handoff，而非内容猜测。
- 保留 source raw、native ID、parent、unknown entry 和 sparse slot；索引可重建，
  不能成为唯一数据副本。追加容忍须有可靠 writer generation／不可变快照证明；
  现有 metadata reader 在 append 后仍是 ResetRequired，不能偷偷放宽检查。

| 门禁 | 输入／故障 | 必须断言 |
| --- | --- | --- |
| A1 分页方向 | 线性、fork、隐藏 entry、anchor 不在页内、四种 query | 顺序正确、绝不串分支；页内原始 entry 不变；双侧 unknown 与 exhausted 不混淆 |
| A2 连续性 | gap、重复 ID、同 ID 冲突、parent 错、环、页乱序 | 只合并有证据的邻接；显式 gap/conflict；无丢失／伪 root |
| A3 有界读取 | 巨型单 entry、超长行、扫描预算耗尽、取消、索引未就绪 | result/scan/index 的预算各自成立；允许无结果但有继续位置；不能伪造 exhausted 或无限扫描 |
| A4 文件变化 | append、truncate、同路径替换、同长度改写、branch/leaf 变化 | 依证明继续或 reset；旧 cursor 永远不能穿越 source/view；旧读数不可覆盖新 scope |
| A5 身份 | responseId 迟到／缺失／重用、相同正文不同 producer、稀疏 blocks | producer/native ID 分层；未知不猜测；不同消息不因正文相同合并 |
| A6 协议 | wire 往返、旧版本能力缺失、错误及超大 payload | 精确保留 scope/request/proof；不支持的方向明确拒绝，不退化为全量拉取 |

加入属性／模型测试：随机 parent 树、随机合法分页顺序与 slice/branch 参考模型比较；
所有输出记录来自已证明分支，同 ID 不重复，不存在跨 gap 的假连续区间。
保存失败 seed。必须有至少一个百万级轻量 entry fixture 的预算/取消测试，但不能
把 fixture 总大小计入 reader 实时预算，也不能把 encoded bytes 宣称为 RSS。

## 阶段 B：service custody 与 stream 交接

**所有者**：`crates/domain/src/session` 负责 payload 与合并，`crates/sessions/src/service`
负责接收调度及 FIFO，`crates/service/src/backend` 下的 worker、preview、history 与
lifecycle/opening 负责执行侧准入、来源 fence 和交接。适配器提供接收端的来源事实与能力。

- 规范 Streaming／EndedAwaitingCanonical／Committed／Interrupted 状态；tool end
  与 tool-result message 分离。原子提交 canonical body、alias、contributor map。
- message_end/agent_settled 都不释放 sole live payload。历史追赶走串行、合并、fenced
  的 observation 流，不按窗口／token 轮询。不能因阅读历史隐式打开 runtime。
- 首先证明当前 adapter 的 handoff；普通消息 raw 相等和 custom normalized fallback
  的旧行为在迁移期保留可诊断性，只有精确链路具备后才能替换。
- canonical store 共享唯一 body；live custody 不跟 UI mount/focus 生命周期走。
  未实现 journal 时保留未提交内容并 backpressure，不宣称 crash 后必可恢复。

| 门禁 | 受控时序 | 必须断言 |
| --- | --- | --- |
| B1 delayed commit | delta → end → settled → 更晚 canonical，且无 entry_appended | 结束内容一直可读；仅真实 history 赋 native ID；恰好一次交接 |
| B2 重排／重复 | 有序号的重复 delta、重复 end/history、canonical 先于 end、多个 producer 交错 | 仅在 scope／序号／身份足以证明重复时幂等；无序号 delta 按原顺序保留，不能按正文去重；稳定 block/row 身份；歧义不错误合并 |
| B3 工具 | tool start/update/end、并发完成反序、缺结果、error/abort | 原始执行顺序及配对不乱；tool end 不冒充 message commit |
| B4 断链 | disconnect/abort、opening/service 变化、旧 completion 迟到 | 已读内容保留；状态真实；旧任务不能写入新 scope 或授权 SEND |
| B5 custody | sole uncommitted body、批次／raw 超量、阻塞队首、source ABA、迟到或不完整 canonical | 原正文保留且来源不变；各持有阶段的计量上限可验证；受限结果可观察；共享正文计费一次；精确 durable proof 到达后只释放一次 |
| B6 调度 | 超时后旧原始任务仍在途、新需求抢占、关闭 reader | 全局原始任务数始终受限；废弃逻辑 request 不虚增可用槽；worker 销毁不阻塞 service |

启用生产有界拉取前，沿真实 runtime → sessions → worker 路径验证以下约束。

- 每个拒绝 envelope 只有一个执行侧 owner，原 observation／generation／source 不变；
  holder 必须有 count／byte 上限，满时不能继续取正文，也不能经过有副作用的前置路由再重试。
- raw 额度不等于 neutral 额度：工具事件可能一变二，unsupported adapter 不得暗中
  回退无界 poll 却声称有界；额度结束与实际队列排空分开，保留原 queue-custody barrier。
- 任意多个受阻正文可能排在所需 RPC 回执之前。有限前缀拉取本身不能保证该回执
  进展；不能用无界旁路、重排 MessageEnd、丢弃 sole body 或重复扩大预算绕过。
- 已接受 history 当前只建立 chronology，不自动释放 current／suspended 正文；
  释放仍须精确 canonical/source 及显示 alias／contributor 交接。无 journal 不承诺恢复。
- physical stop／reap／release 必须独立推进；这不等于已交付 Exited 或控制回执。
  超大单事件须有明确、保留原事件的受限结果，不能无限 pressure 重试或伪造 commit。

对 B1/B2 使用同一批生产 events 与 history reducer。当前 `MessageDelta` 没有
transport seq／offset，重复的同文 token 仍可能是真实追加；不能把纯 reducer 的
合并等价测试写成重复投递幂等证明。另有真实 Pi 录制回放，但不得把固定 fixture
当作覆盖所有 provider 的证明。

## 阶段 C：客户端窗口，而非历史前缀缓存

**所有者**：`apps/octarium-client/src/ipc/backend/history.rs` 负责读取承载，
`crates/ui-sessions/src/controller/history.rs` 的 `HistoryPager` 负责当前分页和窗口状态，
`crates/ui-message/src/transcripts` 负责投影，NSH runtime 接线负责界面意图。

- 引入独立 MessageWindow 状态；先选择范围再投影。把 retained prefix + 全 tail
  改为一个连续阅读 slice，双侧 refill，远端 live 只更新轻量生成／变化提示。
- 传输 page cache 为可丢缓存；canonical store 为共享 payload；window 只持范围及
  pins。不要再用每个窗口各自保留 64 MiB 作为全局内存限制。
- 全局预算按 active/inactive、可恢复性和 pins 裁决；admission 失败保留原窗口。
  把 transport、decoded、text/layout、image、index、live、in-flight 分开计量。

| 门禁 | 操作 | 必须断言 |
| --- | --- | --- |
| C1 双向窗口 | 向旧处滚动并 trim newer，随后向新处滚动；中间 page TTL/缓存淘汰 | Before/After 都可恢复；不依赖偶然残留 tail；无重复、无跳过、无假 exhausted |
| C2 原子导航 | Around/JumpLatest 失败、reset、过期响应、source 替换 | 成功前旧阅读可用；失败不清 rows/anchor；成功数据与 bookmark 同次发布 |
| C3 paused stream | 阅读远处历史时 thousands of delta + commit + snapshot rollover | history projection 次数为 0；history request 数为 0；anchor 与已读 rows 身份不变；尾端生成／变化提示正确 |
| C4 增量投影 | 历史局部改变、handoff、hidden/group contributor 改变 | 只失效受影响单元；Copy/raw/provenance/工具配对不变；alias 保持 row identity |
| C5 多 session | 多个超大历史、inactive window、跨 session 返回 | 全局预算生效；bookmark 保留；inactive 不投影，但权限/队列/回执持续观察 |
| C6 pins | 可见行含大量 folded contributors、超大正文、缺失 contributor | pin 覆盖正确；有诊断的 admission/backpressure；不提交无法维持的锚点 |

C3 在 controller/window 层用 spy projector 与 backend 计数，不只检查 Arc 复用；
复用发生在全量重新投影之后不满足要求。单 row 的长 markdown／工具子树也需单独
资源门禁，不能用顶层虚拟列表数量冒充文本／布局有界。

## 阶段 D：业务意图、NSH 几何与可访问表现

**所有者**：`apps/octarium-client/src/nsh/window/session`、
`apps/octarium-client/src/nsh/ui/conversation`；按 NSH 当前 API，不引入 GPUI。

| 门禁 | 操作 | 必须断言 |
| --- | --- | --- |
| D1 follow | 上滚、下滚、token 增高、窗口 resize、page 到达 | 仅用户输入退出/恢复 follow；下滚须窗口覆盖已证明 tail；纯布局不抢滚动 |
| D2 send | 在旧历史 SEND、失败/重试/迟到成功、显式 send-and-view | SEND 不清历史/草稿、不制造 optimistic commit；收据及 focus/scope/nav fence 均正确 |
| D3 anchor | prepend、双侧 trim、image load、展开、宽度/字体/locale 变化 | logical block/section + intra 保持；缺失 anchor 按已证明 neighbor 降级；不凭旧 pixel offset 跳转 |
| D4 races | page/layout/nav/input 回调重排；零 offset、无 overflow、空初始窗口 | 最新 sequence 获胜；旧测量不可覆盖新操作；可触发读取但不能布局递归抓页 |
| D5 controls | loading/error/retry/gap/backpressure/new-message indicator、键盘及读屏 | 一条阅读流；可解释且可重试；不遮挡选择；i18n/主题/焦点顺序正确 |
| D6 raw/actions | Copy、selection、fold/disclosure、工具详情、reply/navigation | 新旧页及 handoff 后可用；显示身份稳定；动作不获得额外执行权限 |

先在真实 NSH reactive runtime 下跑组件测试；已有无 runtime 的 render smoke test
不能作为这层验收。再跑原生窗口，记录 viewport geometry、offset、RowId、input/nav
sequence 及 page/stream 时间线；目视录像和结构断言相互补充。至少覆盖 macOS 与
项目支持的另一宿主平台，不能用一个平台的编译替代另一平台原生验收。

## 阶段 E：真实链路及回归关闭条件

当前旧 `octarium-client-daemon-tests` 已退役，不能复活旧命令标签冒充套件。
应建立新的隔离 harness，复用当前 daemon/IPC/service/client 业务入口：

1. 私有临时 session/cwd/agent 目录、只读凭据、无项目扩展和 builtin tools；
   显式授权后才请求真实 provider。只注册无副作用的测试工具，有限时与 finally 清理。
2. 同一消息收集 Pi event → native history → service observation → wire receipt →
   client store/window → NSH row/anchor 的关联事实。原始 credential/prompt 不入日志。
3. 主链：Latest → Reading(old) → 持续 delta/tool/commit → After → JumpLatest。
   断言无重复／无消失／不跳锚、后台继续观察、最新范围最终可达、请求及预算有界。
   常规回归覆盖首条 User 在流式更新及交接后仍可读，冷开／重启后到达最新处时尾段只出现一次。
4. 故障链：end 后断链、canonical 延迟、cursor reset、native file 替换、旧 opening
   响应迟到、page 超时后恢复、发消息时仍在旧历史。每个预期错误有业务表现断言。
5. 录制脱敏 events + native entries + receipt ordering，离线 replay 必须走生产 reducer；
   在线验收不能替代确定性 CI，CI 也不能替代真实 provider／原生几何验证。

**当前真实探针只覆盖 SDK/provider/tool/persistence → Rust decode/reducer/pager，
不覆盖 daemon/IPC/window/NSH。** 后半链路是开放门禁；不得用“全链路测试通过”描述。

## 消息流实施顺序

传输及发布设计见 [conversation-streaming.md](conversation-streaming.md)。后续只按
下表拆分消息流子批次，不以其他产品能力作为依赖。

| 子批次 | 内容与所有者 | 前置条件／验收 |
| --- | --- | --- |
| P1 身份与共享 reducer | `pi`／adapter、`domain`、`sessions`、`service`：以已合入的纯 reducer 与 FIFO 准入为基线，补足来源、接收预算和 canonical 交接 | 依下方顺序验收 A5、B1–B5。精确交接成立前保留可诊断的旧 reconciliation |
| P2 增量传输 | `crates/wire`、daemon、client IPC：冻结 StreamDelta、seq／offset／revision，基于现有快照处理缺口 | P1；S-G3、S-G6；不得借 MessageEnd 提前提交 |
| P3 阅读范围与发布 | Pi/history、client message window、ui-message：positioned 读取与连续范围、dirty publication、live row patch | A1–A4／A6、B6、C1–C6；不把 tail／older 冒充双向恢复 |
| P4 Markdown 与原生连续性 | ui-text／ui-message、NSH conversation：准备复用、follow、anchor、selection 与 source Copy | S-G2、D1–D6；以真实 runtime／几何和生产入口计数验收 |
| P5 链路与资源关闭 | 真实 daemon／IPC／client／NSH harness、离线事件回放、性能计数 | E；显式授权后才运行真实 provider |

P3 的底层定位及 P4 的 preparation 可独立准备，但不得在依赖门禁未关闭时宣称
完整消息流已可恢复。具体执行拆分、文件边界和验收由主 session 负责；若派发实施
子 agent，只使用 `magpie/opencode-go/deepseek-v4.1-flash:max`，不让执行者另定规划。
并发写入使用独立 worktree；不提交、不暂存、不覆盖主工作树的其他改动。
开批前同步 `origin/main` 并核对本地基线。批次验收后清理已结束的 worktree 和临时
产物，保留恢复所需的补丁、证据及仍在执行的工作树。

### P1 执行顺序

服务已在批次接收处记录 owner、generation 与 history source。生产入口回放覆盖
同批 head 与 suffix、source ABA、同源不同 producer 和同批 `get_state` 文件确认。
Pi 离线握手回放证明 stdout observation 的连续保留。真实离线子进程回归验证工具事件对
经 Boxed／Reserved 进入服务 FIFO 并按序路由。它不证明逐条 native 文件归属，也不要求
两个 envelope 在 reducer 中作为一次原子提交。
Pi 共享接收 FIFO 与握手延后队列各自限制 256 条和 384 MiB 计费字节。握手延后
保留原入队计费。stdout JSONL 暂存缓冲的扩容请求受单条记录上限约束；这不包含
解码后的对象、批次中间值或进程 RSS。Pi `AccountedPoll` 将单次读取检查的条数和原始计费字节带入中立
批次，工具事件对完整交付。多 agent 目录按全局字节余额轮转，逐个检查子批次的额度，
Boxed 和 Reserved 包装层传递计费结果及违约标记。`RuntimeService` 已提供显式 opt-in，
每轮分别限制 envelope 数、源记录数和原始计费字节；in-flight 与两级 FIFO 同时只持有
一个原始批次。违约批次保留原事件、拒绝排空证明并暂停，等待显式重新配置。实际
被字节比较拒绝的队首报告完整计费量；多 agent 目录取已查询且有效的子批次中的最大值。
若该值超过整轮额度，服务报告 `AccountedOversizedHead` 并暂停；若只是超过剩余额度，
或未读到空且无证据表明整轮额度不足，则经过维护帧后继续轮询。两种情况都不把原记录
丢弃或当作排空。真实离线回归已区分显式停止回执与 FIFO 退出事件，
自然退出顺序和持续受阻时的控制回执仍待验证。合成 adapter 通过真实服务组合验证：
目录延迟构造不支持计费轮询的第二个运行时后，`Unsupported` 不消费任一子队列，
也不回退；有无预约包装均如此。daemon 注册的 Codex 与 ACP 尚无计费轮询能力，
生产保持默认关闭。

历史回执不能仅凭 native ID 确认待交接的 `EntryAppended`。同一回执里任一同 ID 条目
与原始待确认内容冲突时，保留原条目，不阻止同批无冲突条目、游标或 leaf 的更新。
后续无冲突的精确历史可确认该条目，但不构成独立持久化证明，也不释放 live preview。
`Query::SessionHistoryPage` 的独立 Pi 文件读取也不是交接回执：回归覆盖后写入文件的
同 typed 正文，返回正确条目但不改变 live preview、预算、游标或 runtime 请求。

| 顺序 | 交付物 | 进入下一步的证据 |
| --- | --- | --- |
| 1. 来源与所有权（A5、B4、B5） | 在 runtime／adapter 能确认原 observation、generation、lease 与 source 的边界绑定相应事实，并随已接收事件传到 worker。主 session 用脱敏 Pi 录制和受控 adapter 区分已有证明与缺失能力 | 从生产 pump 验证 head 及 suffix 在 pressure、换源和 ABA 后仍按原 scope 处理。事实不足以绑定时进入可诊断的 unresolved／受限路径。同文不同 producer 保持独立 |
| 2. 接收预算与受限时的推进（B3、B5） | 利用 `AccountedPoll` 和 FIFO，逐段落实 raw、neutral batch、队列与 admitted preview 的 count／byte 预算及最大 fanout。审计 scratch 和实测资源峰值。明确超大单件、额度用尽、unsupported adapter 的处理，以及该 adapter 可独立推进的物理停止与控制回执 | 用生产入口覆盖超大单件、长期 pressure、工具事件对、额度耗尽与实际排空。分别断言 stop/reap/release 与 RPC／Exited 投递。若控制回执依赖被阻塞的 FIFO 后缀，须给出可验证的有限进展方案，或将该路径记录为启用阻塞项 |
| 3. canonical 交接和释放（A5、B1–B5） | 在串行、可合并且带 fence 的 history owner 内证明晚到 canonical 的可达条件，保留既有 idle 权威。在原 source scope 里将已持久正文与 live payload 精确对应，同时交接 alias／contributor 并结算共享成本 | 用离线生产回放覆盖最后一轮空读后的迟到、反序、重复 history、部分覆盖、歧义、断链和旧回执。完整证明才释放一次，未知保持未交接和有界受限。普通 Pi 缺乏权威事实的路径明确标为开放 |
| 4. 生产启用与 P1 验收 | 按 adapter 能力启用已验证的有界拉取，让生产用例走同一接收和交接路径，记录实际能力、日志、预算和失败结果 | A5、B1–B5 各自有生产入口回放和负例证据。生产仍关闭或未通过的能力保留开放，P2 继续等待 |

第 2、3 步在第 1 步的来源契约稳定后可以独立准备。接收侧按进程存活期的 custody
验收。精确交接证据或必要控制进展任一缺失时，主 session 记录复现与能力缺口，
据此确定需要补的上游能力。持久 journal 保留为未来设计选项。

### 当前消息流检查点（2026-11-18）

旧编号仅用于关联 [records.md](records.md) 的执行证据，不延续旧批次依赖。

| 已合入基础 | 定向验证 | 未关闭条件 |
| --- | --- | --- |
| 按会话发布（原 S0a） | Arc 行、脏集、local receipt／permission 失效、50／1 计数与指针门禁 | 仍有轻量 O(N) 扫描、整份 Model 克隆及全局失效回退 |
| Markdown preparation（原 S0b） | section-owned 复用、随机分片等价与 release-mode 回归 | 完整 AST 分析、原生 Block 克隆、context fragments；不关闭全部 S-G2 性能目标 |
| conversation 字段补丁（原 S1a） | 原生身份 append、原子拒绝、fallback 与 stream-only 不带 timeline；当前 schema 19 | S-G3 定向通过，不代表身份／handoff／StreamDelta 已完成 |
| P1 纯 reducer 与回放 | 纯 `StreamingMessage::apply_delta` 已接生产入口；10 个 merge 测试与两个录制生命周期回放 | wire/client 尚未接入；未提供 seq／offset 去重或精确 producer 证明 |
| P1 匿名中断 | 切换后保留有正文的匿名预览；domain 116／116、UI 顺序 13／13、Pi 回放 56／56 | 呈现局部 key 不是 native ID；legacy 淘汰未改，生产增长现由固定预算预检阻止越界，B5 未关闭 |
| P1 受限反序交接 | 唯一 producer／观察顺序／role-tool 及既有 reconciliation 同时成立时，canonical 先于 End 不再追加同一 live；domain 127／127、Pi 全包 224／224 | 不证明普通 Pi 无 producer 情形；保留 raw／授权 normalized fallback，不按正文新建身份 |
| P1 canonical payload 覆盖 | 唯一身份对应后，只有相等 typed blocks 被显示抑制；未覆盖 sparse slot／不同正文及 ambiguous IDs 保留；tool aggregate 只整份比较；canonical 不夺走仍显示的 preview key；新增 9 项通过，client history 27／27、Pi 回放 56／56 | 该次 ui-message 213／214，既有 reactive-runtime panic 仍失败。验收范围是显示覆盖，payload 释放和完整 handoff 待验证 |
| P1 事件补读 | 仅 Applied MessageEnd 触发原有串行读；多个 End 合并。晚到回放验证空读后保留游标和正文，两次 settle 与后续 start 不补读，下一次有效 End 补齐；service `projection_history` 52／52 | settled、quiet completion 不触发或重置 idle；没有新触发时尚无自动保证，离线读回执也不证明实际持久化 |
| P1 history source fence | native/file 变更轮换 token；accepted／deferred 绑定原 lease／owner／source，完成前消费精确 request；source ABA、旧 settings context、release、真实 mutex contention 均有回归；service 550／550、sessions 169／169 | source 失效即拒绝旧结果，不自动重读；不是 wire/source epoch 或 producer handoff，也不关闭完整 B4／B5 |
| P1 原子 preview admission | 共享只读预检和 opt-in `try_apply`；资源层固定默认预算在副作用前拒绝并返还原始 envelope；128 个 sparse previews／8 MiB＋1／Batch 原子性回归；domain 137／137、sessions 176／176；生产 forced fallback 已删除，真实 count／byte sole-body RED 现通过 | 生产固定预算保护 admitted previews，不等于限制已 poll 的 batch、scratch、raw、timeline 或 RSS；legacy 直接调用仍可能淘汰，不关闭 B5 |
| P1 队列原子准入 | borrowed `check_runtime_event_admission` 与 `try_take_event` 已接生产串行 FIFO；拒绝或 panic 保留原 front／suffix；单份 metadata pressure 对 unchanged head 不重复 scratch。批次收到时的 scope 同样约束后缀，真实 pump 的 source ABA 回归保留逐条原始事件；同源和受信文件确认通过。主线 Pi、sessions、service 1021／1021 | 服务接收时的 scope 只覆盖服务侧，逐条 native 文件归属仍需证据。测试中外部 End 提供受控容量释放。physical stop acknowledgement 已验证，FIFO 上 Exited／RPC 的推进、整体工具事件应用、byte／RSS 上限及 canonical 释放仍开放 |
| P1 Pi 接收额度与中立端口 | raw `poll_bounded` 限制 examined 记录及 completion 数；可选 `BoundedPoll` 按 source record 公布 fanout、整体交付工具事件对并复用 normalization；显式 `BoundedPollBatch` 与包装层证明已合入，agent-protocol 23／23、Pi 243／243、agents 21／21、host bounded 8／8 | quota／partial-empty 不冒充 empty proof；drained 不证明 join、consumer custody 或 commit。生产 caller 未迁移；不是字节、完整内存或 B5 边界 |
| P1 有界调度 | 默认关闭的 `enable_bounded_poll`、typed refusal、完整 batch 保留、partial 无 wake 续拉、true 后静默；显式调用不绕过维护轮次，in-flight 期间的 extension／retirement readiness 不被旧回执覆盖；隔离 sessions 192／192，主线后续 sessions 194／194，lib clippy／test-support／workspace check 通过 | 未启用生产、未持有拒绝的资源事件；count 不等于 byte／RSS 上限，没有受阻正文之后的独立控制回执进展；不关闭 B5 |
| P1 bounded 包装层 | Directory 所有 child 能力预检、全局额度预分配与轮转；Boxed 直接转发，Reserved 保留零额度无副作用和正额度 reservation cleanup；新增 13 项定向回归通过，workspace check 通过 | host 全包仍有 teardown／idle 超时，另一次 registry contention 仅串行重放通过；不由包装层局部通过关闭 B5 或全包门禁 |
| 窗口／历史与 daemon 分级日志 | [日志方案](logging.md) 的 owner-local 事件、HMAC 关联、结构去重、投递采样与恢复分级已合入；ui-sessions 146／146、daemon 97／97，关闭日志行为等价与隐私断言通过 | 初始订阅 callsite 尚无完整 E2E fixture。客户端恢复与 P1／B5 分别按对应门禁验收 |

2026-11-18 用户确认当前实现中首条 User 消失和冷开／重启后的重复尾段均已消失。
专项排查结束，后续在阶段 E 检查这两项常规回归。P1 按现有执行顺序推进。
此前 30 秒／16 次补读只是历史提案，未实施；不能借 quiet completion 重新武装 idle。

其他历史改动不列为消息流交付项。token 发布仍存在 canonical branch 扫描，不能
因为没有磁盘 I/O 就声称 O(delta)。命令、实际结果、失败与限制以
[records](records.md#测试记录) 为准；红色 workspace 门禁不能由定向通过替代。

### 消息流专项门禁

保留原门禁编号以便追溯既有证据；删除的编号不再代表待实施阶段。

| 门禁 | 操作 | 必须断言 |
| --- | --- | --- |
| S-G1 发布 | 50 会话中 1 个流式；异步本地回执无 backend revision 变化 | 仅脏会话重建重视图／tab 事实；其他行 Arc／版本不变；真实入口计数与脏集覆盖均成立 |
| S-G2 Markdown | 随机切分围栏、列表、表格、引用、迟到定义等，逐片追加 | 每步结果 ≡ 全文 prepare；已证明闭合块不重复准备；Copy／映射不变；release 计数有效 |
| S-G3 补丁 | timeline append、窗口滑动、entry 替换、stream-only、错误 baseline | 往返精确；无法证明时 Replace；原子拒绝；stream-only 不携带 timeline |
| S-G6 delta | 乱序、重复、丢失、offset 不符、迟到 canonical、scope 替换 | 快照 ≡ 快照 + delta；缺口退回快照；MessageEnd 不提交；C3 的投影／请求计数为 0 |

## 每阶段验证与最终验收

修改后只检查受影响 crate：`cargo ck -p <crate>`；触及测试则
`cargo ckt -p <crate>`。定向运行 nextest；doctest 另用 cargo test --doc。
本轮新增测试的重放命令和结果见 [records](records.md#测试记录)。

正式验收前按根 README 运行 workspace fmt/check/clippy/tests 及适用 rustqual；
保留本轮之前的失败，不擅自修复无关工作树。任何红门禁都要有具体归因，不能
把“基线已失败”写成“通过”。

关闭条件：A–E 全部有测试路径、命令、结果、fixture provenance 和失败复现场景；
实际资源计数满足测量门禁；原生业务验收完成；旧前缀／新窗口双 owner 已移除；
文档能力表与 adapter 实际能力一致。此前计划保持活动／未验收状态。
