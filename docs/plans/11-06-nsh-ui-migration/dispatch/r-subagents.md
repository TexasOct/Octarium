<!-- wave: 4 -->
# 重构计划：检查器子代理段（C38–C41）

> 状态：**历史**任务底稿。继续执行先读 [当前派发导航](README.md)，重新绑定当前 owner、API、授权与验收；下文不是新的完成声明。

先读 [共同规则](README.md)、[目标层级](hierarchy.md) 与 `dispatch/reports/r-foundation.md`。
i18n block 名：`r-subagents`。

## 可改文件

- `crates/ui-subagents/src/view.rs`、`crates/ui-subagents/src/view/**`、`crates/ui-subagents/README.md`

## 任务

1. `subagents_panel` 只做 InspectorToolbar + InspectorBody（头部分段由外壳提供）：工具行只放真实控件
   （例如刷新；没有"全部／当前对话"这种真实范围切换就不放）。
2. 列表 C38：名称 + 状态（图标 + 文字），当前项选中；层级缩进。
3. 详情 C39–C41：任务名 + "打开 Agent 会话"（仅当已有真实入口）、六行事实（缺失显示"暂无数据"，i18n）、
   步骤状态含读屏文本。
4. 空状态 C11：`style::empty_state("bot", …)`，文案两行。
5. 公开签名不变；新增需求写进报告。

验证：`cargo ck -p octarium-ui-subagents`、clippy、`cargo nextest run -p octarium-ui-subagents --lib`。
