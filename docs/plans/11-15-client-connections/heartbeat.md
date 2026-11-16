# 心跳保活与失联判定

[入口](README.md) · [总体设计](design.md) · [后台同步](background-sync.md) · [门禁](implement.md)

**目标设计；诊断子集已实施，硬失联和恢复未实施。** 本页是本计划心跳参数与状态规则的唯一来源；
数值为初值，确定性单元测试通过不等于负载／8 h 长稳验收。
保活、失联检测、业务就绪与会话新鲜度是不同目标，不能用一个 connected 标志替代。

### 2026-11-16 实现切片

`ipc/remote/heartbeat.rs` 每条 RemoteClient 使用弱引用 monitor 和唯一 reader，15 s 接收空闲后
尝试 16 B 随机 nonce；writer admission 2 s、实际发送后响应期限 10 s、单 outstanding probe。
5 s scheduler gap 清除旧 deadline 并重新验证；有效业务入站不因缺 Pong 被误断。
健康投影为 Unverified／Responsive／Suspect／ControlCongested／Closed；有真实 daemon echo
和 owner 释放测试。漏 Pong 只记录 advisory WARN，三次或更多漏报仍不关闭连接；不自动重试业务。
真实写失败则立即封闭损坏 lane，并结算原 pending 为 Unknown。

client 保持业务 batch 的 writer ownership，但在完整 frame 之间服务待发 Ping；daemon 的 Pong
已改为独立有界 reserve，最多连续四个 Pong 后服务一个已排队业务 frame，不改变业务 FIFO。
同步 routing、正在进行的物理写耗时与 peer capability／兼容矩阵仍未闭环。因此下文 lost、
45–60 s 目标、重试退避与恢复规则仍是目标，不是当前行为。

## 1. 目标与已知实现边界

- 空闲连接有受控的小流量，避免中间链路空闲回收；本机 Unix 没有 NAT，不代表它不需要失联检测。
- 半开／黑洞连接有有限检测时间；明确 EOF、reset、协议错误不等待心跳阈值。
- 活跃业务流量本身证明链路有响应；心跳异常不应把拥塞误判成 daemon 死亡。
- 每个在线 backend 独立调度，不依赖选中的 tab、workspace、窗口可见性或 UI timer。
- 不以心跳维持 session 执行权、permission/recovery grant 或某个 workspace lease；这些按各自契约管理。

初始调查时源码（行号为历史证据；当前改动见 records）：

- `crates/protocol/src/frame.rs:73-75,190-210`：Ping/Pong 只能在 control channel 0；
  不需要新建另一种基本帧。header 12 B，payload 受 max_control_frame 限制。
- `apps/octarium-daemon/src/ipc/connection.rs:398-403`：已握手连接中按原 payload echo Pong，
  没有 nonce 解释；这不等于此处重新认证。认证仍归连接握手 owner。
- 初始 `apps/octarium-client/src/ipc/remote/reader.rs:78,143` 唯一 reader 每 200 ms 轮询，Pong 被忽略；
  当前 reader 已按 nonce 关联 Pong，200 ms timeout 仍不是失联判定。
- `crates/protocol/src/handshake.rs:74-135`：没有 heartbeat capability／参数协商字段。
- `apps/octarium-client/src/ipc/remote.rs:239-241,376-385,517-543`：大请求分片持有 writer mutex；
  单次 write timeout 2 s 不约束等锁和整批耗时，send_without_wait 不等于非阻塞发送。
- `apps/octarium-daemon/src/ipc/connection.rs:221-259,400-417,1195-1222`：Pong 共享 FIFO，
  20 ms 内入队失败可被丢弃；同步 request routing 也会延迟下一次 Ping 的读取。
- `crates/quic/src/identity.rs:311,340,344-353`：transport keepalive 20 s、idle timeout 60 s。
  QUIC application Ping 的业务接入尚不能从当前 Unix serve 路径证明，不宣称已完成。

当前调度替代见 `apps/octarium-client/src/ipc/remote.rs` 的 `send_frames`／`send_pending_probe`
和 `apps/octarium-daemon/src/ipc/connection/writer.rs`。上述大 batch／共享 FIFO 描述保留为历史证据，
不表示它们仍是当前调度实现；同步 routing 仍可能延迟读取下一个 Ping。
因此不能只加一个 `sleep(15s); send(Ping)` 线程后宣称心跳已经可靠。

## 2. 机制：单 reader、单 owner、单 outstanding probe

Link owner 保存 monotonic timestamps、generation、随机 nonce、probe state、连续失约计数和
重连预算；使用可注入 clock/random 进行确定性测试。不要为每个 session 创建心跳线程。

1. 最近一次**经过解码和当前 connection 验证的接收**超过 idle interval，安排一个小 Ping。
   写入成功仅说明本机接受发送，不能更新 last_verified_receive。
2. Ping 使用固定小 payload：版本标识和随机 nonce；建议 nonce 16 B、总 payload 不超过 32 B。
   payload 不含 BackendId、路径、token、会话内容或墙钟。最终编码先审兼容性。
3. 最多一个 outstanding probe。等发送获确认后计 response deadline；排队／等锁另有 admission
   deadline，不能让 response timer 尚未开始就无限等待。队列超时记录 congestion/admission failure，
   不是伪造「peer 没回 Pong」。
4. 现有唯一 reader 识别 byte-for-byte 匹配的 Pong，更新 RTT／probe success；其他业务帧继续原路 dispatch。
   不新增第二个 reader，不让心跳抢走 Response/Event/Chunk。
5. 错误 nonce、旧 generation、重复或格式异常 Pong 不满足 probe，也不作为恢复旧连接的证据。
6. 如果 probe 失约期间仍收到当前连接的有效业务帧，记录 heartbeat_degraded／控制拥塞，
   不能仅因缺 Pong 把活链路断开。需要另行诊断控制路径就绪度；会话 stale 仍单独处理。
7. 没有任何有效入站证明且连续 probe 失约达到阈值，结束该 generation，撤销相关 authority，
   进入有界连接恢复；不得由 heartbeat 调用 manager.stop/restart 或重发业务操作。

### 默认初值

| 参数 | 初值 | 说明 |
| --- | --- | --- |
| idle interval | 15 s | 无有效入站时才主动 probe；健康业务流可推迟 probe |
| probe admission deadline | 2 s | 包括排队／发送机会；不是自动推导 daemon dead 的期限 |
| response deadline | 10 s | 单调时钟，自实际发送确认起算 |
| consecutive misses | 3 | 首次 suspect；无有效入站且三次失约才 lost |
| probe concurrency | 每条被监控的物理连接 1 | 不按 session 或 workspace 重复发送 |
| idle 黑洞检测目标 | 约 45–60 s | 15 + 3×10 s 加 admission／调度成本；需压力测试，非硬实时保证 |
| reconnect base / cap | 0.5 s / 30 s | full jitter，避免多 backend 同时重连 |
| retry budget | 8 次或 5 min，任一先到即停 | ready 持续 60 s 后才重置，短暂 Pong 不重置 |
| global concurrent handshakes | 2 | 每 backend 的独立 heartbeat 不排在握手队列后 |

2 s admission deadline 的前提是 writer 可在有界时间内到达下一帧边界。当前已支持边界上的
控制机会，但单次 write timeout 不约束等锁／整批／完整物理写的总耗时，不能承诺这一上界。
持续本地拥塞可使连接降级／关闭以释放资源，但原因必须如实记为
local_write_congestion／control_admission_timeout，而不是 pong_timeout。

## 3. 控制流调度和背压

- 已实现：client 在同一业务 batch ownership 内，于完整 frame 边界发送唯一待发 Ping；
  不让其他业务 batch 穿插、不打断 header/body、不重复发送已被 writer claim 的 probe。
  已 claim 的物理写不误记为仍在等 admission；实际发送确认后才开始 response deadline。
- daemon 唯一 receiver 不得长期阻塞在业务执行；验证请求后交给有界业务执行 owner，保留协议顺序、
  请求 ledger、取消与 close 的原语义。不能无上限 spawn，也不能让控制帧绕过认证。
- 已实现：daemon 唯一 writer 为 Pong 独立预留最多 8 frames，合计 encoded bytes 不超过
  `Limits::CEILING.max_control_frame + HEADER_BYTES`（当前 1 MiB + 12 B）。只有 Pong 可越过业务 FIFO，
  连续最多 4 个 Pong 后服务一个已等待业务 frame；正常 16 B probe 不挤占业务队列的字节预算。
  reserve 满时仍可能拒绝 admission，不能宣称每个 Pong 都会送达。
- 尚待：一个 frame 的物理写不可抢占，需要完整 write deadline 和 routing／send 成本观测；
  当前 queue fairness 不等于端到端响应期限保证。
- Pong 发送失败、控制队列超时和普通 writer 背压使用不同原因；必要时终结 lane，确保 pending Unknown。
- 单 peer 的 probe 请求也应有速率／容量上限，不能让恶意或错误 client 用 Ping 耗尽服务端资源。

这里的 priority 是同一可靠连接上的逻辑调度，不是另开一个「总是健康」的连接代替原链路探活。
若一个 backend 有 control、workspace、PTY output 等多条物理 lane，各自需要合适的失效检测：
control Pong 只能证明 control lane。PTY 单向 output 采用 transport/stream 可用的检测机制，
必要时通过现有授权控制操作核验映射；不能向只接收 PTY 字节的流硬塞 control frame。

## 4. 休眠、后台与 transport 协调

- 窗口隐藏／失焦不暂停 heartbeat；这是进程内连接 owner 的职责，不依赖 16 ms UI adoption。
- 进程被系统挂起时无法保证实时保活。唤醒后识别 scheduler gap，丢弃过期 probe 并立即重新验证，
  不把休眠跨越的时间算成三次主动探测失败；必要时新握手和 snapshot resync。
- Unix 本身不主动 idle eviction；心跳主要发现半开／处理停滞。不能因一次 Unix Pong 延迟停止 daemon。
- QUIC transport keepalive 可以维持路径，但不能证明应用 receiver、workspace 观察或结果查询正常。
  保留应用层 readiness／观察新鲜度；transport 60 s timeout 可能先于应用三次失约，记录真正起因。
- 心跳正常但 workspace revision 长期不动不一定异常：空闲会话无新 revision 是正常的。
  使用订阅 cursor／已知更新目标判断 stale，不以「多久没 token」判死或重启任务。

## 5. 兼容性和日志

当前 echo 足以验证与已知版本 peer 的最小 nonce round trip，但没有 capability agreement。
先做旧 peer fixtures：确认 opaque payload 兼容、未知帧处理和版本范围；再决定仅限定当前兼容 peer，
还是扩展握手 capability。没有证据支持的 peer 不启用硬性 Pong 强制断线，显示探活能力受限。
不假定 QUIC application framing 已接好，也不在无审查时自行升级 protocol/schema。

- 正常 Ping/Pong 不逐条 INFO；只记录 RTT 分布、miss/admission 计数和诊断采样。
- suspect、lost、recovered 为状态边界；携带 safe link ref、generation、transport、lane、cause、
  elapsed_ms、last_verified_receive_age_ms、miss_count、recovery。正常数据恢复可清除 suspect。
- 不记录 nonce/raw payload；旧 HMAC ref 不跨进程匹配，跨进程 correlation 仍按总体设计审查。
- 连接异常日志只发一次主事件；后台通知合并，不为每个 probe 失败弹 toast。

## 6. 必须通过的实验

1. 静默超过 15 s 才有 probe，当前有效业务响应可推迟 probe；没有按 session 成倍发包。
2. 对端 echo、丢 Pong、错误／重复／旧 generation Pong、全黑洞各有确定性断言。
3. 收到业务事件但 Pong 丢失不误断活链路；state freshness 不被有效 Pong 冒充。
4. client 大请求持续分片、server 大输出、长业务 request 下 control 获得有界机会；超时原因准确。
5. sleep/wake、窗口最小化、手动 offline、删除 profile、重连取消无陈旧 timer 或线程泄漏。
6. A 黑洞而 B/C 正常，只有 A 恢复；8 次／5 min budget、jitter、稳定窗口和全局并发限制可测试。
7. Unix／QUIC／不支持硬探活的旧 peer 行为明确；所有 pending mutation 只核对，不 replay。
