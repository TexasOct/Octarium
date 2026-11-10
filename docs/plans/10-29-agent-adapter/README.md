# Agent 通用流程与适配器抽象

状态：**已实现并通过完整工作区验证；真实 provider 与原生验收独立保留。**
契约以各 crate README 为准，本目录保留当时的需求、设计与记录。

| 文档 | 用途 |
| --- | --- |
| [prd.md](prd.md) | 需求与验收口径 |
| [design.md](design.md) | 中立流程、端口与适配器结构 |
| [implement.md](implement.md) | 实施切片与顺序 |
| [verification.md](verification.md) | 验证记录与开放项 |

Codex 适配的研究笔记（当时依据，不是现行契约）：
[启动与 server 请求](codex-startup-and-server-requests.md)、
[stream 事件模型](codex-stream-event-model.md)、
[tool 完成语义](codex-tool-completion.md)、
[验证](codex-verification.md)、
[hook 观察](hook-observations.md)。
