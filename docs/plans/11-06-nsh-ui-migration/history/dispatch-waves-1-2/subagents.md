<!-- wave: 1 -->
# 页面计划：子代理（辅助卡片的 Subagents 段与阅读区）

先读 [共同规则](../../dispatch/README.md)。i18n block 名：`subagents`。

## 目标

让 Subagents 段符合 Modern 预览：按层级的运行树、每个运行的状态（图标 + 文字）、
选中后的详情与子代理阅读区、Inspect／Refresh 动作及其反馈。

## 可改文件

- `crates/ui/ui-subagents/src/view.rs` 与 `crates/ui/ui-subagents/src/view/**`（可新增子模块）
- `crates/ui/ui-subagents/README.md`

只读参考：`crates/ui/ui-subagents/src/{reading,evidence,view_model}.rs`（投影 owner，不改行为）、
`crates/ui/ui-message` 的 `message_row`（子代理阅读复用它，不另写行渲染器）。

## 要点

1. 运行行：缩进表示层级；状态用已有 key（`SubagentsQueued`／`Running`／`NeedsAttention`／
   `Complete`／`Failed`／`Partial`／`Paused`／`Stopped`／`Rejected`）配图标
   （如 `loader-circle`、`circle-check`、`circle-x`、`triangle-alert`、`pause`、`square`），
   不只靠颜色。种类用 `SubagentsKind*`。
2. 覆盖与缺失事实保持可见：`SubagentsPartialCoverage`、`SubagentsOmitted`、
   `SubagentsDisconnected`、`SubagentsStale`、`SubagentsHistoryUnavailable`。
3. 空状态用 `style::empty_state` + `SubagentsEmpty`。
4. **不出现** steering 输入：当前不支持 steer，`SubagentsSteer*` key 不要用于可交互控件。
5. `subagents_panel(...)` 与阅读区现有公开签名不变；新增需求写进报告。
6. 详情、Transcript／Output／Raw 切换用分段 `label_action` + selected。

crate：`octarium-ui-subagents`。
