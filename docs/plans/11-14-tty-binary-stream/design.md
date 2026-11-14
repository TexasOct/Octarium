# 输出链路设计

状态：Unix 本地协议、daemon pump、client adapter 和事件驱动 parser 已实施。
Windows／remote 接入仍是提案；原生性能、固定 VT 总容量及内核缓冲预算仍待验收。
以下明确区分当前源码与后续目标；测试证据见 records.md。

## 1. 当前链路与保留的语义

替换前 `pty.read` 是立即读取 replay ring 的 JSON RPC，不是 long poll。
`Vec<u8>` 经 JSON 整数数组、通用 `Value` 和请求结果往返；终端与文件／Git 等业务共用
workspace request link。当前生产 Unix output 已独立并使用二进制 Data；旧 `pty.read`
仅保留诊断和 legacy fixture 入口，不作自动降级。输入／resize／close 仍使用控制 RPC。

已有单槽 latest-frame mailbox、只转换选中终端的新帧、隐藏终端不保留显示帧等优化。
不能把它们列为待实现，也不能据静态成本认定绘制就是卡顿根因。

保留：daemon 持有物理 PTY；observer detach 不关闭 PTY；workspace release/retire
按现有所有权规则执行；输出 replay 当前每 PTY 1 MiB，允许显式 gap，不保证无限无损。
新 observer 从 retained first 开始；超出 producer next 的 cursor 拒绝。
prelude 只在新建／重置 parser 时注入一次，不计入输出 cursor。

## 2. 小接口，三种 adapter

```text
控制 RPC: open / acquire / pty.output.attach / input / resize / close
                              │ 授权与一次性 grant
                              ▼
PTY → bounded replay → output pump → OutputLane → bounded inbox → VT runtime
                        ▲               │                          │
                        └──────────── parsed Consumed ─────────────┘
```

- `crates/transport/src/output.rs` 提供 output connector/lane seam：独立 reader、writer、
  取消句柄和真实 deadline；不沿用 `Transport` 的默认无限等待／空 shutdown 承诺。
- client 显式注入 output factory；不从 trait object 猜地址，不让 terminal UI 认识
  Unix path、pipe name、QUIC stream id、证书或 reconnect manager。
- `RemoteClient::connect` 可保留为无 output capability 的测试／诊断入口；
  生产从 `connect_with_output` 注入 adapter。QUIC 不强行实现不真实的 `try_clone`，
  business link 使用其独立 reader/writer adapter，接入 11-10 的 `BackendLink`。
- Unix：同一监听地址上的另一条连接。首帧 classifier 区分 Hello 与 OutputBind；
  输出连接不创建第二个业务 origin，不进入普通 request/ledger writer。
- Windows：独立 duplex Named Pipe instance，使用同一 classifier 和帧；权限与取消
  详见 [platforms.md](platforms.md)，不是 Unix path 的字符串替换。
- Remote：同一条已认证 QUIC business connection 新开可靠双向流；不新建第二条
  QUIC connection，不用 datagram，也不走通用 bulk Chunk 的业务语义。

## 3. 协议与兼容

当前源：protocol/min 为 4/4、schema/min 为 10/10，ALPN 为冻结目标 `octarium`。
已替换原 protocol3/schema9 和 `octarium/3` 占位符，必须配套升级 client／daemon。
旧版本明确拒绝，不静默 `pty.read` 降级。11-10 冻结面和 reference 决策已同步；
远程业务接入仍未因此完成。

复用 12-byte protocol envelope；当前已追加 kind 14–21：

| 帧 | 方向 | 内容和约束 |
| --- | --- | --- |
| OutputBind | client → daemon | 有界 grant、协议参数；不含任意 workspace 选择权 |
| OutputReady | daemon → client | stream identity、first/next、起始 cursor、prelude、获准预算 |
| OutputData | daemon → client | gap generation、起始 byte offset、原始字节；len 由帧长校验 |
| OutputConsumed | client → daemon | generation、累计 parsed_next；不得超出已发送范围 |
| OutputGap | daemon → client | 新 generation、跳过范围和重置起点；是唯一允许的显式跳过 |
| OutputMetadata | daemon → client | 有界、版本化元数据；只发变更，可合并最新值 |
| OutputEnd | daemon → client | generation、final_next；退出状态来自 Metadata，先排空前序 Data，再交付 End |
| OutputError | 双向 | 有界错误枚举，不反射票据或任意输出内容 |

结构字段使用统一整数编码与 checked arithmetic，decoder 在分配前校验 kind、方向、
长度、上限、offset 溢出、generation 和状态机。输出字节不作 UTF-8 解码或换行转换。
Metadata 如采用 JSON 小对象，必须单独封顶，不允许把 Data 再包回 JSON。
未知／非法帧只关闭该 output lane，不改变其他 workspace 权限。

## 4. 解析进度，不是收包进度

runtime 接口已改为非阻塞 `try_pull`、注册 wake 与异步累计 `parsed`。
socket reader 只填有界 inbox；收包、dequeue、渲染帧生成都不确认 credit。
ACK 使用独立可合并 mailbox，不能挤入可能已满的输入队列，也不能在 parser 线程写 socket。
parser 不再直接调用阻塞的 write/resize/close。runtime 拆分 parser 与唯一 I/O owner：
`Pty` 的 output handle 交 parser，输入／resize／close owner 交 writer，不要求 `Pty: Sync`。
用户输入与 terminal replies 进入同一有界 FIFO，admission 是顺序线性化点；只有真实远端结果
完成 receipt，Unknown 不重发。writer 腾位唤醒 parser。output 有独立 shutdown 句柄，
控制连接写有2秒timeout；已在途控制RPC仍可能等待原有130秒结果期限。runtime关闭deadline
到期如实返回 JoinPending，不宣称能即时中断在途RPC。`split_control` 返回独立控制handle。

reply 缓冲64 KiB，writer FIFO为8项、每次输入至多16 KiB。FIFO满则保留回复、等待writer
腾位；已应用VT的credit仍先确认，sync timeout仍可唤醒。超过reply硬上限显式终止observer，
不允许丢回复后继续或无界扩容。EOF回复通过drain barrier结算，再发布退出状态。
单次parser调用的回复容量证明与预留、完整控制RPC取消仍是后续门禁，未由本轮实现。

每次 advance 再分至多4 KiB子块，子块间查同步deadline与控制状态，未实现elapsed时间片。2 ms只是后续让出目标：
advance 内部也可能结束同步更新、一次回放整个缓存；公开 stop_sync 同样不可分片抢占。
输入公平性必须测量最坏同步回放，不能由分块大小推导硬实时保证。

`vte::Processor::advance` 可能只接纳同步更新缓存，不代表已经应用到 Term。
以同一 generation 的累计 fed bytes 减 `sync_bytes_count()` 计算保守 parsed_next，
在 runtime 每次推进／flush 后重算；prelude 独立喂入、flush 后才建立输出字节基准。
遇到 gap，旧 pending bytes 被明确记为 skipped，不能当 consumed；reset parser 后切换
新 generation，忽略旧 ACK。跨包 UTF-8／CSI 的 parser 内部少量状态不要求等到完整字符才 ACK。

锁定的 vte 0.15.0 同步缓存初始化申请2 MiB容量，timeout为150 ms；缓存内容上限接近2 MiB，
clear 不释放该容量。严格 parsed ACK 配合256 KiB窗口不能只等待 ESU：否则窗口耗尽会挡住
结束同步的后续字节。初始方案在 sync pending 达128 KiB时主动 stop_sync，另保留不依赖
新输入／credit的 timeout 唤醒；以4 KiB子块约束阈值超调。压力 flush 可能拆开应用请求的
同步显示区间，必须专门验收显示与延迟；若不可接受，重新评审窗口／ACK策略，不能伪报消费。
prelude 也按同一子块与压力规则处理。容量基线、实际缓存内容和 reply 峰值分别统计。

EOF 时先消费所有前序 Data，flush 同步缓存，按 drain barrier 结算 terminal replies，
再确认 final_next、发布退出状态。公开 stop_sync 清空缓存；内部 ESU 可能保留新 BSU 后缀，
因此 runtime 在每次调用后重算 pending，不依赖一次 advance 必定完成全部同步更新。
原来的20 ms read／退出后200 ms轮询改为事件与 deadline 驱动；注册后重查避免丢 wake。

## 5. 全链路预算

以下为当前源码值及尚未完成的预算目标，不是已测最佳值：

| 项目 | 初始提案 |
| --- | --- |
| Data pump／硬上限 | pump 每次至多16 KiB；codec 64 KiB；client 合并连续 Data 至64 KiB，不额外等待1 ms |
| 每 observer 未解析窗口 | 256 KiB；含已发未确认及应用层 pending 的统一 byte accounting |
| 全局 grant／stream 信用上限 | daemon 至多128个（每origin96），合计32 MiB未解析信用；撤销中的live pump到实际退出才归还名额。不是总动态分配／RSS预算 |
| 单 observer 同步缓存压力阈值 | 128 KiB；到阈值主动 flush，另保留150 ms timeout；均需评审显示语义 |
| parser 固定容量基线 | vte 每实例申请2 MiB同步 Vec，另计 Term/scrollback/replies；独立总容量预留器尚未实施 |
| 单次 parser turn | 接收块至多64 KiB、推进子块至多4 KiB；检查关闭／同步deadline，不提供2 ms时间硬上限 |
| 未兑换 grant | TTL 10 s；与live stream共享每origin96／全局128名额 |

ACK 累计合并，窗口不能按帧数计算；重复 ACK 不增额，倒退／越界 ACK 拒绝。
当前未解析信用从 reader／inbox 延续到 parser持有块／VT同步缓存，到实际 parse、显式gap
或取消才释放，dequeue 不释放。client inbox还限制128个事件并合并相邻 Data。
这不是对每个临时复制块收费的 allocator：临时副本、内核缓冲和固定2 MiB Vec另外计入
内存测量。总固定容量预留和完整动态分配预算是后续门禁，不能宣称每终端只用256 KiB。
单 observer、origin、connection 和进程均有限额。单 metadata 最新值与 End/Error 保留
有界控制位置，但不能越过需要先应用的 Data。输出 pump 每轮有 byte/time quantum，
多个终端公平调度，不为每个 observer 新建无界线程／任务。

replay 仍是有损1 MiB：慢读者落后时在有 credit 后显式 Gap，再发送 retained 数据。
收到显式 Gap 时可清除尚未消费的旧 generation Data，并整体重置 parser；不跨
generation 拼接 ANSI，也不把清除字节报告为 consumed。gap 的显示重置沿用既有规则。
若以后要求无损，必须改为阻塞 PTY producer 或持久日志，不能仅靠更大 client 缓冲。

QUIC 与 Named Pipe/Unix 的内核缓冲也要单独统计并限额；应用窗口不是总 RSS 上限。
QUIC stream/connection receive window、send window、并发流和 writer 队列需按同一预算
设计，为 control/request 留余量。独立流消除流间有序交付阻塞，但仍共享拥塞和 connection
credit；不宣称 remote latency 恒定。BDP 大于窗口时允许在硬上限内调参，记录吞吐权衡。

## 6. 唤醒与元数据

PTY append、退出、前台状态变更、credit、撤销和断线共同唤醒 pump。
使用 revision + 注册后重查 + 合并通知，不每输出块投递一个无限事件。
只在短锁内截取有界 replay snapshot，不在 PTY/workspace/grant 锁内网络发送。

terminal-agent 权威快照在 service reducer drain 后才更新，不能在 reporter.observe 时
读取旧值。复用后端 `snapshot_subscribe` 的 `TerminalAgentsChanged` 唤醒，不另写 service
worker。OutputEnd 结束的是字节流；只要 observer 还存在，metadata lane 可继续交付退出后
的名称／agent 状态变更，直到 detach/revoke，不能留下200 ms metadata轮询。

## 7. 授权、秘密与失效

attach 控制操作在原 business origin、workspace/service/terminal/observer 权限检查后签发
32-byte随机、短期、单次兑换 grant，绑定 backend epoch、租约 incarnation、原控制会话、
cursor 和预算。检查与登记、兑换与撤销必须原子排序，不能检查后解锁再插入。
复用同一 terminal key 的新 acquire 不复活旧 grant。

本地 output 连接仍需独立 peer/token 验证并匹配原主体；不能仅因知道一次性 ticket 就
获得其他用户权限。QUIC 校验同一 authenticated principal 与确切 business connection/
control session，TLS 可选 mTLS 并不自动赋予 business 权限，enrollment-only 不能 attach。
OutputReady 不产生新 workspace lease、origin 或恢复权限。

attach 响应含秘密，不能进入通用4096项 ledger 的完整 JSON 缓存。引入 transient result
策略：只保留无秘密的完成标记；原响应只发原等待者。重复 request／并发等待者收到
专用 `ResultNotRetained` 错误，`WireRetainedOutcome` 新增 `TransientCompleted`；
向 API 转换时返回明确“不适用于 query/command”的错误，不伪造业务 Command 结果。
`WireErrorCode::ResultNotRetained` 使用稳定枚举编码，向现有 API 映射为 Unsupported；
control client 应在 wire 层识别，不匹配 detail 字符串。不扩展通用 `Outcome`，不新建第二套
结果 ledger。当前 ledger 淘汰后没有防重执行保证，因此 attach DTO 增加 per-origin 单调
`attach_seq`，并采用以下专用 admission：

1. client 每个 origin 只允许一个在途 attach，等响应或其确定超时才发下一个；不是只串行
   生成序号，也不串行运行输出流。QUIC 跨流无顺序，不依赖网络按序到达。
2. 原子区内按 workspace/origin authority → ledger/grant state 的固定锁序，先校验活跃租约，
   再检查 RequestId 和单调 attach_seq/request sequence；相同 ID 一律拒绝，
   不复用参数、不签新票，也不保留参数指纹。
   所有相关路径遵守同一锁序，禁止在该区内 executor 等待或网络发送；具体 owner 在 S0冻结。
3. authority → ledger → registry 锁序内检查 ledger和grant配额，签发成功后提交
   high-water与无秘密TransientCompleted。attach不走异步executor；预留／签发失败
   不消耗seq或tombstone。原响应传输失败不回退已提交的high-water。
4. attach_seq/request sequence 不大于high-water返回ResultNotRetained。attach
   tombstone在origin存活期内不可淘汰，与普通结果共享4096项上限；满则拒绝新admission，
   不淘汰防重证据。origin EOF释放它们并撤销全部旧授权。

结果丢失后使用**新 RequestId＋新 attach_seq**重新 attach；旧 grant到期或主动撤销，受配额
约束。覆盖响应超时后旧请求迟到、乱序流、同ID改参、并发终端、executor失败与超过retention
容量的测试。这不改变普通请求的乱序语义，也不假称已有通用序列保证。
票据不写日志／Debug／错误反射／磁盘，失败路径同样覆盖。该 outcome 扩展随 schema10评审。

origin EOF、workspace release/retire、registry removal、lease replacement、epoch change、
权限撤销、shutdown 均先本地失效并取消输出，再异步做远端清理。输出断线只 detach observer，
不杀 PTY。恢复由现有 business reconnect owner 执行；重新 acquire/attach，按有效 retained
cursor 重放或显式 gap，旧 epoch 数据丢弃。绝不自动重放 Unknown 的输入／resize／close。

## 8. 原生绘制后续

本轮不改变 cell 绘制、font metrics、dirty rect 或 scrollback 策略。
使用同一刷屏语料与构建比较 relay CPU/分配、PTY→parse、输入→回显、主线程占用与 footprint。
若 relay 改善而整个 client 仍卡，下一阶段根据栈证据处理绘制或帧构建，不能把测试通过解释
成用户症状消失。
