# 集成报告（第 2 波，2026-11-12）

## 范围与派发门禁

- 开工时执行 `bash docs/plans/11-06-nsh-ui-migration/dispatch/dispatch.sh status`：第 1 波八页均已不在 running，八份报告齐全。settings／editor／git／terminal 为 stopped，其余为正常退出；均有报告，因此未用缺失报告的日志替代。
- 逐份阅读报告，按集成需求接线。没有改 manifest、lockfile、公共主题配方或执行 git 写操作。
- 曾验证“终端向外提供组合输入 pin”的最小新增 API 方案，但它不是本计划许可的编译修复，已撤销这项跨页面 API 改动；最终接入既有 `terminal_page`。不把尚未打通的组合输入通知写成已完成。

## 已接入（按文件）

### 设置、Git、Subagents 与 Editor

- `apps/octarium-client/src/nsh/ui/app.rs`：给保留的 `SettingsPanel` 注入 `set_copy`，回调读取当前 locale 信号，参数转成 `UiValue::Text`；不新增偏好 writer。设置仍是全窗口内容，工作区子树仅隐藏，不重建 editor／composer／terminal owner。
- `apps/octarium-client/src/nsh/ui/app.rs`：Git 改接 `git_panel_localized`，Subagents 改接 `subagents_panel_localized`，与外壳共享 `ReadSignal<Rc<RefCell<I18n>>>`；保持原提交、inspection 与 scope 准入。
- `apps/octarium-client/src/nsh/model.rs`：实现 FilesModel 的 `active_file`／`files_composing` 投影。
- `apps/octarium-client/src/nsh/ui/state.rs`：从选中工作区的保留 Editor 读取活动文件；要求 editor 的完整 `FilesScope` 与当前 FilesScope 相等，且 workspace／request 匹配，避免重连或工作区替换时把旧活动文件标到新树上。即使 worker 未发布新快照，也随 UI poll 更新活动文件与现有组合输入状态。

### 终端

- `apps/octarium-client/src/nsh/ui/state.rs`、`apps/octarium-client/src/nsh/ui/shell/layout.rs`、`apps/octarium-client/src/nsh/ui/shell/titlebar.rs`：新增 `Page::Terminal`、主页面可见性与现有 `terminal` 图标入口；窄窗 Back 返回会话列表。会话消失不再把当前终端页强制切走。
- `apps/octarium-client/src/nsh/controller/connection.rs`：在已验证的真实工作区连接上准备 TerminalController、TerminalScope、WorkspaceTerminalId 与 `ipc/pty/terminal.rs` 的实际 opener；绑定由 connection worker 持有，不由标题栏／布局创建。所有 fallible controller 准备位于 session custody 转移之前。撤回工作区时 dispose 观察，不主动关闭进程、不重放原请求。
- `apps/octarium-client/src/nsh/ui/app/terminal.rs`：以 binding request 为 key 保留 `terminal_page` 和原生 grid，切页、设置、locale／字体变化不重挂载。挂载不启动进程；没有真实 daemon terminal id 时传 `None`，只显示真实 Start 路径，不伪造 Attach id。未选工作区时显示现有本地化提示。
- 终端字体接设置的 Terminal 字体 memo。`TerminalPageText` 在客户端穷尽映射到已有 `MessageId`，退出码／request／generation 用数值参数，daemon 错误原文保留。

### 外壳准入与测试

- `apps/octarium-client/src/nsh/ui/shell/{navigation.rs,titlebar.rs,inspector.rs}`、`apps/octarium-client/src/nsh/ui/sessions/{list.rs,tabs.rs}`、`apps/octarium-client/src/nsh/ui/state.rs`：统一 navigation guard，保留 composer／editor IME 拒绝；修补 sidebar 显隐与 Back 的回调级检查，以及新建会话／等候创建后的自动导航检查。
- 为将来可观察的 terminal composition 留下单一 shell pin 与相同的 guard 路径。**该 pin 尚未与原生终端接通**，不是已经完成的终端 IME 保护。
- `apps/octarium-client/src/nsh/ui/shell/layout/projection.rs`：新增 Terminal 主页面在 320／900／1200／1600pt 的纯投影测试，以及 composition pin 压制导航／辅助页的测试。
- `apps/octarium-client/src/nsh/ui/app/terminal.rs`：新增 locale 切换、receipt 数值与外部错误原文保留的测试。

## Modern 对照与未开放的假入口

- 保留 `docs/previews/modern.html` 对应的单一标题栏、现有主题间距、主页面与至多一个辅助面板；设置覆盖全窗口而不是另起工作区 owner。没有重做第 1 波页面设计或改公共配方。
- Terminal 是真实后端入口，不加入演示数据。没有 shell profile／字体资源扫描等未经后端支持的假按钮，也没有把 workspace terminal identity 当作 daemon terminal id。
- 字体、色彩、几何沿用 theme／页面已有配方；原生视觉与字体测量不能由编译通过代替。

## 仍开放（不能标为集成完成）

1. **终端 IME 外壳隔离仍缺 API**：`crates/ui/ui-terminal/src/view/page.rs` 私有 composing 信号只保护页内动作；nsh-core 0.4.0 的 NativeEvent 按目标 node 派发，不向父 view 冒泡，客户端无法在外层可靠观察 `terminal-composition`。需要 terminal owner 批准一个新增 composition observer／signal API，再把 `ViewState::terminal_composing` 接到真实状态。当前在原生终端组合输入时仍可能通过外壳切页／设置／工作区；不声称满足完整 IME 验收。
2. **会话投影 locale**：`crates/ui/ui-message/src/transcripts.rs` 仍以 `SessionLocale::new(SupportedLocale::EnUs)` 建立 worker projector。渲染器与外壳 copy 已本地化，但投影层生成的文本不会完整跟随设置语言。需要该 owner 的可更新 locale API，并在 locale 变化时重新投影、保留阅读与 disclosure 身份；这不是编译修复，未越权修改。
3. **终端跨工作区／重连恢复**：同一 acquisition 内切页／改设置保持 leaf；工作区重选或重连会创建新的 controller 与终端 identity。当前没有 daemon terminal 列表／真实 id 选择与 Attach 恢复入口。旧进程不会被隐式 close，也不自动重放 Start；跨 acquisition 的重附着仍需产品／owner 明确。
4. 会话页报告提到的共享 tab／disclosure 样式配方与原生测量 seam 不属于本轮客户端接线，未修改 ui-theme。

## i18n

没有新增 key；只复用第 1 波与现有外壳的 `MessageId`，没有改共享 catalog block。

## 验证

日志目录：`/tmp/octarium-integration-validation/`。不以 LSP 无诊断代替构建／测试，也不把原生窗口检查列作已通过。

首轮 workspace check／nextest／clippy／daemon helper 均被 `apps/octarium-client/src/nsh/ui/sessions/tabs/tests.rs:1` 的 `error[E0432]: unresolved imports octarium_api::SessionId, octarium_api::WorkspaceId` 阻塞。已按真实类型路径修正为 `octarium_domain::{SessionId, workspace::WorkspaceId}`，随后新终端测试的 SupportedLocale 私有 re-export 也已修正为 `octarium_domain::settings::locale::SupportedLocale`。最终 `cargo ckt -p octarium-client` 已通过（`compile-tests.log`，exit 0）；完整验证重新执行中。

首轮独立 architecture 守卫运行到 7／26：6 通过，1 SIGABRT；失败是 `declaration_guard_includes_target_and_build_edges_but_excludes_dev_fixtures` 中刻意触发、应由 catch_unwind 捕获的 parser panic。输出：

```text
aliased/multiline dependency needs reviewed parsing: shared = { package = "octarium-ui-sessions", version = "*" }
fatal runtime error: failed to initiate panic, error 5, aborting
```

追加 `--no-fail-fast` 后实际跑完全部守卫：**26 项，25 通过、1 失败**（`rearchitecture.log`），仍为上述 unwind abort。此项尚未通过。`apps/octarium-client/build.rs` 当前给 macOS debug／test artifact 传 `-Wl,-no_compact_unwind`，值得由 linker／build owner 排查 unwind 元数据；这是诊断线索，不是已证明因果。本计划没有修改 build.rs、Cargo 配置或架构测试来绕过失败。

## 需要用户在原生窗口检查

- 深／浅色，900／1200／1600pt 与窄窗：标题栏、导航、终端、editor、辅助页互斥与阅读宽度；全屏交通灯与 safe-area。
- 设置打开／关闭、locale／Terminal 字体切换：工作区树、草稿、editor buffer、终端 grid／controller 不被重建；终端无自动 Start／Attach。
- Composer／Editor 的中文／日文 IME：候选期间 workspace／session／tab／Back／sidebar／settings／创建会话不改焦点或选择。Terminal 的相同检查目前是已知缺口，需 API 接通后再验收。
- Terminal Start、输入、resize、退出、关闭确认／取消、CloseFailed 的回执与恢复；来回切页不重启、不自动聚焦；断线／工作区切换不隐式关闭／重发。
- Settings／Git／Subagents 的中英即时切换、长路径／错误／receipt 换行；transcript 投影英文残留按开放项处理。
