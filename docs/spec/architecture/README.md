# 架构与进程边界

[规范总览](../README.md) · [Core owners](../../code-index/core/README.md) · [Client/daemon owners](../../code-index/desktop/README.md)

用于确定依赖方向、公共边界、进程协议和依赖组合位置。
当前成员以 [Cargo workspace](../../../Cargo.toml) 和[完整 crate 地图](../../code-index/README.md)为准。

| 契约 | 使用时机 | 状态 |
| --- | --- | --- |
| [Cargo workspace and module ownership](directory-structure.md) | 移动包/模块、公共 facade、资源和测试目标 | 当前；正文里的包计数属于早期拆分 |
| [Pi RPC GUI](pi-rpc-gui-contract.md) | Pi 启动、JSONL/RPC 解码、历史投影、文件与会话边界 | 当前；typed 操作由[会话契约](../sessions/README.md)细化 |
| [Runtime dependency composition](runtime-dependency-composition-contract.md) | 捕获依赖、异步启动、注入、恢复及失败路径 | 当前；正文计数是历史增量 |

## 从规范到实现

- typed API 与 daemon worker：[API](../../../crates/api/README.md) → [Service](../../../crates/service/README.md) → [Daemon](../../../apps/octarium-daemon/README.md)。
- 协议与中立投影：[Pi](../../../crates/pi/README.md) → [Domain](../../../crates/domain/README.md)。
- UI 启动：[Client](../../../apps/octarium-client/README.md) → [NSH App](../../../apps/octarium-client/src/nsh/README.md)；具体产品 agent 由 [Daemon](../../../apps/octarium-daemon/README.md) 组合。
