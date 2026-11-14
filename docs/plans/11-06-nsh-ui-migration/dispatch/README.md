# Modern Wave 3–5 派发导航

状态：**当前**导航；下列 `r-*` 文件是保留的批次任务底稿，不是当前源码／API 已全部匹配的证明。
[迁移入口](../README.md) · [当前状态](../current-status.md) · [开发清单](../ui-development-backlog.md) · [阶段门禁](../implement.md)

## 波次与阅读顺序

| 波次 | 任务底稿 | 负责范围 |
| --- | --- | --- |
| 3 | [r-foundation](r-foundation.md) | Modern tokens、几何、主题和共享控件配方 |
| 4 | [r-shell](r-shell.md) · [r-transcript](r-transcript.md) · [r-composer](r-composer.md) | 应用外壳、阅读区、输入与选择控件 |
| 4 | [r-files](r-files.md) · [r-subagents](r-subagents.md) · [r-settings](r-settings.md) · [r-terminal](r-terminal.md) | 文件、子代理、设置与终端切片 |
| 5 | [r-integration](r-integration.md) | 当前 owner 接线、行为闭环、完整验证与文档同步 |

先看 [hierarchy.md](hierarchy.md) 的批次布局意图与 [constraints.md](constraints.md) 的约束来源，
再对照当前契约和源码更新实际任务。Wave 3／4 有报告不等于 Wave 5 已验收。

## 当前执行边界

1. 当前 framework 以 workspace／lockfile 的 NSH `0.5.0` 为准，API 从
   [NSH README](../../../../apps/octarium-client/src/nsh/README.md) 路由到文档与已锁定源码。
   底稿中的 `0.4.0`、旧 skill、旧模块路径和精确 API 签名均须重新核对，不恢复 GPUI 参考目录。
2. 设计从 [DESIGN.md](../../../../DESIGN.md)、[UI 契约](../../../spec/ui/README.md) 与
   [Modern 规则](../design.md) 进入；功能、资源身份、权限和持久化契约不能为外观让步。
3. 当前范围已超出早期固定窗格：按身份保留的 BSP／tab 拖拽、所有 tab 的默认确认后真实关闭、
   普通源码与 Markdown 预览区分等，以 [开发清单](../ui-development-backlog.md) 和有效契约为准。
   旧任务里的单 Pane、会话不可关闭、固定第一窗格宿主等限制不再覆盖当前要求。
4. 每个任务须重新写明当前基线、owner、可写文件、依赖和验证范围；同一 cwd 只有一个 writer。
   并行写作须隔离工作树／目录和构建输出，不能沿用历史脚本的共享脏工作树假设。
5. 只在获得实际派发授权后启动代理；本目录导航不自动授权批量执行。
   影响 package 的检查与完整 workspace 验证分别按项目指令和根 README 执行。

## 报告与历史

- [报告索引](reports/README.md)：各 `r-*` 的分项记录；范围、命令、平台和失败需分别保留。
- [集成推进记录](reports/r-integration.md)：持续集成的逐轮证据，不是当前状态或发布门禁的另一份权威。
- [Wave 1–2 归档](../history/dispatch-waves-1-2/README.md)：原页面计划、报告和旧 `dispatch.sh`。
  该脚本保留供追溯，不作为当前批次启动入口；没有因移入历史目录而获得重跑授权。

回报至少说明：实际修改范围、验证候选／命令、通过与失败、未执行项及下一位 owner 所需的接口。
当前结论同步 [current-status.md](../current-status.md)，逐项开发状态回写稳定的 `UI-…` 编号。
