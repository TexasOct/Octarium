# 平台与 remote daemon 接入

状态：Unix本地源码已实现，macOS本机功能回归通过；Linux原生验证及性能验收未完成。
Windows／remote adapter仍为提案，不能由共享codec或Unix测试推断这些平台可用。

## 接入矩阵

| client → daemon | 控制与输入 | TTY output | 本计划完成所需前置 |
| --- | --- | --- | --- |
| macOS/Linux → 同机 Unix daemon | 现有 Unix RPC | 同一地址上的独立 Unix 连接，已实现 | macOS功能通过；Linux原生与性能验收待补 |
| Windows → 同机 Windows daemon | Named Pipe RPC adapter | 独立 Named Pipe instance | Windows bootstrap、安全、锁、ConPTY 和进程生命周期 |
| 任意受支持 client → remote Linux/macOS daemon | 11-10 business QUIC link | 同连接独立可靠双向流 | server/client business、身份授权、租约／epoch 恢复 |
| 任意受支持 client → remote Windows daemon | 同上 | 同上 | remote 前置 + Windows daemon/ConPTY 前置 |
| Windows → remote Unix daemon | 同上 | 同上 | Windows 可运行 client 或明确标注的 headless 协议 fixture；不依赖本地 ConPTY |

“任意 client”以该平台 client 实际构建和原生 UI 验收为准。当前默认 NSH 宿主是 macOS，
`windows_subsystem` 属性不构成 Windows UI 支持。Linux/Windows 的 headless 协议结果
不得转述成完整桌面 client 可用。

## Windows 不是 cfg 一下 Unix 代码

当前存在无条件的 Unix imports/modules：transport、bootstrap、daemon-manager、
client connector/discovery；daemon 的 Unix listener、锁、安全随机数／权限、PTY fd、
信号和 foreground 逻辑也有平台假设。因此分开两项交付：

1. **Windows headless daemon/relay**：先使 foreground daemon、权限、store 单写者、
   Named Pipe 控制与输出、ConPTY 及协议 fixture 真实可用。
2. **Windows 产品集成**：daemon manager/服务安装、自动发现、原生 client 宿主等独立 owner
   完成后，才验收 Windows client。本计划不通过空实现绕过这些前置。

平台隔离使用 `mod unix;` / `mod windows;` 对应真实文件，保留共享类型与业务校验；
不能把 Unix 的 `PathBuf socket` 继续作为所有 endpoint 的唯一表示。
local profile 采用区分 UnixSocket / NamedPipe 的 endpoint，旧 socket helper 仅 Unix 导出。
pipe name、用户／登录会话身份、运行目录与凭据位置在 bootstrap 生成，UI 不自行拼接。

### Named Pipe

- 显式 DACL，按受支持的当前用户／登录会话 SID 授权；拒绝远程 pipe clients。
  默认 security descriptor 可能授予 Everyone/anonymous read，不能使用默认值。
- 校验实际连接主体与控制会话绑定，防名称抢占；server-instance 创建权与 client write 权
  分离。权限模型须评审 Windows 管理员、跨会话和 run-as 的预期行为。
- byte-mode 或 message-mode 的选择封装在 adapter；上层始终只见完整 protocol frame。
  partial reads/writes、长度前缀、连接上限和首帧超时均测试。
- IO 必须可取消。取消／关闭有确定完成期限，不在 UI 或 parser 线程 Join 一个无限阻塞
  的 reader；ConPTY 自身的同步通信 pipe 与网络 Named Pipe adapter 不能混为一谈。
- token 文件、runtime 目录、日志中的秘密也需 Windows ACL，不能用 Unix 0600 假装生效。
  store lock、重复启动和崩溃恢复使用 Windows 对应实现，不删除单写者保证来通过编译。

### ConPTY 与进程生命周期

`portable-pty` 依赖存在，不等于当前调用代码跨平台。需要隔离 raw fd/fcntl、PGID/get sid、
Unix shell、signals；Windows spawn/resize/exit/关闭进程树由真实 adapter 实现。
没有 Windows foreground agent 观测时显式标记 Unknown，不伪造 Unix 采样结果。

ConPTY input/output 由独立通道服务。关闭期间继续 drain 最终输出，避免先停止 output reader
再关 pseudoconsole 导致死锁；进程退出、output EOF、句柄关闭是不同事件。
默认 shell、cwd/env、宽字符路径、非 ASCII 输出、Ctrl+C、resize、强制关闭和 orphan child
均列入平台测试。输出链路传原始 VT bytes，不做 CRLF／字符集的中途改写。

## Remote daemon：接入既有计划，不另造 server

当前 `octarium-quic` 是 endpoint/握手/多流 transport 切片，不是已工作的远程业务系统。
[task 05](../11-10-quic-direct-remote/tasks/05-daemon-server.md) 规划的
`apps/octarium-server/` 以及 [task 06](../11-10-quic-direct-remote/tasks/06-client-link.md)
的 `ipc/link.rs`、`ipc/quic.rs` 当前尚不存在。

- 先冻结协议和 output connector seam，再接入 11-10 的 request/dispatch、授权、
  capability、workspace leases、epoch 与 reconnect。SSH 只用于既定首次初始化，
  不用于长期转发 TTY 数据。
- OutputBind 必须在已认证 business connection 上校验。只通过 SPKI 验证了 server、
  或 TLS 允许无 client cert 的 enrollment connection，不足以执行 PTY 操作。
- QUIC stream receive/send window、connection window 和并发流为可配置有限预算。
  当前默认 bidi streams 为8，不能无依据改为384；应同时测试控制流预留、终端上限、
  文件 bulk 与多个输出流的公平性，以及慢消费者对 connection credit 的影响。
- stream reset 仅取消该 observer；connection close/身份撤销/epoch change 撤销所有关联输出。
  output factory 绑定确切连接，不在背后偷偷重连，更不能把新连接沿用旧票据。
- 50/150 ms RTT、受限带宽、丢包和断线下复测窗口与输入延迟；吞吐目标需考虑 BDP。
  恢复从可重放 cursor 重新 attach，落后显式 gap，Unknown 输入不自动重发。

### 热更新依赖不偷渡

普通 output stream 断线恢复不承诺 daemon 重启后物理进程仍在。
[task 07](../11-10-quic-direct-remote/tasks/07-task-host-hot-update.md) 完成前，
不能宣称跨 generation 保活。它的 task-host→daemon attach/replay 要求有界背压、不静默丢失；
本提案 daemon→client 的1 MiB有损 replay 是另一层。两个 cursor/ACK 语义不得混用，
不能把 client 的解析确认当作 task-host 的持久接管确认。

如 task 07 先搬迁 PTY owner，本清单中的 daemon PTY 生产者修改随真实文件一起迁移，
由集成 owner 更新 manifest；不得在本地 daemon 和 remote server 复制两套 PTY/grant owner。
remote handler 调共享 owner/seam，权限仍在业务端，不放进 transport 或 supervisor。

## 官方参考

仅用于平台机制，不作为本仓库已实现的证据：

- [Named Pipe Security and Access Rights](https://learn.microsoft.com/en-us/windows/win32/ipc/named-pipe-security-and-access-rights)：DACL、默认权限、logon SID、创建实例权。
- [Creating a Pseudoconsole Session](https://learn.microsoft.com/en-us/windows/console/creating-a-pseudoconsole-session)：独立同步 I/O 通道、句柄归属、关闭期间 drain 与死锁风险。
- [ClosePseudoConsole](https://learn.microsoft.com/en-us/windows/console/closepseudoconsole)：关闭和最后输出的生命周期背景。
