# 当前通信抽象与首批实现

[计划](README.md) · [实施记录](records.md) · [原门禁](implement.md)

**状态：2026-11-17 首批承载隔离已实现；不是远程协议或单物理连接验收。**

## 三层责任

| 逻辑层 | 当前入口 | 不负责 |
| --- | --- | --- |
| 业务接口 | `octarium-api`、Backend、Command、Query、Snapshot／Subscription、typed custody | socket、token 文件、帧头、native stream／clone |
| 应用通信 | `octarium-wire`、`octarium-protocol` 工具、client／daemon IPC adapters | native 拨号与进程启动；在 adapter 内重建业务 authority |
| 原生承载 | `octarium-transport`、client `ipc/dial/`、daemon native accept composition | Workspace／Session 裁决、request replay、通用逻辑流框架 |

`protocol`、`transport`、`wire` 保留独立 crate。这里减少的是调用方必须理解的机制，
不是为了层数移动业务 DTO，或把每个模块都建设成新公共框架。

## 业务 adapter 的依赖

`apps/octarium-client/src/ipc/connect.rs` 定义：

```rust
pub struct BusinessConnection {
    pub client: Arc<RemoteClient>,
    pub bootstrap: WireBootstrap,
}

pub trait BusinessConnector: Send + Sync {
    fn connect(&self) -> Result<BusinessConnection, RemoteError>;
}
```

`ClientControl::connect_with_connector`、`RemoteWorkspace::open_with_connector` 与
`RemoteWorkspace::open_key_with_connector` 接收捕获好的工厂。replacement 使用同一工厂，
仍验证 backend／Workspace identity；旧连接继续保有自己的原始 receipt／grant custody，
不能把未知结果或授权静默搬到新连接。

旧 `connect_socket`／`connect_profile`／`open`／`open_key` 仍可使用，但其实现位于
`ipc/dial/local.rs`。`ipc/dial/connector.rs` 处理 Unix 拨号、token lookup、输出 connector 和
captured daemon-manager authority；子进程生命周期位于 `ipc/dial/daemon.rs`。
业务 adapter 不再保存 socket endpoint 或据此猜测输出承载。

## 并发 I/O 的依赖

`crates/transport/src/lane.rs` 定义一个已建立的 framed lane：

```rust
pub struct FrameLane {
    pub reader: Box<dyn Transport>,
    pub writer: Box<dyn Transport>,
    pub cancel: Box<dyn Transport>,
}
```

这是一个 lane 的所有权约定，不是新 wire protocol，也不是多流调度器。

- reader／writer 独立交给现有读写任务；`Transport` 已移除 clone hook，driver 不拆 native handles。
- cancel 必须真实唤醒两向 I/O，且不能等待 writer 的锁。
- native adapter 必须提供有界写入；默认 trait 的空 shutdown／timeout hook 不构成保证。
- 可直接通过 `RemoteClient::connect_lane` 注入独立、不可 clone 的 handles；
  `DuplexTransport::into_lane` 只是 Unix／memory 的 native convenience。
- Unix 拆分只把已有 partial read buffer 留给 reader，writer／cancel 使用新 native handles。
- memory 使用有界队列、Condvar 与关闭状态；显式 shutdown 丢弃待收队列并唤醒等待者，
  普通最后 peer drop 则允许已交付队列先被读完。任意单个 handle drop 不提前关闭整个 endpoint。

client stale-epoch refusal、bootstrap／reader setup 失败与断连走独立取消。
daemon native entry 构造 handles，应用 read/route 与 PTY pump 不再依赖 `UnixTransport`。
部分写出后的错误仍终止原 lane，绝不重发 mutation；释放观察不停止已接受业务执行。

### daemon PTY 接入与 driver

`ipc/output_admission.rs` 是具体的本地接入模块：解析 Bind、校验 credential，
再交给 `OutputRegistry` 兑换一次性 grant。错误 credential 不消耗 grant；拒绝响应
发送失败也取消 lane，并保留原始发送错误。

`ipc/pty_output.rs::serve` 只接收 `FrameLane`、已授权的 `Arc<OutputLease>` 与
daemon state。它不再接收首帧、token 或接入策略，也不兑换 grant；只保留输出、
credit、input、metadata 与关闭处理。运行期撤权及 input admission 仍由原 authority
裁决，没有将权限判断下放给客户端或取消安全校验。

## 原生能力与尚未实现的部分

- Unix 保留业务 socket 与独立 PTY socket，不为减少 socket 数引入虚拟流。
- 现有 PTY parser-consumed credit、Gap、End、metadata 和 input receipt 不泛化成普通 RPC ACK。
- `OutputConnector` 仍是独立注入 seam，但 `OutputLane` 已统一为 `FrameLane` 的同一类型。
  Unix PTY connector 同样使用 `into_lane`，Bind 写入失败独立取消且不重试 grant；
  Ready 失败清理继续由 PTY driver 管理。独立 socket 和二进制输出协议不变。
- QUIC 原生多流接入需要后续实现 adapter；不能只因实现了 frame trait 就声称接入完成。
- WebSocket driver 尚未实现；不为假想需求增加 capability、流层级和状态机。
- 握手 Ready 的完整截止时间、同步 release/remove 与 history invalidation、连接共享所需
  request identity／binding 等不因本轮隔离而自动完成。

当前 protocol 5／minimum 5、wire 16／minimum 16；本轮没有修改版本、operation 或业务 DTO。

## 验证边界

纯内存工厂测试覆盖 control、registry、Workspace acquire、Windowed subscription、resnapshot、
replacement、旧观察释放与 control 新连接，不允许 native handle clone。
Unix／memory 测试覆盖 partial input、取消、peer drop 和背压。真实 daemon 回归覆盖
Workspace／RPC、PTY 恢复、credit、input、EOF／release 和 Gap。

架构守卫拒绝 client 业务 adapter 与 daemon 应用 driver 构造 native carrier。
完整工作区检查仍需独立通过；当前运行结果与其他工作树改动的阻塞逐项记录在
[records.md](records.md)，不能把定向通过写成整体应用已验收。
