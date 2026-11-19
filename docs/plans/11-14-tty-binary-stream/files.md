# 文件改动清单

状态：Unix本地已实现；下面先列实际改动，再保留跨平台原始设计manifest。
Windows／remote、性能验收、全链路分配预算尚未交付。工作树已有大量其他改动，
以下只说明本任务涉及的文件，不把同文件中其他任务的改动归入TTY实现。

## 本轮实际改动

### 生产源码与版本

- `crates/protocol/src/lib.rs`、`crates/protocol/src/frame.rs`、`crates/protocol/src/version.rs`：
  codec导出、14–21号frames、protocol/min4/4、ALPN `octarium`。
- 新增 `crates/protocol/src/pty_output.rs`：二进制codec、独立字段与payload限制、redacted grant。
- `crates/wire/src/lib.rs`、`crates/wire/src/pty.rs`、`crates/wire/src/error.rs`、
  `crates/wire/src/lifecycle.rs`：schema/min10/10、attach DTO、metadata、transient outcome/error。
- `crates/transport/src/lib.rs`、`crates/transport/src/session.rs`、
  `crates/transport/src/lanes/unix.rs`；新增 `crates/transport/src/output.rs`：
  已读首帧握手、Unix独立connector、读写/cancel handles、payload上限、合并wake。
- `apps/octarium-daemon/src/main.rs`、`apps/octarium-daemon/src/ipc.rs`、
  `apps/octarium-daemon/src/ipc/connection.rs`、`apps/octarium-daemon/src/ipc/dispatch.rs`、
  `apps/octarium-daemon/src/ipc/ledger.rs`：首帧classifier、原始票据仅交付一次、不可淘汰tombstone。
- 新增 `apps/octarium-daemon/src/ipc/pty_output.rs`：raw output、严格credit、gap、metadata、End。
- `apps/octarium-daemon/src/backend/state.rs`、`apps/octarium-daemon/src/backend/state/removal.rs`；
  新增 `apps/octarium-daemon/src/backend/state/pty_output.rs`：授权、双序列防重、一次性兑换、
  lifecycle撤销、撤销中live pump仍占quota。
- `apps/octarium-daemon/src/backend/host.rs`、`apps/octarium-daemon/src/backend/pty.rs`：
  feature公布、限量replay读取、append/exit wake、退出burst不被单轮读取上限截断。
- `apps/octarium-client/src/ipc/remote.rs`、`apps/octarium-client/src/ipc/remote/reader.rs`、
  `apps/octarium-client/src/ipc/connector.rs`、`apps/octarium-client/src/ipc/backend.rs`、
  `apps/octarium-client/src/ipc/workspace.rs`：显式factory、控制链路写timeout、lease incarnation、
  release/Drop/断线先本地撤销。
- `apps/octarium-client/src/ipc/pty.rs`、`apps/octarium-client/src/ipc/pty/terminal.rs`；
  新增 `apps/octarium-client/src/ipc/pty/output.rs`、
  `apps/octarium-client/src/ipc/pty/output/scopes.rs`：有界inbox、Data合并、ACK mailbox、
  clean EOF保留已验证尾部、旧scope不跟随reacquire复活。
- `crates/ui/ui-terminal/src/pty.rs`、`crates/ui/ui-terminal/src/controller.rs`、
  `crates/ui/ui-terminal/src/controller/runtime.rs`、`crates/ui/ui-terminal/src/controller/wait.rs`：
  try_pull/wake/parsed/split_control、parser与控制writer分离、reply FIFO、sync压力flush与EOF barrier。
- `apps/octarium-daemon/Cargo.toml`、`Cargo.lock`：仅新增daemon测试所需的test-support开发依赖。

### 实际测试与fixture

- 新增 `crates/protocol/src/pty_output/tests.rs`；修改 `crates/protocol/src/frame/tests.rs`。
- `crates/wire/src/pty.rs` 的内联测试覆盖grant redaction、transient拒绝转换与稳定错误码。
- 新增 `apps/octarium-daemon/src/backend/state/pty_output/tests.rs`；
  `apps/octarium-daemon/src/ipc/ledger.rs` 内联测试覆盖非秘密tombstone与失败预留。
- 新增 `apps/octarium-client/src/ipc/pty/output/tests.rs`、
  `apps/octarium-client/src/ipc/pty/output/tests/closed.rs`：真实daemon子进程、credit、gap、
  退出尾部、detach、release/reacquire、控制断线、clean EOF。
- `crates/ui/ui-terminal/src/controller/runtime/tests.rs`；新增
  `crates/ui/ui-terminal/src/controller/runtime/tests/output.rs`：无轮询fake、慢控制writer、
  reply满时sync timeout/credit、gap不伪造消费、EOF回复barrier。
- `crates/ui/ui-terminal/src/view/body/tests.rs`：仅本任务的GatedPty cursor递增修复。
- `apps/octarium-client/src/ipc/remote/tests.rs`、
  `apps/octarium-client/src/ipc/connection/tests.rs`、
  `apps/octarium-client/src/ipc/backend/permissions/tests.rs`、
  `apps/octarium-client/src/ipc/fixtures.rs`、`apps/octarium-client/src/preferences/tests.rs`、
  `crates/quic/src/tests.rs`：新字段／schema fixtures；QUIC测试不增加wire依赖。

### 实际文档

- `crates/protocol/README.md`、`crates/wire/README.md`、`crates/transport/README.md`、
  `crates/quic/README.md`、`crates/ui/ui-terminal/README.md`、
  `apps/octarium-daemon/README.md`、`apps/octarium-client/README.md`。
- `docs/spec/workspace/workspace-dock-snapshot-contract.md`。
- `docs/plans/11-10-quic-direct-remote/contracts.md`、
  `docs/plans/11-10-quic-direct-remote/wire-schema.md`、
  `docs/plans/11-10-quic-direct-remote/reference/protocol-decisions.md`、
  `docs/plans/11-10-quic-direct-remote/architecture.md`、
  `docs/plans/11-10-quic-direct-remote/tasks/01-protocol-contract.md`、
  `docs/plans/11-10-quic-direct-remote/tasks/02-quic-transport.md`：当前版本与binary例外，
  不把remote business link记为完成。
- 本目录六份文档：`docs/plans/11-14-tty-binary-stream/README.md`、
  `docs/plans/11-14-tty-binary-stream/design.md`、
  `docs/plans/11-14-tty-binary-stream/platforms.md`、
  `docs/plans/11-14-tty-binary-stream/files.md`、
  `docs/plans/11-14-tty-binary-stream/implement.md`、
  `docs/plans/11-14-tty-binary-stream/records.md`。
- `docs/plans/README.md`、`docs/plans/current-status.md`、`docs/code-index/README.md`、
  `docs/code-index/flows.md`、`docs/code-index/verification.md`。

## 原始设计manifest与尚未交付范围

以下A–I保留设计时的范围，用于Windows／remote及后续测试补全，**不是已完成清单**。
标记：**M** = 原设计拟修改的现存文件；**N** = 拟新增；**P** = 外部前置；
**F** = 前置交付后才有的未来文件。实际发生的改动只以上面的清单为准。

本轮与原设计的差异：限制常量放在codec而非 `crates/protocol/src/limits.rs`；
wire测试保持内联，未新增 `crates/wire/src/pty/tests.rs`；wake用callback，不导出public Wake；
runtime直接计算progress，没有ParserProgress包装。真实进程测试在client lib，未创建
`apps/octarium-daemon/tests/pty_output.rs` 或 `apps/octarium-daemon/src/ipc/pty_output/tests.rs`。
transport/wait独立新增测试模块尚未创建；daemon业务连接仍是Unix类型。
`apps/octarium-daemon/src/backend/pty/foreground.rs` 不需直接加wake，复用reducer后subscription。
`apps/octarium-client/src/nsh/ui/dock/confirmation/tests.rs` 的旧fake通过兼容默认方法，无需改动。
Windows注册／bootstrap、QUIC business link、原生painter均不在本轮实现内。

如PTY owner迁移、冻结面改变或Windows依赖闭包另有blocker，先更新manifest再开始对应源码。

## A. 协议与 wire：Unix/Windows/remote 共用

| 标记 | 文件 | 改动 |
| --- | --- | --- |
| M | `crates/protocol/src/lib.rs` | 注册并导出 output codec |
| M | `crates/protocol/src/frame.rs` | 新 Output* kinds、方向／长度约束 |
| M | `crates/protocol/src/version.rs` | 经批准后 protocol/min 4/4、ALPN |
| M | `crates/protocol/src/limits.rs` | output payload、bind/prelude/metadata 硬限制 |
| N | `crates/protocol/src/pty_output.rs` | 二进制 body、状态／cursor/generation 校验 |
| N | `crates/protocol/src/pty_output/tests.rs` | 边界、畸形输入、方向、溢出、gap/ACK/End |
| M | `crates/wire/src/lib.rs` | schema/min 10/10；公共导出 |
| M | `crates/wire/src/pty.rs` | `pty.output.attach` DTO／feature、attach_seq、秘密字段保护 |
| N | `crates/wire/src/pty/tests.rs` | attach schema、预算、redacted Debug；从父模块注册 |
| M | `crates/wire/src/lifecycle.rs` | 无秘密 `TransientCompleted` outcome、转换拒绝与内联测试 |
| M | `crates/wire/src/error.rs` | `ResultNotRetained` 稳定错误码、到 API Unsupported 的映射与转换测试 |

不扩展 `crates/protocol/src/operation.rs` 的通用 Outcome；原始成功仍是 Completed，
重放秘密结果使用专用错误和 ledger tombstone。不改 API 的 query/command outcome 模型。

## B. Transport seam 与 Unix adapter

| 标记 | 文件 | 改动 |
| --- | --- | --- |
| M | `crates/transport/src/lib.rs` | output seam 导出、Unix 条件导出 |
| M | `crates/transport/src/lanes.rs` | 平台注册、Unix/Windows lane 导出 |
| N | `crates/transport/src/output.rs` | connector、独立读写／取消／deadline 的小接口 |
| N | `crates/transport/src/output/tests.rs` | 有界内存 fake；取消、超时、拆包和慢 reader |
| M | `crates/transport/src/session.rs` | 接受已读首帧的握手入口，不重新读掉 Hello |
| M | `crates/transport/src/lanes/unix.rs` | 独立输出 connector、payload ceiling、可中断 IO |
| M | `crates/transport/src/lanes/unix/tests.rs` | Unix output 连接、shutdown 唤醒与半帧超时 |
| M | `crates/transport/src/session/tests.rs` | 首帧路由／版本 fixture |

不把现有 `Transport` 默认 `receive_timeout`/`shutdown` 当作强保证；强保证通过新 seam 测试。
MemoryTransport 等现有 request lane 不为新接口被迫重写。

## C. daemon：授权、producer 唤醒和独立 output handler

| 标记 | 文件 | 改动 |
| --- | --- | --- |
| M | `apps/octarium-daemon/src/main.rs` | listener 首帧 classifier、shutdown 取消所有输出 |
| M | `apps/octarium-daemon/src/ipc.rs` | 注册 output handler |
| M | `apps/octarium-daemon/src/ipc/connection.rs` | 去除业务 IO 的 Unix 具体类型限制；origin custody；transient 交付策略 |
| M | `apps/octarium-daemon/src/ipc/dispatch.rs` | attach 路由和 request.outcome 的无秘密完成状态 |
| M | `apps/octarium-daemon/src/ipc/ledger.rs` | transient tombstone、等待者／重复请求、attach专用high-water admission |
| N | `apps/octarium-daemon/src/ipc/pty_output.rs` | bind、bounded pump、credit、metadata、撤销；不进普通 writer |
| N | `apps/octarium-daemon/src/ipc/pty_output/tests.rs` | 乱序／恶意帧、慢消费者、公平、撤销竞态 |
| M | `apps/octarium-daemon/src/backend/state.rs` | grant registry 和租约 incarnation 集成 |
| N | `apps/octarium-daemon/src/backend/state/pty_output.rs` | 签发／兑换／回收的单一 owner |
| N | `apps/octarium-daemon/src/backend/state/pty_output/tests.rs` | expiry、同 ID 重获、release/retire/removal 竞态 |
| M | `apps/octarium-daemon/src/backend/state/removal.rs` | registry removal 先撤销所有 output |
| M | `apps/octarium-daemon/src/backend/host.rs` | 仅实际可服务时公布 output feature |
| M | `apps/octarium-daemon/src/backend/pty.rs` | attach admission、短锁 replay snapshot、append/exit wake |
| M | `apps/octarium-daemon/src/backend/pty/foreground.rs` | 元数据／foreground 变化 wake，平台隔离 |
| N | `apps/octarium-daemon/tests/pty_output.rs` | 真实 daemon 子进程、PTY、慢读／退出尾部／取消 |

connection/dispatch/ledger 现有内联测试随各文件一起改。
不存在 `apps/octarium-daemon/src/ipc/dispatch/pty.rs`，不要给它分配实现任务。
单独进程测试由 Cargo 自动发现，无需为它添加 `[[test]]`；daemon 是 binary 包，不运行 `--lib`。

## D. client：捕获 capability、收包和失效

| 标记 | 文件 | 改动 |
| --- | --- | --- |
| M | `apps/octarium-client/src/ipc/remote.rs` | 显式 output factory、capability、连接关闭关联取消 |
| M | `apps/octarium-client/src/ipc/remote/reader.rs` | 含票据响应的解码／错误日志不回显秘密 |
| M | `apps/octarium-client/src/ipc/connector.rs` | BusinessConnection 捕获实际 endpoint/factory，不猜默认地址 |
| M | `apps/octarium-client/src/ipc/backend.rs` | managed/direct capability 统一传递 |
| M | `apps/octarium-client/src/ipc/workspace.rs` | release/retire/replacement/Drop 先本地 revoke，再排清理 RPC |
| M | `apps/octarium-client/src/ipc/pty.rs` | attach、output observer handle；保留 read 仅供诊断 |
| M | `apps/octarium-client/src/ipc/pty/terminal.rs` | 非阻塞 pull/wake/parsed ACK，input/resize 仍走原控制路径 |
| N | `apps/octarium-client/src/ipc/pty/output.rs` | 有界 inbox、读写任务、ACK 合并、gap/status/cancel |
| N | `apps/octarium-client/src/ipc/pty/output/tests.rs` | 合同 fake、断线／预算／撤销与 ignored 性能比较 |
| M | `apps/octarium-client/src/ipc/remote/tests.rs` | factory 生命周期、secret 响应、schema fixture |
| M | `apps/octarium-client/src/ipc/control/tests.rs` | transient request.outcome 不泄密、不伪造业务结果 |

`OutputConnector` 是连接能力，不赋予 workspace 权限；opener 仍绑定已 acquire 的 lease。

## E. VT runtime：确认真实消费、消除 output polling

| 标记 | 文件 | 改动 |
| --- | --- | --- |
| M | `crates/ui/ui-terminal/src/pty.rs` | 可拆分 output/input owner、非阻塞 pull/wake/parsed ACK、独立取消契约 |
| M | `crates/ui/ui-terminal/src/controller.rs` | re-export Wake，不额外增加根级 facade |
| M | `crates/ui/ui-terminal/src/controller/runtime.rs` | 分离 parser/唯一I/O writer、输入与reply有界FIFO、取消/receipt/drain barrier、ParserProgress与sync压力flush |
| M | `crates/ui/ui-terminal/src/controller/wait.rs` | 公共 Wake、事件等待／deadline，注册后重查 |
| N | `crates/ui/ui-terminal/src/controller/wait/tests.rs` | wake-before-wait、并发注册、deadline、close |
| M | `crates/ui/ui-terminal/src/controller/runtime/tests.rs` | 测试 fake 改新接口；注册 output 测试模块 |
| N | `crates/ui/ui-terminal/src/controller/runtime/tests/output.rs` | 同步更新/credit死锁、容量转移、最坏回放、慢write与reply满、UTF-8/CSI、gap、尾部/Unknown |
| M | `crates/ui/ui-terminal/src/view/body/tests.rs` | GatedPty fake、真实递增 cursor |
| M | `apps/octarium-client/src/nsh/ui/dock/confirmation/tests.rs` | TerminalPty fake 配合新接口 |

本轮不改 native painter、frame/mailbox 或 scrollback；真实 UI 性能仍需测量。

## F. Windows headless daemon／relay 前置与 TTY adapter

本组是使 Windows 场景真实成立的必需工作包，不允许仅用 cfg 隐藏后标为完成。
共享协议与运行时仍只实现一次。

| 标记 | 文件 | 改动 |
| --- | --- | --- |
| M | `crates/bootstrap/src/lib.rs` | 平台 local profile 注册／导出 |
| M | `crates/bootstrap/src/local.rs` | 平台中立 endpoint/profile，Unix helpers 条件化 |
| N | `crates/bootstrap/src/local/windows.rs` | SID/session pipe identity、private root/token ACL |
| N | `crates/bootstrap/src/local/windows/tests.rs` | endpoint 碰撞、不同用户／会话、权限 |
| N | `crates/transport/src/lanes/windows.rs` | Named Pipe accept/connect、framing、读写取消 |
| N | `crates/transport/src/lanes/windows/tests.rs` | ACL、远端拒绝、拆包、半关闭、阻塞取消 |
| M | `apps/octarium-daemon/src/backend/lock.rs` | 单写者 lock facade、平台分发 |
| N | `apps/octarium-daemon/src/backend/lock/windows.rs` | Windows 锁实现与内联测试 |
| M | `apps/octarium-daemon/src/ipc/security.rs` | OS secure random、peer/token facade、非 Unix 权限 |
| N | `apps/octarium-daemon/src/ipc/security/windows.rs` | pipe peer identity/ACL、名称抢占与凭据验证 |
| N | `apps/octarium-daemon/src/backend/pty/windows.rs` | ConPTY spawn/resize/wait/进程树关闭与 drain |
| M | `apps/octarium-daemon/src/backend/pty/wait.rs` | Windows 退出／EOF 顺序；已有非 Unix fallback 需真实验证 |
| M | `apps/octarium-client/src/ipc.rs` | 平台模块与连接注册 |
| M | `apps/octarium-client/src/ipc/discovery.rs` | 明确本地 endpoint 类型、remote-only 不探 Unix socket |
| M | `apps/octarium-client/src/ipc/fixtures.rs` | 非 Unix handshake/profile fixture、schema 同步 |
| N | `apps/octarium-daemon/tests/pty_output_windows.rs` | headless Named Pipe + ConPTY 真实进程测试 |

上表与 B/C/D 中的 lib/lanes/main/connection/connector/backend/remote/foreground **合并修改**，
不要遗漏父模块导出，不重复计算文件。bootstrap local 的既有内联 Unix 测试也需条件化。
Windows 系统依赖版本在实施时通过已安装 package docs 核准，一次性批量改 manifests。

### Windows 产品集成：外部前置 P，不等于 TTY adapter 已完成

以下是当前可定位的 Unix 依赖闭包，交 Windows product owner；“只支持 remote”也不能
无条件加载本地 Unix manager。采用平台隔离还是实现 Windows manager，必须明确选择。

- **P** `crates/daemon-manager/src/lib.rs`
- **P** `crates/daemon-manager/src/local.rs`
- **P** `crates/daemon-manager/src/supervisor.rs`
- **P** `crates/daemon-manager/src/tests.rs`
- **P** `crates/daemon-manager/src/local/tests.rs`
- **P** `crates/daemon-manager/src/supervisor/tests.rs`
- **P** `apps/octarium-client/src/ipc/backend/permissions/tests.rs`
- **P** `apps/octarium-client/src/ipc/backend/recovery/tests.rs`

这些现存文件需审平台注册、进程／socket／flock／pre_exec／权限及测试 fixture；
具体 Windows 新 manager/service 文件由 11-07 的独立 adapter 设计另列，当前无冻结路径，
不伪造清单。整个 client 的 NSH Windows 宿主、packaging、安装和其他 workspace 的 Unix
依赖也由平台 owner 给出闭包与门禁；未完成前本计划最多交付 Windows headless relay。

## G. Remote：在 11-10 基础上追加 output，不重复实现前置

| 标记 | 文件 | 改动 |
| --- | --- | --- |
| M | `crates/quic/src/lib.rs` | output connector/lane 导出 |
| M | `crates/quic/src/identity.rs` | 配置化 stream/connection credit、并发流与控制余量 |
| M | `crates/quic/src/endpoint.rs` | exact connection custody、取消／reset 能力 |
| M | `crates/quic/src/session.rs` | OutputBind 流分类、已认证会话关联 |
| M | `crates/quic/src/stream.rs` | 独立读写、deadline/cancel，不假造 try_clone |
| N | `crates/quic/src/output.rs` | OutputConnector 的 QUIC adapter |
| M | `crates/quic/src/tests.rs` | schema fixture、多终端／bulk 公平、reset/revoke/epoch |
| F | `apps/octarium-client/src/ipc/link.rs` | 11-10 task06 创建后：注入 exact-connection output factory |
| F | `apps/octarium-client/src/ipc/quic.rs` | 11-10 task06 创建后：独立 output stream／关闭关联 |
| F | `apps/octarium-server/src/main.rs` | task05 创建后：注册 output handler，与既有生命周期集成 |
| F | `apps/octarium-server/src/connection.rs` | task05 创建后：stream classifier、principal/session custody |
| F | `apps/octarium-server/src/dispatcher.rs` | task05 创建后：attach operation 与 feature |
| N/F | `apps/octarium-server/src/pty_output.rs` | 本提案新增的远程 handler，调用共享授权/replay owner seam |
| N/F | `apps/octarium-server/tests/pty_output.rs` | 真实 QUIC business+output 的集成测试 |

未来 server handler 不能复制另一套 PTY/grant registry。task05/07 必须先给共享 backend
composition/replay/secrets seam；其抽取路径尚未冻结，是 G 组入口 blocker。
如果其设计改变当前 owner 文件，集成 owner 先修改本表，不能猜一个不存在的 daemon lib。
`apps/octarium-server/src/session.rs` 不是既有 task05 指定文件，不列为现存必改项。

**外部前置 P**（已有完整 manifest，本计划引用而不复制所有非 TTY 文件）：

- [11-10 task05](../11-10-quic-direct-remote/tasks/05-daemon-server.md)：新包
  `apps/octarium-server/Cargo.toml` 及其 config/identity/enrollment/acceptor/request/
  subscription/admin/shutdown 等。当前没有这个 app。
- [11-10 task06](../11-10-quic-direct-remote/tasks/06-client-link.md)：business link 与
  `apps/octarium-client/src/ipc/connection.rs` 的 QUIC 接入／恢复。
- [11-10 task03/04](../11-10-quic-direct-remote/tasks/00-index.md)：身份、enrollment、
  首次 SSH、配对管理。task07 的 task-host 仅在承诺 generation 保活时纳入验收。

## H. Cargo、版本 fixtures 与文档

### 批量 manifests

- **M** `Cargo.toml`：只在 Windows 依赖／新远程包集成时批量更新；本轮未改。
- **M** `Cargo.lock`：本轮已随daemon测试开发依赖更新；后续平台依赖继续批量处理。
- **M** `crates/bootstrap/Cargo.toml`、`crates/transport/Cargo.toml`、
  `apps/octarium-daemon/Cargo.toml`：平台系统调用、secure random 等 target dependencies。
- **F** `apps/octarium-server/Cargo.toml`：由 task05 创建与注册，TTY 只请求所需依赖。

不为普通新模块机械改Cargo.toml；本轮daemon manifest仅添加test-support开发依赖。

### 现存 fixture 必改

共享 schema 下限升到10，以下旧9/旧窗口值需要按实际测试语义更新，不全仓机械替换数字：

- **M** `apps/octarium-client/src/ipc/connection/tests.rs`
- **M** `apps/octarium-client/src/ipc/backend/permissions/tests.rs`
- **M** `apps/octarium-client/src/ipc/fixtures.rs`
- **M** `apps/octarium-client/src/preferences/tests.rs`
- 已在上表列入：`apps/octarium-client/src/ipc/remote/tests.rs`、
  `crates/transport/src/session/tests.rs`、`crates/quic/src/tests.rs`。

protocol codec/handshake 的通用自定义范围测试不必改成当前版本；只修真正的版本假设。

### 实施时同步的契约与 owner 文档

- **M** `docs/plans/11-10-quic-direct-remote/reference/protocol-decisions.md`
- **M** `docs/plans/11-10-quic-direct-remote/contracts.md`
- **M** `docs/plans/11-10-quic-direct-remote/wire-schema.md`
- **M** `docs/plans/11-10-quic-direct-remote/tasks/01-protocol-contract.md`
- **M** `docs/plans/11-10-quic-direct-remote/tasks/02-quic-transport.md`
- **M** `docs/plans/11-10-quic-direct-remote/tasks/05-daemon-server.md`
- **M** `docs/plans/11-10-quic-direct-remote/tasks/06-client-link.md`
- **M** `docs/spec/workspace/workspace-dock-snapshot-contract.md`
- **M** `crates/protocol/README.md`、`crates/wire/README.md`、`crates/transport/README.md`
- **M** `crates/quic/README.md`、`crates/bootstrap/README.md`
- **M** `crates/ui/ui-terminal/README.md`
- **M** `apps/octarium-daemon/README.md`、`apps/octarium-client/README.md`
- **F** `apps/octarium-server/README.md`：task05 创建后同步 output owner/门禁。

冻结文件与当前源码保持同步；Windows／remote相关规范在对应实现前不标为完成。

### 本次文档交付

新增本目录的 `README.md`、`design.md`、`platforms.md`、`files.md`、`implement.md`、`records.md`；
更新 `docs/plans/README.md`、`docs/plans/current-status.md`、`docs/code-index/README.md`、
`docs/code-index/flows.md`、`docs/code-index/verification.md`，区分Unix已实现与跨平台未交付。

## I. 明确不改／不恢复

- 不恢复退休的 `crates/client-daemon-tests`，新测试各归实际 owner。
- 不将未注册的 GPUI terminal examples 当作当前 benchmark，不恢复旧 GPUI 源码。
- 不改 `crates/service/src/terminal_agents.rs` worker：复用 reducer 后 snapshot subscription。
- 不因 feature 字符串存在就修改 `crates/wire/src/catalog.rs`，feature 由实际 host 宣告。
- 不实施通用 operation registry 项目，不全量改 `crates/wire/src/registry.rs`。
- 不顺带改 native painter、scrollback、frame/mailbox，相关优化另走性能证据与清单。
