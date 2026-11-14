<!-- wave: 4 -->
# 重构计划：输入区（C21–C30）

> 状态：**历史**任务底稿。继续执行先读 [当前派发导航](README.md)，重新绑定当前 owner、API、授权与验收；下文不是新的完成声明。

先读 [共同规则](README.md)、[目标层级](hierarchy.md) 与 `dispatch/reports/r-foundation.md`。
i18n block 名：`r-composer`。

## 可改文件

- `crates/ui-sessions/src/composer/view.rs` 与 `composer/view/**`、`crates/ui-sessions/README.md` 的 composer 视图段

**不得修改** `composer/{binding,edits,completion,protocol,port,state,macos}.rs` 与 `controller/**`
（custody 与时序 owner）。

## 任务（对照预览 `.composer-wrap`、`.composer`、`.composer-bottom`、`.queue-list`、`.completion`）

1. ComposerWrap：宽度 ≤ READING、居中，内边距 10×12pt；下方提示行"Enter 发送 · Shift + Enter 换行"
   （i18n；仅当实际键位如此时显示）。
2. Composer：1pt composer-border、`shape::COMPOSER` 圆角、composer-surface 实底；聚焦时边框 focus 色；
   文本区约 66pt；工具行透明无分隔线。
3. 工具行顺序：附件 → 模型选择器 → 思考选择器（brain 图标）→（上下文指示，仅有真实数据时；≤1250 隐藏）→
   停止（仅运行时，`stop_action`）→ 发送（`send_action`，无文本时禁用）。选择器为无填充胶囊、悬停浅底，只显示当前值。
4. 队列 C25：透明行、序号静音、操作悬停才显现；上限约面板高 25%。
5. 补全 C29/C30、选择器面板 C27/C28、权限卡片：只改样式，键盘与禁用条件保持。
6. `view::panel(...)`、`AgentActions` 签名不变。

验证：`cargo ck -p octarium-ui-sessions`、clippy、`cargo nextest run -p octarium-ui-sessions --lib`。
