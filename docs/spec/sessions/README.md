# 会话与子代理契约

[规范总览](../README.md) · [Conversation owners](../../code-index/conversation/README.md) · [调用链](../../code-index/flows.md)

typed Backend 拥有执行、runtime、历史 worker 和 release；Sessions 保留客户端呈现与草稿，
Subagents 保留观察、浏览和子会话视图。只加载当前任务涉及的操作契约。

| 契约 | 约束的 seam | 状态与边界 |
| --- | --- | --- |
| [Saved opening and retained history](saved-opening-history-contract.md) | dormant discovery/hydration、worker 身份、cursor 错误、准备 guard | 当前契约；opening 与 release 的历史验收分别限定 |
| [First-prompt delivery](first-prompt-delivery-contract.md) | 原始 completion/payload、startup/attach/flush、准确 retirement 等待 | 当前 typed 发送权威；正文保留有界独立凭据 |
| [Retained runtime owner](retained-runtime-owner-contract.md) | 同名 SessionKey 的不同 owner、未 attach close、attached exact release | 当前身份/生命周期契约；完整关闭需结合工作区与 Dock |
| [Composer transitions](session-composer-transitions-contract.md) | Prompt 拒绝合并、accepted payload 清除、queue-to-idle、待导入图片 | 当前 typed 草稿/编辑器权威；历史验证另有范围 |
| [Queue control](queue-control-contract.md) | StopWork/ClearQueue、请求序列、精确文本和 typed queue item | 当前契约；headless 阶段凭据与 production composer 扩展分开阅读 |
| [Extension replies](extension-reply-contract.md) | incarnation/version、专用 delivery、过期 admission、拒绝后保留资格 | 当前 typed 回复与 expiry 权威；editor observation 有独立边界 |
| [Model and thinking](session-settings-contract.md) | effective/recorded/local selection、defaults、SDK discovery、未知结果恢复 | 当前契约；各小节保留自己的 eligibility 与验证范围 |
| [Stream controls](session-stream-controls-contract.md) | 标题、导航、Dock 关闭、保留正文、locale、元数据省略 | 当前呈现契约；虚拟窗口与原生 OS 验证分开 |
| [Subagent observation](subagent-observation-contract.md) | all-run 身份/admission、dormant/child history、浏览器、exact child control | 本地已实现边界；runner、逆境生命周期、native 验收不由源码存在证明 |

当前代码和测试从 [Sessions](../../../crates/ui-sessions/README.md)、
[Subagents](../../../crates/ui-subagents/README.md)、[Backend](../../../crates/backend/README.md)
进入；Pi wire/history 和 shared message/text 分别由其 crate README 导航。
检查命令见[验证入口](../../code-index/verification.md)。

## 历史续接协议

[Legacy continuation](legacy-session-continuation-contract.md)只保存 former controller 协议与原始凭据。
当前续接使用上表的 first prompt、composer、extension reply、retained owner 契约；
旧文档不额外施加自动 absence recovery、周期性 dialog expiry 或 empty-slot-only restore。
本地拆分任务完成状态与各操作的历史检查点见[任务状态](../../plans/current-status.md)。
