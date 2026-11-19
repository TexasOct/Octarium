# 会话与子代理契约

[规范总览](../README.md) · [Conversation owners](../../code-index/conversation/README.md) · [调用链](../../code-index/flows.md)

typed Backend 拥有执行、runtime、历史 worker 和 release；Sessions 保留客户端呈现与草稿，
Subagents 保留观察、浏览和子会话视图。只加载当前任务涉及的操作契约。

| 契约 | 约束的 seam | 状态 |
| --- | --- | --- |
| [Saved opening and retained history](saved-opening-history-contract.md) | dormant discovery/hydration、worker 身份、cursor 错误、准备 guard | 当前 |
| [First-prompt delivery](first-prompt-delivery-contract.md) | 原始 completion/payload、startup/attach/flush、准确 retirement 等待 | 当前 |
| [Retained runtime owner](retained-runtime-owner-contract.md) | 同名 SessionKey 的不同 owner、未 attach close、attached exact release | 当前 |
| [Composer transitions](session-composer-transitions-contract.md) | Prompt 拒绝合并、accepted payload 清除、queue-to-idle、待导入图片 | 当前 |
| [Queue control](queue-control-contract.md) | StopWork/ClearQueue、请求序列、精确文本和 typed queue item | 当前 |
| [Extension replies](extension-reply-contract.md) | incarnation/version、专用 delivery、过期 admission、拒绝后保留资格 | 当前 |
| [Model and thinking](session-settings-contract.md) | effective/recorded/local selection、defaults、SDK discovery、未知结果恢复 | 当前 |
| [Stream controls](session-stream-controls-contract.md) | 标题、导航、Dock 关闭、保留正文、locale、元数据省略 | 当前 |
| [Subagent observation](subagent-observation-contract.md) | all-run 身份/admission、dormant/child history、浏览器、exact child control | 当前；runner 与 native 验收另计 |
| [Legacy continuation](legacy-session-continuation-contract.md) | former controller 协议与原始凭据 | 历史；已被上表取代 |

代码和测试从 [Sessions](../../../crates/ui/ui-sessions/README.md)、
[Subagents](../../../crates/ui/ui-subagents/README.md) 进入；Pi wire/history 由
[Pi](../../../crates/pi/README.md) 导航。检查命令见[验证入口](../../code-index/verification.md)。
