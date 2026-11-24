# 规划与任务状态

[文档入口](../README.md) · [规范](../spec/README.md) · [代码索引](../code-index/README.md) · [归档索引](../../.archive/README.md)

本目录只放**活动计划**：尚未验收、仍在实施或待评审的设计。
已验收或已归档的任务整目录移入 [`.archive/`](../../.archive/README.md)，
验收状态以各归档记录为准，本页不复述。

| 计划 | 状态 | 入口 |
| --- | --- | --- |
| Git 仓库引导与工作树入口 | P0/P1 已实施（schema 28）；工作树与 remote 卡片未实施，未做原生验收 | [计划](11-24-git-repository-onboarding/README.md) · [设计](11-24-git-repository-onboarding/design.md) · [实施与门禁](11-24-git-repository-onboarding/implement.md) · [证据](11-24-git-repository-onboarding/records.md) |
| Session 阅读位置与 Workspace 切换 | 侧栏、阅读位置、深历史恢复与非阻塞布局已接入；待完整入口及原生验收 | [行为契约、实现路径与验收](session-window-viewport/README.md) |
| Client Store、Workspace 控制与按需订阅 | 提案，待评审；双端成对切换，不保留旧路径，未实施 | [计划](11-21-client-workspace-subscriptions/README.md) · [设计](11-21-client-workspace-subscriptions/design.md) · [迁移与验收](11-21-client-workspace-subscriptions/implement.md) |
| 会话历史窗口与消息流增量 | 实施中，未整体验收；H1/H2 已修复游标恢复与跳页，B5 已通过定向回归，P2 `StreamDelta` 追加路径已在 schema 27 默认启用（原生验收待补），均待最终验收；H3 不在本轮范围内 | [计划](11-19-session-history-stream/README.md) · [设计](11-19-session-history-stream/design.md) · [实施与门禁](11-19-session-history-stream/implement.md) · [证据](11-19-session-history-stream/records.md) |
| Client / daemon 通信抽象与 Workspace 会话同步 | 承载隔离首批已实现、定向回归通过；不再强制单 socket／通用 mux，完整验收受其他工作树改动阻塞 | [计划](11-17-single-daemon-connection/README.md) · [分层设计](11-17-single-daemon-connection/design.md) · [文件清单](11-17-single-daemon-connection/files.md) · [门禁](11-17-single-daemon-connection/implement.md) · [证据](11-17-single-daemon-connection/records.md) |
| Client 连接可靠性、多 daemon 与诊断日志 | 诊断／心跳部分实现；多 daemon 注册流程已实现，远程连接／多节点 UI／后台同步待实施；原现场根因未证实 | [计划](11-15-client-connections/README.md) · [分析／设计](11-15-client-connections/design.md) · [实施与门禁](11-15-client-connections/implement.md) · [证据](11-15-client-connections/records.md) |
| Workspace、Session Tab 与 Files 改造 | 产品规则已确认；实施计划待评审，业务代码未实施 | [计划](11-15-workspace-session-files/README.md) · [设计](11-15-workspace-session-files/design.md) · [实施与门禁](11-15-workspace-session-files/implement.md) · [记录](11-15-workspace-session-files/records.md) |
| NSH 界面迁移与 Modern 响应式设计 | 实施中：NSH 已接管默认入口；Wave 5、原生与分平台验收仍开放 | [README](11-06-nsh-ui-migration/README.md) · [当前状态](11-06-nsh-ui-migration/current-status.md) · [页面／交互任务](11-06-nsh-ui-migration/ui-development-backlog.md) · [门禁](11-06-nsh-ui-migration/implement.md) · [历史](11-06-nsh-ui-migration/history/README.md) |
| QUIC 直连、首次 SSH 初始化与配对管理 | 设计提案：schema 窗口与 QUIC 内部多流已实现；业务、首次初始化、配对管理未实施 | [README](11-10-quic-direct-remote/README.md) · [契约](11-10-quic-direct-remote/contracts.md) · [任务](11-10-quic-direct-remote/tasks/00-index.md) |
| TTY 二进制输出流与跨平台接入 | Unix本地已实现并通过功能回归；性能待验收，Windows／remote未实现 | [README](11-14-tty-binary-stream/README.md) · [设计](11-14-tty-binary-stream/design.md) · [文件清单](11-14-tty-binary-stream/files.md) · [门禁](11-14-tty-binary-stream/implement.md) |
| 滚动与阅读资源内存优化 | P0 双宿主诊断、P1 共享行／文本准备／窄模型、composer 窄借用、terminal 保守绘制复用及首批 4 类共享资源适配已实现；原生 A/B、根 locale context 与通用窗口未完成 | [README](11-14-scroll-memory/README.md) · [共享资源](11-14-scroll-memory/shared-resources.md) · [分析／设计](11-14-scroll-memory/design.md) · [采样证据](11-14-scroll-memory/records.md) · [文件清单](11-14-scroll-memory/files.md) · [验收](11-14-scroll-memory/implement.md) |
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
