本任务按用户本次清理和归档请求归档。原状态为 planning，验收未完成。原有需求、规划及未完成条目保留，后续恢复时继续核对。

归档性质：archived_on_request；acceptance_complete=false。归档脚本的 completed 状态只表示行政关闭。

本任务现已按用户“现在开始 Cargo workspace 的任务”的请求恢复执行。上面的归档说明保留为历史记录；当前状态以 task.json 和本次执行基线为准。

## 2026-10-08 再次归档

用户要求先提交全部当前修改（包括 `offline-settings.mjs`），再归档本任务，最后将分支内容 squash 到 `main`。以上归档与恢复说明保留为历史记录。本次归档是用户明确要求的行政关闭，未执行的原生验收仍保留。

### 已交付内容

分支包含 `25e276a` 的六包 Cargo workspace 拆分，以及 `b9afa3fdeecf629d2e64adc26842bc4ab35655b3` 的 Serde 模型、自动生成 key、offline settings helper 和桌面回归修改。本次源码提交覆盖全部 36 个暂存路径，提交树与备份的暂存树完全一致，签名校验通过。

Serde 修改覆盖请求、命令类型、响应、事件、消息、内容块、增量、扩展 UI、历史、后台活动、Dock 数据和主题输出。追加修改包括泛型 settings 解码、编译期 i18n key、主题字段名称生成和协议文件名简化。公共 API 和兼容适配入口保留；外部调用方的进一步简化留到后续阶段。

### 已执行验证

- 最终 workspace 测试：839 passed、0 failed、0 ignored，包含七个非空及两个空 executable。
- Workspace 格式、全目标编译、严格 Clippy 和 diff 检查通过。独立源码审查未发现可达的 P0/P1/P2 问题，独立回执审查为 PASS。
- 276 个 i18n key 及声明顺序与原值一致；127 个主题 key 和全部 16 套配置的完整输出与原值一致。
- 提交前补验：当前 36 项 protocol 测试、workspace 格式检查、offline helper 语法检查及 30 项 Node 测试均通过。
- `Cargo.lock` SHA256 保持为 `79431c221f7e6776aa33b53d97302f14e9a6d34619030ba4f4c555f7aa4a8ed0`；已提交的 offline helper SHA256 保持为 `488f35dd040601da893f3039e56ee6384d891f5e95571d93c49e6f3d322f3595`。

最终验证及独立审查报告保留在本机目录：
`/Users/texas/.pi/agent/sessions/--Users-texas-Workspace-minipi-ui--/subagent-artifacts/outputs/1f18166b-53d4-432a-80e1-d61b5ea8c4ec/serde-final-validation/`。
完整 Cargo 和 parity 回执保留在 `/tmp/minipi-serde-batch-01a11b0e/`。
本次交付快照、已验证的 Git bundle、独立恢复测试和提交前检查日志保留在 `/tmp/minipi-delivery-56juwipy/`。

### 未验证验收及其他任务

AC-W1 的实际原生启动，以及 AC-W6 的 chrome、dock、dialog、editor、session 原生交互仍未验证。原 PRD 的未勾选项保持原样。自动测试不代表真实桌面交互或实际安装 SDK 验收；因此 `meta.closure.acceptance_complete=false`，归档脚本的 `completed` 状态仅表示行政关闭。

父任务 `10-04-workspace-remote-refactor` 及其余五个子任务继续保持 planning。本次归档不激活后续任务，也不取消原有前置条件。没有创建新任务。
