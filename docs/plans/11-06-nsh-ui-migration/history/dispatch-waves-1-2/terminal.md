<!-- wave: 1 -->
# 页面计划：终端页（crate 侧，客户端挂载由主会话完成）

先读 [共同规则](../../dispatch/README.md)。i18n block 名：`terminal`。

## 目标

在 `ui-terminal` 中提供一个可直接挂载的 Modern 终端页视图：页头（终端标题、运行状态、
真实的启动／附着／关闭动作）、终端叶子（已有 AppKit 网格），以及启动中、启动失败、已结束、
未连接等状态。客户端当前**没有挂载**终端；你不改客户端，只把接线需求写清楚。

## 可改文件

- `crates/ui/ui-terminal/src/view.rs` 与 `crates/ui/ui-terminal/src/view/**`（macOS-only；
  可新增如 `view/page.rs`）
- `crates/ui/ui-terminal/README.md`

只读参考：`crates/ui/ui-terminal/src/{controller,controller/**,pty,runtime,settlement}.rs`
（custody 与 PTY seam，不改行为）、客户端适配器 `apps/octarium-client/src/ipc/pty/terminal.rs`
（只读，了解 `PtyOpener` 的来源）。

## 要点

1. 新增公开入口，例如 `pub fn terminal_page(...) -> impl IntoElement`，参数只用本 crate
   或 `octarium-api`／`octarium-domain` 已有类型（例如 `pty::PtyOpener`、工作区 key、i18n copy）。
2. 动作只暴露 controller 已支持的操作；不支持的不放。关闭进程必须是显式动作并有确认
   （守护进程拥有进程：卸载视图只是 detach）。
3. 状态与错误用 i18n（先查 `terminal-*` 已有 key）；空／失败状态用 `style::empty_state`。
4. 不改 `TerminalFactory`／`TerminalRuntime` 宿主 trait（那是单独的开放项）。
5. 报告的集成需求要给出：客户端需要传入什么、在 `Page` 中如何新增一页、焦点／IME 注意事项。

crate：`octarium-ui-terminal`（仅 macOS 编译 `view`）。
