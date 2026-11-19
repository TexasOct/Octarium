<!-- wave: 2 -->
# 集成计划（第 2 波，单独运行）

先读 [共同规则](../../dispatch/README.md)。i18n block 名：`integration`。只有在第 1 波全部结束后运行
（`dispatch.sh status` 中第 1 波页面都不是 running）。

## 目标

把第 1 波各页面接入客户端，并让整个工作区通过验证。

## 可改文件

- `apps/octarium-client/src/**`（包括 `ui/app.rs`、`ui/shell/layout.rs`、`ui/state.rs`、
  `controller/connection.rs`、`model.rs`、`ipc/**`）
- 为修复第 1 波遗留的编译错误，可以改第 1 波各计划拥有的文件，但只修错误，不重做设计
- `docs/plans/11-06-nsh-ui-migration/records.md`（追加一节，按已有格式）

## 第 1 波遗留的已知错误（先修，再接线）

第 1 波各页互相阻塞了编译，多数页面没有拿到通过的测试结果。按依赖顺序先修：

1. `crates/ui/ui-message/src/view.rs:48`：对 `Rc<RefCell<I18n>>` 用了 `==`（未实现 `PartialEq`）。
   比较改用 `Rc::ptr_eq`，或信号改为 `SignalEquals::Never`／不比较。它阻塞所有依赖 `ui-message` 的 crate。
2. `crates/ui/ui-subagents/src/view/{details.rs:124, panel.rs:~352, ~391, ~620}`：`Fn` 闭包里 move 了捕获值、
   部分移动后再用、同样的 `Rc<RefCell<I18n>>` 比较。
3. `crates/ui/ui-files/src/view/git/tests.rs` 与 `git/tests/authority.rs`：`ServiceId::new` 不存在（查
   `octarium-api` 的真实构造方式或测试辅助），`Arc` 内 `String` 被 move。
4. `crates/ui/ui-settings` 测试：`button` 未导入、`EventKind::Change`／`EventPayload::Text` 用法与真实 API
   不符；`view.rs` 里未用的 `Copy` 别名与 `tr`。settings 另造了 `SettingsText` 文案枚举：按 README §3
   改回 `MessageId`（需要时为 `ui-settings` 加 `octarium-i18n` 依赖与守卫允许项）。
5. `cargo nextest run -p octarium-i18n --lib --no-fail-fast`：修到全绿。已知失败是中英两份变量名不一致
   （如 `composer-permission-response`：en `{number, reason}`，zh `{error, number}`）与 fixture 参数不匹配；
   以英文为准统一变量名，fixture 参数与 key 的变量对齐。
6. 各页报告里"新增测试未运行"的，修通编译后实际运行，失败的按测试意图修正（conversation 报告的
   `DisplayKey(1)` fixture 冲突是测试数据问题）。

## 步骤

1. 读 `dispatch/reports/*.md`，逐条处理每份报告的"集成需求"。报告缺失或页面 agent 异常退出时，
   查看 `target/pi-dispatch/<page>.log` 并在你的报告中说明。
2. 终端：按 terminal 报告新增终端页（`Page` 新增一项、标题栏入口、PTY opener 经 client
   `ipc/pty/terminal.rs` 注入），焦点与 IME 遵循报告说明。
3. 设置：按 settings 报告做全窗口设置（工作区子树保持挂载但隐藏，不重建）。
4. Editor／Git／Subagents：接入新增 API；保持现有准入与 IME 守卫。
5. 修复所有 page 之间的编译错误与警告，然后按根 `README.md` 跑完整工作区验证（check、clippy、
   fmt、nextest、`python3 scripts/test_client_daemon.py`）。不能通过的写明原因与输出。
6. 守卫：`cargo nextest run -p octarium-client --test ui_architecture` 必须通过（图标名、依赖白名单）。

## 报告

写 `dispatch/reports/integration.md`：接入了什么、仍开放什么、完整验证命令与真实结果、
需要用户在原生窗口检查的清单（深浅色、900／1200／1600pt 宽度、窄窗、IME）。
