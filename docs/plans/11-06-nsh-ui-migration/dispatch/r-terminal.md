<!-- wave: 4 -->
# 重构计划：终端标签内容

> 状态：**历史**任务底稿。继续执行先读 [当前派发导航](README.md)，重新绑定当前 owner、API、授权与验收；下文不是新的完成声明。

先读 [共同规则](README.md)、[目标层级](hierarchy.md) 与 `dispatch/reports/r-foundation.md`。
i18n block 名：`r-terminal`。

## 可改文件

- `crates/ui-terminal/src/view.rs`、`crates/ui-terminal/src/view/**`、`crates/ui-terminal/README.md`

controller、pty、runtime、settlement 只读。

## 任务

1. 新增 `pub fn terminal_body(...)`：不含页头（标签在 PaneHeader），只有终端叶子与其状态
   （启动中、失败、已结束、未连接用 `style::empty_state` 或安静状态行）。保留第 1 波的 `terminal_page` 不动。
2. 新增 `pub struct TerminalActions`（或等价）：launch／attach／close 的可用性 `Memo<bool>` 与执行入口，
   供外壳的 PaneOptions 菜单与终端标签的关闭按钮使用。关闭进程须保留显式确认；关闭标签只 detach。
3. 新增 `terminal_tab_state` 给标签显示状态。三项的确切签名见 [constraints.md §3.4](constraints.md)。

验证：`cargo ck -p octarium-ui-terminal`、clippy、`cargo nextest run -p octarium-ui-terminal --lib`。
