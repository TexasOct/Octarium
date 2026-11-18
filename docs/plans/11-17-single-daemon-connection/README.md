# Client / daemon 通信抽象与 Workspace 会话同步改造

[活动计划](../README.md) · [当前抽象设计](abstraction.md) · [原单连接提案](design.md) · [文件清单](files.md) · [实施与门禁](implement.md) · [调查与证据](records.md)

**状态：承载隔离首批代码已接入，定向回归通过；完整工作区验收受其他工作树改动阻塞。**

2026-11-17：在原单物理连接提案之后，范围调整为业务与程序间内部协议对具体承载无感知。
保留现有 crate 与业务权威，通过小接口隔离 Unix／未来 QUIC／WebSocket；不建设通用 mux 框架。

## 当前目标

```text
业务接口：octarium-api / Backend / Command / Query / Subscription
    ↓
应用通信：wire DTO / 请求关联 / 订阅与 custody / client、daemon IPC adapters
    ↓
原生承载：注入的连接工厂、reader / writer / cancel、Unix / memory / 未来原生 driver
```

`protocol` 是信封、编码和协商工具，`wire` 是业务词汇；crate 数量不等于公共抽象层数。
业务层不拥有 socket、token 路径、native clone 或流控细节，daemon authority 仍做授权裁决。

## 本轮落地

- `BusinessConnector` 注入已认证的业务连接，control 与 Workspace adapter 不再直接拨号。
- 本地 socket／token／进程管理与旧便利构造函数集中在 client `ipc/dial/`。
- 并发 IPC driver 消费显式 `FrameLane` reader／writer／cancel，不要求底层 handle 可 clone。
- Unix PTY connector 也复用同一拆分；`OutputLane` 是 `FrameLane` 的同一类型，旧 clone hook 已移除。
- Unix adapter 自己拆分 native I/O；memory adapter 提供有界队列与真正的阻塞读取取消。
- client、daemon RPC／PTY 路径接入该边界；断连和 setup 失败取消 I/O，但不重放 mutation。
- daemon PTY 接入认证独立于 driver：先校验 Bind／token 并兑换 grant，再传入已授权 lease。
- 纯内存非 cloneable handle、真实 Unix daemon、订阅／PTY 回归和架构守卫已有定向证据。

具体行为、限制和入口见 [当前抽象设计](abstraction.md)；测试命令与阻塞见 [记录](records.md)。
这不表示 QUIC／WebSocket 已完成，也不表示 Workspace／Session 同步正确性任务已全部完成。

## 明确撤回的旧目标

原 [design.md](design.md)、[files.md](files.md) 和 [implement.md](implement.md) 的 G0–G7
保留为当时的提案，不继续作为默认实施顺序：

- 不强制同一 daemon 所有业务只用一个物理 socket；连接管理 owner 不等于固定 socket 数。
- 不强制 Unix PTY 搬到通用虚拟流；当前独立输出 socket 与特有 parser-consumed credit 保留。
- 不引入普适 stream／channel／flow credit、ACK 或公平调度框架来模拟所有原生承载。

未来 QUIC 应利用原生多流；WebSocket 仅在有实际接入需求时实现。同步失效、release/remove、
request identity、精确 custody 等独立正确性问题仍有效，但需要按新的小切片分别实施与验收。
原单连接门禁没有因本轮抽象接入而通过。

## 与现有计划的关系

- [11-15 连接可靠性](../11-15-client-connections/README.md)：保留 captured 管理 authority、身份、
  心跳和 outcome 边界；不再替代其 design §4.3 的非固定单 socket 选择。自动恢复另行验收。
- [11-14 TTY](../11-14-tty-binary-stream/README.md)：保持输出、输入、grant 和 credit 语义。
- [11-10 QUIC](../11-10-quic-direct-remote/README.md)：当前只建立接入 seam，不改 frozen contract，
  不声称已有生产 QUIC business driver。
- [11-14 阅读内存](../11-14-scroll-memory/README.md)：原生分页／失效／RSS 治理独立推进。
- [Workspace／Session／Files](../11-15-workspace-session-files/README.md)：UI 消费 typed 接口，
  不拥有 credential、native carrier 或 mutation replay。
