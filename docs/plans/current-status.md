# 当前任务状态

[规划索引](README.md) · [规范](../spec/README.md) · [代码索引](../code-index/README.md) · [归档](../../.archive/README.md)

本页只写**当前**结论。逐轮检查点、失败计数和归档经过见各任务记录与
[归档索引](../../.archive/README.md)，不在本页复述。

## NSH 前端

NSH 已接管默认入口，完整任务闭环与原生／多端验收仍开放。
实际推进、最近验证边界和下一步见 [NSH 当前状态](11-06-nsh-ui-migration/current-status.md)；
页面派生关系、稳定任务编号、owner 与验收项见
[UI 开发清单](11-06-nsh-ui-migration/ui-development-backlog.md)，阶段门禁仍以
[实施计划](11-06-nsh-ui-migration/implement.md)为准，不在本页复制完成度。
代码文件的语法高亮属于常规源码视图；仅 Markdown 等具有独立渲染结果的文档提供
源码／预览切换，见[文件呈现契约](../spec/ui/file-presentation-contract.md)。
Markdown 专属切换已有实现；普通源码高亮和原生输入连续性仍需按当前 owner 与实际验收核对。

## 后端当前完成到哪里

**本地后端 B1–B5 已由用户验收，「后端服务与 UI 能力拆分」已完成。
远程后端处于接口冻结阶段：代码可按冻结面推进，业务实现尚未落地。**
本地验收不等于远程总规划、原生 OS 或 provider 验收。

| 范围 | 状态 | 保持什么 |
| --- | --- | --- |
| B1 无界面服务能力 | 已验收 | 独立 API 与 `LocalBackend`；回归保留 |
| B2 后端生命周期独立于面板 | 已验收 | 切换工作区、后台任务、显式关闭不得回退 |
| B3 工作区保留、切换与关闭 | 已验收 | 新宿主接入仍需验证这些行为 |
| B4 存储迁移与持久化 | 已验收 | 原始数据、失败写入和重复启动约束 |
| B5 UI 能力包与后端解耦 | 已验收 | 正常依赖闭包不引入具体后端；检索范围见 owner README |
| 共享测试支撑库 | 随 B5 验收 | 历史失败不改写，关闭依据见验收记录 |

验收依据：[PRD AC-B1–AC-B5](../../.archive/10-04-extract-backend-capabilities/prd.md#acceptance-criteria)。

`crates/backend` 已删除。后端能力现分属
[service](../../crates/service/README.md)（状态机、admission、worker）、
[host](../../crates/host/README.md)（组合、workspace 租约）、
[store](../../crates/store/README.md)（持久化）、
[sessions](../../crates/sessions/README.md)（retained 资源）、
[agents](../../crates/agents/README.md)（代理目录）、
[telemetry](../../crates/telemetry/README.md)（事件规格）；
守护进程以 host + service 组合本地后端。

## 远程

| 范围 | 状态 |
| --- | --- |
| 协议 envelope、codec、握手、schema 窗口、limits、operation／outcome | 已实现（`PROTOCOL_VERSION=3`） |
| `octarium-quic` 内部切片（endpoint、SPKI pin、可选 mTLS、CSR、TLS exporter、多流、loopback） | 已实现 |
| `octarium-bootstrap` local／remote profile | 已实现 |
| 客户端 `RemoteBackend` 与操作适配 | 当前工作树已有 |
| 业务 dispatch、bulk、server／client 应用、远程 enrollment、首次 SSH、配对管理、恢复 | 未实现 |

冻结面见 [contracts.md](11-10-quic-direct-remote/contracts.md)、
[协议契约](11-10-quic-direct-remote/tasks/01-protocol-contract.md) 和
[任务拆分](11-10-quic-direct-remote/tasks/00-index.md)。
本机 Pi JSONL 子进程 RPC 不构成远程后端。

## TTY 输出性能与跨平台接入

[TTY 二进制输出流](11-14-tty-binary-stream/README.md)的Unix本地实现已替换生产PTY输出路径：
独立二进制连接、有界inbox、按VT实际消费确认credit，input/resize仍走控制RPC。
macOS本机真实daemon测试和工作区测试通过；Linux原生验证、性能验收尚未完成。
Windows Named Pipe和remote QUIC adapter尚未实现；平台宿主与远程业务接入仍有独立前置。
改动范围见[文件清单](11-14-tty-binary-stream/files.md)，分平台完成条件只以
[门禁](11-14-tty-binary-stream/implement.md)为准；目前不宣称已修复刷屏导致的整个 client 卡顿。

## 历史检查点

B5 在本轮验收前经历多次失败与复验。原始计数、失败分组和执行顺序记录在
`.archive/10-04-extract-backend-capabilities/research/`，该目录按用户要求未纳入归档与提交；
本页不再转抄，也不再作为当前结论依据。其他任务（10-12、10-15、10-17、内存优化、
统一日志、终端 Agent、测试简化、subagent stream）的归档状态见
[归档索引](../../.archive/README.md)。
