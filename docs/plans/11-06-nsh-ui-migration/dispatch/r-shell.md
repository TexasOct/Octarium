<!-- wave: 4 -->
# 重构计划：客户端外壳（层级骨架、标签模型、断点）

> 状态：**历史**任务底稿。继续执行先读 [当前派发导航](README.md)，重新绑定当前 owner、API、授权与验收；下文不是新的完成声明。

先读 [共同规则](README.md)、[目标层级](hierarchy.md) 与 `dispatch/reports/r-foundation.md`（新配方签名）。
i18n block 名：`r-shell`。

## 可改文件

- `apps/octarium-client/src/nsh/ui/**`（`app.rs`、`state.rs`、`state/**`、`shell.rs`、`shell/**`、
  `sessions.rs`、`sessions/**`）

不改 `controller/**`、`model.rs`、`ipc/**`（第 5 波集成负责）。各 crate 的视图由第 4 波其他 agent 并行改动：
**只调用它们现有的公开函数**，新函数由第 5 波接上。

## 任务

1. **层级**：`app.rs` 组装成 hierarchy §1 的树：Titlebar；Sidebar；WorkspaceCard（6pt padding/gap）
   内含 WorkspaceArea（一个 Pane 卡片）与 Inspector 卡片；设置态保留现有 `settings.panel()` 位置但遵循
   "替换卡片内容"的层级（第 5 波换成 sidebar/page）。卡片用 `modern_card()`。
2. **标签模型**（确切类型见 [constraints.md §3.5](constraints.md)）：删除 `Page` 分页。新增 `ui/shell/pane.rs`：`PaneItem::{Session(SessionKey), File(path),
   Terminal}`、选中项信号；会话标签 = 选中工作区的全部会话（`model.sessions` 顺序），选中走
   `state.select_session`，"+" 走 `state.create_session()`；文件标签由检查器 Files 的打开回调加入，可关闭；
   终端标签由 PaneOptions 菜单加入，可关闭。复用第 1 波 `ui/sessions/tabs.rs` 的逻辑，去掉"打开集合"。
3. **PaneHeader**（38pt，左内边距 pane-inset）：`style::tab()` 标签（会话带 `status_dot`，文件带 `file-text`
   图标，终端带 `terminal` 图标，后两者带 `tab_close()`），"+" 与 "⋯"（真实动作见 hierarchy §4；动作还没有
   API 的写进报告，不放假项）。
4. **PaneBody**：会话 → 现有 `conversation`；文件 → 现有 `editor_panel`；终端 → 现有终端视图（若已接入）。
5. **删除**：`ui/sessions/list.rs` 会话列表 Pane（其空状态与"创建会话"移到会话 PaneBody 的无会话状态）、
   标题栏的会话／编辑器页面按钮、窄窗分页与 Back。
6. **标题栏**：hierarchy §1——面包屑内的 toggle-nav、项目／工作区、设置态标题；右侧仅 toggle-inspector
   （以及多 Pane 时的 switch-pane，本轮单 Pane 不显示）。整行 `window_drag`，保留交通灯内缩。
7. **侧栏**：标题 38pt（`sidebar_heading_text`，含"添加项目"图标）、项目组／工作区行按 C05/C06（选中 hover 底
   + 2pt 强调竖条 + 550、运行状态点仅在模型有运行事实时显示）、底部状态行 + 重连 + 设置。
8. **断点**：`layout.rs` 改用 `breakpoint::*` 与 `dimension::{navigation_width, inspector_width, pane_inset}`：
   ≤1080 检查器变覆盖卡片（`modern_overlay_card`，工作区卡片内右侧）；≤560 侧栏变左侧覆盖层、标题栏 48pt、
   卡片去边框圆角、间隙 0。覆盖层打开时 Esc 关闭（若 NSH 提供按键处理；否则写进报告）。
9. IME 守卫：所有改变选中标签、页面或焦点的动作沿用 `composing`／`file_composing`／`terminal_composing` 禁用。

验证：`cargo ck -p octarium-client`、clippy、`cargo nextest run -p octarium-client --lib` 与
`--test ui_architecture`。其他 agent 并发造成的编译错误照实记录。
