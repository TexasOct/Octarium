# 版本与源码研究记录

状态：**历史**。[迁移入口](../README.md) · [当前状态](../current-status.md)

这里保留各日期和版本下的源码调查。它们不是当前 API 文档、执行授权或原生验收；
当前 NSH 版本与框架源码从 [NSH README](../../../../apps/octarium-client/src/nsh/README.md) 核对。

| 记录 | 原始边界 |
| --- | --- |
| [nsh-feasibility.md](nsh-feasibility.md) | 2026-11-06，NSH 0.4.0 的能力、风险与平台资料 |
| [baseline-2026-11-08.md](baseline-2026-11-08.md) | 本机源码／工具链部分基线，不是冻结构建 |
| [behavior-evidence-2026-11-08.md](behavior-evidence-2026-11-08.md) | T01–T10 的 22 项代表性回归种子，不是完整 NSH 覆盖率 |
| [source-registration-2026-11-08.md](source-registration-2026-11-08.md) | 当时的生产组合与 C01–C70 注册核对 |
| [gpui-material-feasibility.md](gpui-material-feasibility.md) | GPUI 材质调查，已删除源码只保留历史路径文字 |
| [gpui-removal-feasibility.md](gpui-removal-feasibility.md) | 2026-11-09 移除 GPUI crate 的调查及实验，不是当前删除授权 |

调查正文保留当时结论。若后续证据推翻旧判断，更新当前状态／有效契约并链接新记录，
不要在旧记录里把“未测”改写成“已通过”。
