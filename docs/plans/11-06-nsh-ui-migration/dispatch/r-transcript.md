<!-- wave: 4 -->
# 重构计划：会话阅读区（C14–C20）

> 状态：**历史**任务底稿。继续执行先读 [当前派发导航](README.md)，重新绑定当前 owner、API、授权与验收；下文不是新的完成声明。

先读 [共同规则](README.md)、[目标层级](hierarchy.md) 与 `dispatch/reports/r-foundation.md`。
i18n block 名：`r-transcript`。

## 可改文件

- `crates/ui-message/src/view.rs`、`crates/ui-message/src/view/**`、`crates/ui-message/README.md`

`apps/octarium-client/src/nsh/ui/sessions/conversation.rs` 归 r-shell；投影模块只读。

## 任务（对照预览 `.transcript`、`.messages`、`.user-message`、`.activity`、`.tool-row`、`.working`、`.code-output`）

1. Messages：宽度 ≤ `dimension::READING`、居中、顶 22pt、左右 pane-inset；正文 15pt／1.85。
2. 用户消息 C15：右对齐，最大 84%，CARD 圆角，message-surface 底 + 1pt message-border 内嵌线。
3. 助手正文：无卡片；h2 带 3pt 强调竖标；行内代码 inset 小胶囊；链接强调色下划线；引用左 2pt 强调线
   （能经 `ui-text` 配置的就配置；做不到的写进报告）。
4. 活动折叠组 C17：透明收起行，左侧 15pt 图标列三态（收起 `list`、悬停 `chevron-right`、展开 `chevron-down`），
   计数右对齐；行悬停 6pt 圆角 hover 底。
5. 工具行 C18：31pt 行、命令等宽、耗时右对齐、悬停 7pt 圆角浅底；代码块 8pt 圆角、1pt soft-line 边。
6. 工作状态 C19：只在模型有运行事实时显示；细边胶囊里 spinner + 真实耗时（没有耗时就不显示时间）。
7. 唯一行渲染器仍是 `message_row`，`RowStyle::{Session, Child}` 都要保持；公开签名不变。

验证：`cargo ck -p octarium-ui-message`、clippy、`cargo nextest run -p octarium-ui-message --lib`。
