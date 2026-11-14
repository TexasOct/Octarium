# 架构与复用设计

[迁移入口](../README.md) · [当前状态](../current-status.md) · [有效 UI 契约](../../../spec/ui/README.md)

状态：**提案**。这里收纳目标设计和实施前拆分；不是当前模块注册表，也不表示其中所有移动仍未发生。
实施情况按当前 owner README／源码核对，阶段完成仍按 [implement.md](../implement.md) 判定。

| 文档 | 用途与边界 |
| --- | --- |
| [Client 与 UI crates 所有权](client-ui-ownership-boundary.md) | 2026-11-11 单一 owner、client 装配与 feature crate 边界选择；不逐条认证当前完成度 |
| [目标 UI 架构](ui-architecture.md) | 目标分层、组件嵌套及批次示意图；图中的职责名不是必须存在的 Rust 类型 |
| [行为复用](behavior-reuse.md) | 实施前提取路线与不可退化行为；现行行为契约优先 |
| [组件复用矩阵](component-reuse.md) | C01–C70 的历史 owner／能力映射；当前任务看 [UI 开发清单](../ui-development-backlog.md) |
| [diagrams/](diagrams/) | 上述架构、嵌套、复用和批次的四张配图，与提案一起阅读 |

当前视觉／响应式规则仍保留在根目录 [design.md](../design.md)。
被后续边界设计取代的 [host/startup seam](../history/design-host-trait-and-startup-seam.md) 归入历史，不恢复多 renderer host。
