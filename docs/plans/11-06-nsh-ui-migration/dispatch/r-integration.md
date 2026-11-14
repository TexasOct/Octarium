<!-- wave: 5 -->
# 重构计划：接线、清理与完整验证（单独运行）

> 状态：**历史**任务底稿。继续执行先读 [当前派发导航](README.md)，重新绑定当前 owner、API、授权与验收；下文不是新的完成声明。

先读 [共同规则](README.md)、[目标层级](hierarchy.md) 与所有 `dispatch/reports/r-*.md`。
i18n block 名：`r-integration`。第 3、4 波全部结束后运行。

## 可改文件

- `apps/octarium-client/**`；为修复编译错误可改第 4 波各计划拥有的文件（只修错误，不重做设计）
- `docs/plans/11-06-nsh-ui-migration/history/records.md`、`crates/*/README.md`、`apps/octarium-client/src/nsh/README.md`、
  `docs/code-index/**` 中受影响的条目

## 任务

1. 接上第 4 波新 API：设置态挂 `SettingsPanel::{sidebar, page, title}`（替换 `panel()`）；文件标签挂
   `editor_body` 与标签标题；检查器 Files 的 `open` 回调改为"打开文件标签"；终端标签挂 `terminal_body`，
   PaneOptions 接 `TerminalActions`；标题栏主题按钮接 `toggle_dark`（若提供）。
2. 需要的 controller／model 变化（例如终端 opener、标签所需的会话运行事实）在 `controller/**`、`model.rs` 中完成。
3. 删除不再使用的旧入口（`SettingsPanel::panel`、`terminal_page` 页头、`editor_panel` 的页头部分、`Page`
   残留、旧会话列表）及其 i18n key；按 AGENTS.md，模块名等于文件名。
4. 对照 hierarchy.md 逐条自查层级、几何、断点；不能达成的写进报告。
5. 完整验证：按根 `README.md` 跑 check、clippy、fmt、nextest、`python3 scripts/test_client_daemon.py`、
   `cargo nextest run -p octarium-client --test ui_architecture`、`cargo nextest run -p octarium-i18n --lib`。
6. 文档：records.md 追加本次重构一节；更新受影响的 crate README 与 NSH README。

报告 `dispatch/reports/r-integration.md`：完成项、仍开放项、完整验证结果、原生窗口检查清单
（深浅色 × 1600／1200／1000／700／500pt 宽度、设置态、覆盖层、IME）。
