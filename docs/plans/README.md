# 规划与任务状态

[文档入口](../README.md) · [规范](../spec/README.md) · [代码索引](../code-index/README.md) · [归档索引](../../.archive/README.md)

本目录只放**活动计划**：尚未验收、仍在实施或待评审的设计。
已验收或已归档的任务整目录移入 [`.archive/`](../../.archive/README.md)，
验收状态以各归档记录为准，本页不复述。

| 计划 | 状态 | 入口 |
| --- | --- | --- |
| NSH 界面迁移与 Modern 响应式设计 | 实施中：NSH 已接管默认 `octarium-ui` 入口；完整会话、移动端与原生验收未通过 | [README](11-06-nsh-ui-migration/README.md) · [门禁](11-06-nsh-ui-migration/implement.md) · [记录](11-06-nsh-ui-migration/records.md) |
| QUIC 直连、首次 SSH 初始化与配对管理 | 设计提案：schema 窗口与 QUIC 内部多流已实现；业务、首次初始化、配对管理未实施 | [README](11-10-quic-direct-remote/README.md) · [契约](11-10-quic-direct-remote/contracts.md) · [任务](11-10-quic-direct-remote/tasks/00-index.md) |
| 统一本机／远程 daemon 管理 | 设计待评审，未实施 | [design](11-07-unified-daemon-management/design.md) |
| Agent 通用流程与适配器抽象 | 已实现并通过工作区验证；真实 provider／原生验收独立保留 | [README](10-29-agent-adapter/README.md) · [PRD](10-29-agent-adapter/prd.md) · [验证](10-29-agent-adapter/verification.md) |
| ACP 输入区功能就绪 | 设计提案，未实施、未验收 | [README](11-02-acp-composer-readiness/README.md) · [设计](11-02-acp-composer-readiness/design.md) |

本地后端已验收，远程处于接口冻结／实施准备阶段，见 [当前任务状态](current-status.md)。

## 约定

- 新计划建 `<MM-DD>-<topic>/`，至少含写明状态的 `README.md` 和 `prd.md` 或 `design.md`；
  交付证据放 `records.md`，阶段门禁只以 `implement.md` 为准。
- 计划正文保留当时的路径、命令和测试计数，不改写成当前结果；续做时以当前源码为准。
- 任务完成或按用户要求归档时整目录移入 `.archive/`，在[归档索引](../../.archive/README.md)加一行，
  并从本页删除。
