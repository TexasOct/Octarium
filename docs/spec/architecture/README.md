# 架构与进程边界

[规范总览](../README.md) · [Core owners](../../code-index/core/README.md) · [Client/daemon owners](../../code-index/desktop/README.md)

用于确定依赖方向、公共边界、进程协议和具体依赖的组合位置。
当前成员以 [Cargo workspace](../../../Cargo.toml) 和[完整 crate 地图](../../code-index/README.md)为准。

| 契约 | 使用时机 | 状态与阅读边界 |
| --- | --- | --- |
| [Cargo workspace and module ownership](directory-structure.md) | 移动包/模块、公共 facade、资源和测试目标 | 所有权约定；六包等计数和部分表项属于早期拆分，不是完整现行清单 |
| [Pi RPC GUI](pi-rpc-gui-contract.md) | Pi 启动、JSONL/RPC 解码、历史投影、文件与会话边界 | 当前行为参考；具体 typed 操作由[会话契约](../sessions/README.md)细化 |
| [Runtime dependency composition](runtime-dependency-composition-contract.md) | 捕获依赖、异步启动、注入、恢复及失败路径 | 保留已验收历史增量；当前入口为 client/daemon composition 与 ui-app，正文计数不代表新运行 |

## 从规范到实现

- typed API 与 daemon worker：[API](../../../crates/api/README.md) → [Service](../../../crates/service/README.md) → [Daemon](../../../apps/octarium-daemon/README.md)。
- 协议与中立投影：[Pi](../../../crates/pi/README.md) → [Domain](../../../crates/domain/README.md)。
- UI 启动：[Client](../../../apps/octarium-client/README.md) → [ui-app](../../../crates/ui-app/README.md)；具体产品 agent 由 [Daemon](../../../apps/octarium-daemon/README.md) 组合。

详细模块与测试在对应 crate README；跨层顺序见[调用链](../../code-index/flows.md)，
依赖/facade 验证见[验证入口](../../code-index/verification.md)。
