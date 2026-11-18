# 沿现有分层的单连接与同步设计

[计划](README.md) · [文件清单](files.md) · [实施门禁](implement.md) · [调查](records.md)

**状态：原单物理连接提案，未作为当前实施目标。** 后续范围已调整为
[三层抽象与原生承载隔离](abstraction.md)：不强制单 socket，不建设通用 mux。本文保留当时方案；
其中强制 PTY 复用／通用 stream 调度的要求已撤回，新 owner／binding／stream 名称描述责任，
不是现有导出 API；具体字段与版本号在 G0 契约评审后冻结。

## 1. 基线与问题边界

当前 protocol version／minimum 为 5／5，wire schema／minimum 为 15／15。旧计划的
4／4、10／10、12／12 是历史值，不是这次兼容基线。桌面初次订阅和 resync 已使用 Windowed；
原生历史页与主 transcript 的 ancestry join 已接入，不再按“Full 默认、历史页仅后端”规划。

daemon 是业务权威；API hub 原子地取得 snapshot 和 listener，订阅事件以最后**实际交付**的
cursor 为 base。不存在持久事件恢复日志。缺片／背压后重建订阅并安装 bootstrap，而不是重放
旧 mutation。以下三套集合依然不同，不能借连接改造合并：

- durable `WorkspaceDefinition.session_ids`：持久成员；
- `BackendSnapshot.sessions`：当前 retained resources，包括 dormant session；
- `DiscoverSessions`：native catalog／发现结果，枚举不等于 retain、open 或恢复执行。

当前多 socket 主要来自 client owner 的构造方式，并非 daemon 只容许一个 Workspace。
但直接把 `Arc<RemoteClient>` 共享出去，会暴露 request 序列冲突、同 Workspace 兄弟 scope
被一起撤销、close custody 按物理 origin 绑定、统一队列饥饿，以及 attach tombstone 长寿命耗尽。
必须先处理这些隐藏的隔离条件，再收敛连接。

## 2. 分层责任，不重建协议栈

业务调用方向：

```text
NSH / feature controller
        │ typed intent / snapshot / request handle
client IPC adapter + backend connection owner
        │ wire DTO ↔ API，request / subscription / scope mapping
        ├──────── protocol envelope + transport bearer ────────┐
        │                                                     │
        └──────────────────────────────── daemon IPC adapter ─┘
                                              │ origin / binding / ledger / grants
                                      daemon authority / host
                                              │ Backend API
                                           service
                                              │
                                       sessions / adapters
```

这不是 `protocol → transport → wire → API` 的单条依赖链：protocol 定义中性信封和编码，
transport 收发它，wire 在应用适配边界描述业务 DTO；API 和 service 不认识 socket 或 stream。

| 负责层 | 本次改什么 | 不得承担什么 |
| --- | --- | --- |
| `octarium-protocol` | 现有帧／chunk／协商 limits；PTY mux 的逻辑 stream 标识、状态与非法帧规则 | Workspace、permission、provider、UI、重连策略 |
| `octarium-transport` | Unix／memory 的实际 IO、shutdown／cancel、完整帧写入；逻辑流 IO seam；QUIC 使用原有 adapter | 业务 grant 授权、历史读取、执行恢复 |
| `octarium-wire` | binding、registry observation、request addressing 的 DTO／转换；PTY grant、status／metadata 业务映射 | socket owner、physical writer、公平队列、API 状态机 |
| client IPC／backend owner | 每 daemon 一个 link owner；ID 映射、demux、quota、公平 writer、观察／输出 handle 和恢复编排 | 代替 daemon 判定执行完成，合并多个 Workspace Backend |
| daemon IPC | Unix 单 reader／writer，QUIC 多流由同 link 管理；origin／binding 路由、ledger／receipt translation、每流 admission／背压 | 在 reader 同步执行慢业务、重建服务状态机 |
| daemon authority／host | Workspace acquire 引用、精确 binding／grant／close custody、资源撤销；host 组合现有 Backend | 把物理连接存入 service，因观察释放停止 accepted work |
| API／service／sessions | 保持中立请求／订阅／权威状态；必要的 runtime-release 语义修正、source fence | 新增 `SocketId`／`ChannelId` 或 wire DTO 依赖 |
| NSH／feature controller | 绑定 typed handles、显示局部健康状态、提交显式连接／读取意图 | socket／credentials／全局重试 owner |

默认不新增基础 crate，不建立第二个 connection registry／recovery owner。扩展现有 backend
owner，并与 11-10 的 BackendLink seam 对齐。生产模块仍按 `foo.rs`／`foo/` 注册，禁止
生产 `#[path]`、空转发层或复制旧实现。

## 3. 身份、owner 与独立生命周期

### 3.1 目标拓扑

```text
Client process
  Backend connection owner [authenticated BackendId + authority context]
    current LinkGeneration ─── 1 physical business connection ─── daemon origin
      control / registry observer
      Workspace A binding ── API adapter ── subscription A1 / A2
      Workspace B binding ── API adapter ── subscription B1
      request map / permission / recovery / files / git handles
      logical PTY streams P1 / P2 / ...
```

连接前可用 profile／endpoint 暂存 dial 状态，认证后必须以 BackendId 绑定并串行化建连。
同 endpoint 不代表同 backend；同 BackendId 不代表不同 credential／rights 可以合并。
冲突配置不建立第二个隐式可写 owner，要求显式选择。默认 managed 启动与 attach-only
权限保持原状；管理通道不进入这张图。

区分以下身份，禁止互相替代：

| 身份 | 作用 |
| --- | --- |
| ProfileId | 持久配置／显示，非在线与授权事实 |
| BackendId | 已认证 daemon 的稳定业务身份 |
| LinkGeneration | client 本地连接 incarnation，异步结果／清理的 fence |
| daemon ServiceId／workspace ServiceId | 各自 API 服务寿命，不因为共享连接而相同 |
| WorkspaceKey | backend＋workspace 路由 |
| BindingId（提案） | 当前 origin 下一个逻辑观察／授权持有者，非 credential、非持久 ID |
| SubscriptionId／cursor | 单独事件流与交付进度 |
| API RequestId／wire RequestId | 服务级观察者身份／物理连接上消息关联身份 |
| session opening incarnation／runtime generation | 历史 opening 与执行代次，彼此独立 |
| PTY stream id／lease | 逻辑承载与精确已授权 observer，不是 TerminalId |

### 3.2 引入最小逻辑 binding，而非新业务服务

选择**独立绑定**：不同 Workspace adapter 即使指向同一个 Workspace，也各有 binding；
同一个 adapter 的 `Arc` 克隆只是同一 binding 的引用。这样保留原来多连接所提供的独立观察
和未提交 custody，避免将两个 UI holder 静默合并成一个权限消费者。

binding 在已认证连接内由 daemon 发行，并固定 WorkspaceKey／service／incarnation。
业务 wire 操作通过显式上下文携带或解析 binding；不把它穿透到 API/domain。已有 subscription、
grant、file handle、PTY lease、close preparation 在 admission 时绑定所属 binding；以精确
handle 操作时仍校验 origin＋binding，不能只因同一 origin 就获得兄弟权限。

具体落点：daemon 将现有 connection 级 close owner 拆为 binding 级 host-local custody；
permission／recovery 独立 owner 继续保留，增加 binding 归属；Workspace 总引用仍在 authority
层维护。不得把 binding ID 伪装成 API close owner 或 client 自报的执行权威。

| 动作 | 清理范围 | 必须保留 |
| --- | --- | --- |
| drop 一个请求观察 handle | 本地 observer | accepted operation／retained outcome |
| unsubscribe／resync | 精确 subscription，替换有 generation fence | 同 binding 的其他流和业务 |
| 释放一个 binding | 其订阅、未提交 close custody、permission／recovery consumers、file/watch/image／git 观察、PTY observer | 同 Workspace 的兄弟 binding；已接受执行／已承诺 mutation |
| 最后一个 Workspace 引用释放 | 当前 authority 定义的观察资源 | 运行中 agent／PTY，除非另有显式 close／retire |
| physical EOF | 此 origin 下全部 binding、未提交 custody 与流 | accepted work；结果可能 Unknown，不重放 |
| 显式 session close／workspace retire | 现有 exact capture／generation 契约 | replacement generation 与其他 Workspace |

输出本地 scope 由 `(link generation, binding incarnation)` 定位，禁止继续按 WorkspaceKey
批量 revoke；reacquire 也不能覆盖兄弟 opener 的 scope。所有 delayed drop／release 只能撤销
自己的 incarnation。binding release 必须可确认、幂等且防重复减计数；它不是 best-effort
unsubscribe 的别名。

长寿命连接需要有界 cleanup：独立的控制容量／deadline，立即本地撤销，不在 UI 或 Drop
同步等待网络。若未提交权威无法确定已撤销，先拒绝该 binding 的新操作；只有无法保持安全
隔离时才关闭整条连接。整连接 fail-closed 是有记录的安全兜底，不得静默放宽 permission
语义，也不能承诺物理链路故障时兄弟 Workspace 仍在线。

binding release 不删除其已接受 operation 的 pending／completed ledger 与身份映射：它们由
origin 继续有界保管到既有 expiry／eviction／EOF，原响应仍可结算原 request handle。释放后的
精确 outcome 观察只能使用仍存活的原 request custody；没有该 custody 时明确不可查询，
不能借兄弟 binding 重新获得读取权限。`release_origin` 才是 origin 整体回收，不能用于
模拟一个 binding 的 drop；retained completion 不构成继续执行新 mutation 的授权。

## 4. 请求、结果与重放防护

### 4.1 两个命名空间

保留 API `RequestSequence`：它属于获得的 Workspace ServiceId，command/query 共用该服务
序列。同一 ServiceId 的多个 adapter 必须共享这个 sequence，不能各自从 1 开始；owner 保留
其 namespace 到该服务寿命结束，零引用／同 service 重连不能重置计数。新增或收拢**连接级
wire allocator**，涵盖 control、command、query、cancel、outcome、subscribe、grant、PTY attach
等所有请求，取代按 adapter counter 直传和大常数分区。

client 映射至少记录：

```text
(LinkGeneration, wire RequestId)
    ↔ (binding incarnation, WorkspaceKey, API RequestId, operation kind, phase)
```

wire request 的 daemon service 身份仍来自 handshake，不能把 API 的 workspace service
改成 daemon service。daemon ledger 继续关联外部 API observer 与真正的 service request；
双方映射各司其职，不新增第二套业务执行 ledger。

binding 的认证／归属校验必须在 ledger duplicate replay／attached waiter／outcome 返回之前
完成，不能只在 Fresh dispatch 校验。ledger entry 固定原 binding／operation custody；cancel、
直接或递归 outcome lookup、receipt translation 同样校验原归属。知道兄弟 request ID 不等于
有权观察、取消、重放或领取 secret；拒绝不能泄露其是否存在或返回兄弟结果。

- admission、ID 分配和 pending 注册必须原子且有界；重复 pending ID 拒绝，不能 `insert`
  替换旧 waiter。真正发送之前失败可以明确未发送；可能写出之后必须保留不确定性。
- cancel 覆盖 queued／unsent／sent／early cancel；取消一个本地 observer 不取消兄弟请求。
- retained outcome、receipt 内嵌 request、递归 retained query 都按各自原始 observer 翻译；
  稳定 queue operation／recovery transfer ID 不翻译成新的 transport request ID。
- map 被淘汰／过期／深度超限明确 Unknown／Expired，不能猜测 ID，不能因此重复执行。
- wire ID／binding／stream ID 使用 checked allocation；耗尽拒绝新 admission，不 wrap、不复用
  活跃或迟到消息仍可能寻址的身份。

### 4.2 attach 的长期防重放

当前成功 attach 在 ledger 留下不可淘汰的 transient tombstone 直到 origin EOF；4096 次历史
attach 就可能耗尽共享 ledger，即使已经没有 live stream。这是单连接切换前的阻断项。

目标是保留“同 ID／改参数都不得重新发 grant、结果不保留 secret”，同时让已完成 attach
证据可压缩。优先方案：连接 admission 顺序发行 wire ID；daemon 在首次 ingress 做有界
pending／outcome 查找和单调 admission fence。已淘汰的旧 ID 一律 stale／result-not-retained，
不重新执行；已保留 ID 仍按现有语义观察原结果；成功 attach 另保留 compact high-water，
不依赖每次永久 tombstone。失败 reservation 的提交点、重试身份、跨 flow 公平调度和到达顺序
必须一并冻结；分配顺序不等于发送顺序，不能直接套一个未经排序的全局 `max(sequence)`。
QUIC 不保证跨流到达顺序，必须用显式 admission 次序／有界重排窗口或经证明的等价机制，
不能将 Unix 的单字节流顺序假设搬过去，也不能为防重放把 QUIC 全部数据塞入 control stream。

G0／G2 必须证明具体算法在请求重排、失败 admission、重复请求、改参数、旧帧与恶意 peer
下都安全；如采用独立 attach namespace，必须同时防止旧 ID 改成其他 operation 获得执行。
不能通过随意淘汰 tombstone、无限增容或周期重连掩盖问题。

## 5. Workspace／会话同步正确性

### 5.1 保留原子快照和每订阅游标

每个 subscription 独立执行 snapshot＋listener 原子获取，base 为最后交付 cursor；允许服务
revision 跳跃，不允许 service 不同、base 不匹配或回退后继续归约。client 按 subscription
路由，完整校验再原子安装，失败局部进入 resync barrier。旧流关闭／重建时的迟到帧不能覆盖
replacement。共享连接不引入全连接业务 revision，也不合并 Workspace snapshot。

订阅替换需预留新旧并存容量，或新增同一逻辑订阅的原子 replace 操作；本计划优先保留现有
create-before-drop，按最大并发替换数保留 headroom，不能遇到满额就先丢旧 snapshot。

### 5.2 修正 release 与 remove 的语义

当前普通 `ReleaseSession` 停止 runtime 后可以保留 dormant resource，却发布
`SessionReleased`；IPC cache／daemon diff baseline 按 key 删除，UI 又按 generation 删除，
与 fresh snapshot 不等价。

目标语义分开：runtime release 表示精确 generation 退场，retained row 是否存在由权威 snapshot
与显式 resource removal 决定；资源移除只删除被捕获的 opening incarnation。优先复用
`SessionChanged` 发布 dormant state，把 release 作为 completion／生命周期事实而非无条件
membership 删除。若现有事件不能无歧义表达，则在 API 定义最小语义区分并同步 wire，
不要把修复只藏在某一 client reducer。每种 release／close／reopen 都必须通过“三方同态”测试：

```text
daemon subscription baseline
  == client IPC cache
  == controller retained projection
  == same authority point's bootstrap (after projection to the same mode)
```

runtime generation 不是 opening incarnation；旧 release 不得删 replacement，history cache
只在真正资源移除或正确 source／opening fence 变化时失效。

### 5.3 历史失效独立于可见窗口

不能用 `patch.conversation.is_some()` 判断历史源是否改变。Windowed 可隐藏源变化，同时
`transcript.sources`／相关 provenance revision 已变化；例如最后一条超出 64 KiB 的历史消息
原地扩展，可见 timeline 前后都为空。

client 明确比较 source identity／revision 与 opening incarnation，驱动页缓存 stale／版本推进，
拒绝旧 request completion；与可见 timeline equality、runtime generation 分开。对 source
变化只能标失效、不得后台自动拉页；Tail／Older 仍由用户读取意图驱动。service 继续保持
reader-local 固定 view／native identity／opening fence；不要把 runtime generation 当历史版本，
也不要求每个 token 都摧毁 native reader。较弱的 `session.revision` 回退方案会过度失效，若
采用必须记录代价和契约，不能默认等同 source identity。

保持当前 ancestry join、重复／缺失父节点保护、page incarnation、显式 reset-required／TTL，
不把 append-order page 直接 prepend 成权威 transcript。检验 page 与 live handoff 不丢行、
不重复、不跨 branch 伪造拼接；这次不承诺 canonical conversation eviction。

### 5.4 registry 与后台观察

一个 backend/service 级 registry owner 负责原子 snapshot＋live subscription、revision fence
和 reconnect 重建；Workspace observers 只消费它，不把迟到的 workspace bootstrap registry
覆盖更高 revision。registry-only 观察不 acquire/open 全部 Workspace、不 hydrate provider、
不领取 permission／recovery grant。缺少现有中立 observation seam 时，在 daemon authority／
API 边界增最小 registry observation，再由 wire 暴露；不要把 Workspace Session DTO 用作
全局 registry 流。

原子性落在现有 store registry authority，而不是任一 workspace hub：
`WorkspaceRegistryAdapter` 的共享 state lock 内同时 capture snapshot／durable revision 并注册
有界 listener。正常 mutate、captured removal、client-write 后 refresh／部分失败后的 durable
adoption、flush refresh 均进入同一通知屏障，只对实际 committed revision 变化排入通知，
不在锁内调用 consumer。host／daemon 必须共用这一 adapter authority，不能各自 reopen 独立
内存副本。store 只提供存储中立的 committed-revision 通知，host／daemon 负责 API／wire
适配，不把 connection、subscription DTO 或新的业务服务放进 store。

durable registry revision、Workspace hub revision、registry observation cursor 分域；
无 workspace worker 存活时的 register／remove／membership mutation 也必须被观测。
外部持久 writer 如属于当前支持范围，必须有 backend 级 refresh/adoption producer，不能依赖
某个 Workspace worker 的轮询才看见；跨进程存储协调不是用 socket owner 替代。

Foreground Windowed、background Metadata／Cold／Warm 属于各自订阅策略，保持可独立。
本计划只建立正确 owner 与可复用能力，不因此启动所有后台内容同步；多 daemon UI、未读
策略及后台 Hot／Warm／Cold 产品规则继续由原计划负责。

## 6. 单连接调度、限额与故障边界

### 6.1 reader／writer

Unix 每条物理字节流连接一个 reader、一个序列化 writer、一个连接终止 fence。QUIC 则由
同一 link owner 管多个 stream 的 reader／writer／独立 reset，共享连接配额，不强制全连接
一个 IO 循环。所有 reader 仅做有界解码、验证、demux 和 admission，不能等待慢 query、
PTY parser／满 inbox、IO write、subscription result flush 或任意 worker。控制响应接收不能
依赖它自己尚未能读到的 Consumed／InputResult。

writer 分离有界控制 reserve、业务／事件、bulk／PTY 数据流，按完整调度单元加权公平服务；
有 burst 上限，防止控制洪水反向饿死业务。控制包括 heartbeat、flow credit、cancel／close、
input receipt／metadata 及必要的安全撤销，但每类都单独限额，不能把巨型结果伪装成控制。

结果大对象保留 chunk reassembly，按 chunk 调度；单个原子帧不可被优先级抢占。分别约束
最大帧、调度 chunk、排队 bytes／count、per-stream credit、全连接／全进程内存。Unix 单字节流
的 kernel head-of-line 仍存在；不能承诺逻辑 mux 获得 QUIC 的跨流隔离。

Unix 完整帧只有一个 writer 写，不能克隆 writer 并发 `write_all`。短写后超时／失败可能已经
写出前缀，必须终止该 Unix 连接且只记录首因，不重试帧、不继续解析后续；相关 mutation
成为 Unknown。QUIC 完整 frame 的截断／reset 依其 stream 边界处理，通常只终止该 stream
并保留 outcome 不确定性；只有连接级错误才扩大到所有流。真实 write deadline、shutdown
唤醒及 worker 退出必须可验证，不以 trait 默认 no-op 代替。

### 6.2 配额与 overload 策略

以下为调查时各层现值，不是统一目标，也不是本次放大限额的授权：

| 对象 | 当前边界／问题 | 目标 |
| --- | --- | --- |
| 订阅 | daemon 16／connection；protocol limits 中还有 256 字段，含义须核对 | 明确协商字段含义，steady-state＋并发 replacement headroom，局部拒绝 |
| pending requests | client 256；protocol in-flight offer 64 | admission 遵守有效协商值，按 binding 计数／bytes 公平配额 |
| event inbox | client 64／subscription；协议 backlog offer 1024 | 每流 overflow→sticky resync，不阻塞 reader |
| writer | daemon 512 items／8 MiB；当前主要只有 Pong 优先 | 分 flow 公平＋有界控制 reserve，count／bytes 双限 |
| frame／chunk | control 1 MiB，bulk 16 MiB，chunk 64 KiB，object 80 MiB | 解码前按 negotiated/class 限额；chunk 可交错、分片状态独立 |
| reassembly | 现有 aggregate ceiling 96 MiB／connection | 增加 class／per-flow 准入与 aggregate 证据，不用对象上限推导 RSS |
| PTY observer | credit 256 KiB；origin 96／global 128 grant/stream；32 MiB credit | 共享 origin 后仍受双层配额约束，撤销到真实 teardown 前继续占位 |
| permission／recovery／cancel／ledger | 有界，但原先分散到多 origin | 审计 aggregate、清理、等待者与 anti-replay，避免长期容量泄漏 |
| history | 32 sessions、8 pages/session、8 MiB encoded、2 MiB/page、4 pending、120 s | source fence 正确；decoded／UI／canonical 分层独立预算 |

局部慢订阅进入 resync；PTY 数据只在 credit 内 admitted，满流显式 revoke/reset；新请求可以
在未发送前 Backpressure；安全清理走 reserve。失控总量、不可恢复连接 framing、Unix 部分写
失败、连接认证错误可以终止整连接；QUIC stream-local 错误按上一节隔离。每类终止有
typed cause，不能把全部失败记录成泛化 events error。

## 7. PTY 最后接入：保留协议语义，只更换承载

### 7.1 Unix 逻辑 stream

复用现有 12-byte header 的 channel 能力，但不把“已有 channel 字段”误认为 mux 已实现。
control／握手仍保留 channel 0；非零逻辑 stream ID 由单一 owner 分配且本连接不复用。
OutputBind／open、ack／拒绝、Data、Consumed、End、Gap／Metadata、InputData／InputResult、
Close／reset 的路由／终态规则在 protocol 层冻结，业务 lease／grant 校验仍在 daemon authority。
每次 open 只能 redeem 一次现有短期 grant；logical stream 不是未经授权的 TerminalId 路由。

transport／client output seam 返回虚拟 reader／writer／cancel handles；cancel 只关闭精确流，
不调用共享 socket shutdown。client remote reader 统一 demux，不为每 PTY 增物理 socket reader。
daemon 从 Unix 专属 output serve 提取 authorize／pump 状态机，交给同一连接 reader／writer。
listener 不再把 OutputBind 首帧当作第二业务 socket 的永久路径；迁移期旧路径只能明确协商，
不得 silent fallback 多开 socket 来伪装单连接成功。

QUIC 复用一个业务 connection 的可靠双向流，保留其 stream mapping，不为了 Unix channel
方案强迫所有消息走一条 QUIC control stream。冻结契约须明确两种承载共同的上层 seam、
独立顺序／reset 及连接 credit 差异；Windows／remote 仍分别验收，不宣称已支持。

### 7.2 不可改变的 PTY 不变量

- opaque terminal bytes 保持二进制，不改成 JSON／base64，不解析成业务事件。
- parser 实际应用 bytes 后才累计 Consumed；dequeue／render 不是消费；重复 ack 不增加 credit。
- offset／generation／lease fencing、1 MiB replay、显式 Gap、reset 与 replay prelude 保留。
- Data tail 在 End 前被处理；End 只结束 bytes，metadata 观察可继续到 detach；metadata、
  input receipt 不依赖 output credit，耗尽输出 credit 时仍能得到输入结果。
- 输入保持一次原始有界 write 与匹配 sequence，撤销和 admission 线性化；不确定写入不重放。
  resize／close 继续使用现有 RPC，不新增 JSON input fallback。
- stream 错误与 connection 错误分级：完整合法 framing 内的旧 lease／未知已关闭流可以
  局部拒绝；Unix 长度溢出、不可恢复 framing、部分写出错误必须关闭 connection，不能猜
  边界；QUIC 保留其独立 stream reset／truncation 的局部故障语义。
- detach 不杀 PTY；origin EOF／binding release／显式 revoke 的 authority 先撤销，再异步清理。
  authority→ledger→output registry 锁序保持，无网络 IO 在锁内。

## 8. 连接故障与恢复

保持现有唯一 reader 配合的诊断心跳：不因一次 missed Pong 推断 daemon 死亡，也不另起
心跳 socket。共享连接的一次真实 EOF 影响所有 binding，这是目标拓扑的真实故障域。

恢复由同一 backend owner 编排：旧 generation fenced→记录各 original outcome→撤销旧
观察／grant／output handles→重新 handshake 验证 BackendId／epoch→显式 reacquire binding
和 snapshot／subscription。旧连接不能接收新的业务提交，不与新 generation 并存为两个可写
owner；异步 teardown 只允许停止态清理，不得复用原 authority。

结果不明的 mutation 不自动 resend。现有 ledger／映射可查时精确查原结果；新 origin 未持有
原映射时报告 Unknown／Expired 并按业务权威核对，不能承诺跨连接 exactly-once。
permission／recovery grant、close preparation、PTY observer 不跨 origin 迁移。重连也不自动
OpenSession／hydrate provider 或领取新权限。自动退避重连的产品策略仍在 11-15，不能借
本次 transport 改造扩大原有显式恢复授权。

## 9. 兼容、切换与验证边界

纯 client owner／request map 修正不必修改 bytes。binding／registry DTO 的新语义、PTY stream
framing 和 negotiated limits 变更分别列出 schema／protocol 的兼容矩阵及 capability。
不能只 bump wire schema 就声称旧 protocol peer 理解非零 output channel，也不能接受旧 peer
后继续发送新 framing。是否 bump minimum／暂留旧路径由 G0 冻结，不预写可能冲突的“下一版”。

先通过旧业务路径的同步回归，再分别切 RPC／订阅共享、PTY mux，最后移除旧输出 socket
路径。开发阶段可保留显式测试开关；禁止运行时无提示混用新旧 owner 或重试已不明操作。

正确性测试必须从 public seam 和真实 daemon 同时证明：跨 Workspace／同 Workspace
兄弟隔离、增量／bootstrap 等价、native page＋live handoff、共享 link 故障收敛、长期 attach
不耗尽证据、饱和双向无死锁。减少 socket 数只是一个可观测目标，不是性能与内存验收证明。
