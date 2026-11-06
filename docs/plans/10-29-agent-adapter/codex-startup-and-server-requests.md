# Codex 首发与 App Server 请求生命周期

## 范围与证据

第一轮由两个只读子代理调查首次发送竞态和原生协议。用户反馈仍失败后，
第二轮由两个实现子代理分别修复发送归属和操作展示，在当前工作区的隔离副本中
交付差异，主会话负责合入、修复前后测试和独立审查。
核对对象为本机 `codex-cli 0.165.0`，并用该二进制执行
`codex app-server generate-json-schema --out /tmp/octarium-codex-p2-schema`。
协议判断采用对应 `rust-v0.165.0` 源码；在线文档只作导航，不能替代版本匹配。

本记录补充 [既有验证记录](codex-verification.md) 和
[hook 观察边界](hook-observations.md)，不把既有批次的结果算作本轮通过。

## 实际交互机制

1. 客户端启动 `codex app-server --listen stdio://`，发送逐行 JSON 的
   `initialize` 请求，收到响应后发 `initialized` 通知。该传输不是任意文本流，
   也不要求添加 `jsonrpc` 字段。
2. `thread/start` / `thread/resume` 返回持久 thread 和有效配置；必须先采用
   `(codexHome, threadId)` 原生身份，再允许第一次 `turn/start`。
3. turn、item 和 delta 以精确的 thread/turn/item 身份归属。通知表示实时观察，
   不能把每条通知当作一条助手消息，也不能用相似文本关联不同 turn。
4. 实时流和 canonical history 是两条来源：已完成内容通过 public history
   校准，纯通知事实（例如 hook 执行观察）不能伪装成重启后可恢复的历史。
5. 服务端也会主动发带 `id` 的请求。审批的 response 必须使用原始 ID 类型；
   数字 `99` 和字符串 `"99"` 是不同请求。`serverRequest/resolved` 表示服务端
   已清除该请求，客户端应撤销本地答复资格，而不是再发送 cancel/decline。
6. hook 的 started/completed 是独立观察。`failed` 不等于关联工具失败，也不等于
   阻断 turn；阻断需要上游明确的 blocking 语义。

## 首发 StaleRevision

第一轮只修复了 stderr Diagnostic 与空 full-history 确认的交错。第二轮在旧实现上
进一步重现：启动 Unknown、Notification、typed Hook 在 prompt 捕获前后到达，
都会通过展示 source revision 或后续空 history 确认使未接受的 prompt 被拒绝，
错误仍是 `StaleRevision: prompt history source advanced before acceptance`。

根因是发送归属与展示缓存共用版本。现在 SessionResource 保留私有
`prompt_history_revision`，供 prompt 捕获和复核；公开 transcript revision 继续
驱动展示和 stream handoff。诊断、未知实时观察、通知与 hook 事实不会改变历史
归属。空 history 确认只允许 replay 本就保留的 live 观察，并保留既有 history、
cursor、settings、usage、stream 等全部空状态检查。旧 stderr 特殊续期逻辑已移除。

回归覆盖观察事件捕获前后顺序、正常 pump 路由、真实历史变更、外部 generation、
诊断保留和只发送一次；既有历史清空与 stale 优先级控制继续通过。没有截图对应
的原始 wire trace，不能断言这包含现场的所有触发因素。

## 运行中的操作展示

App Server 的 item started/delta/completed 是独立于助手消息的生命周期。
此前适配器已经发出 ToolStart，但 Domain 只记录 activity；共享展示器只从
timeline/消息 stream 生成行，导致工具在 canonical completion 前不可见。

现在原始 ToolStart 参数与可变 progress/result 分开保留。共享展示器为有明确
start 证据的 activity 生成工具行，思考/正文仍使用自己的 stream。输出增量更新
该工具；canonical call/result 到达后按精确 ID 和工具名接管行身份，避免重复和
展开状态丢失。仅有不透明 progress 的 activity 不授权新调用行。
相同 ID、不同工具名保留各自可检查的行且不配对；重复 ToolStart 使用独立的
不可变参数分配作为身份依据，即使参数相等也不沿用旧调用的输入或展开状态。

Codex 的 commandActions 映射为读取、列目录、搜索或执行，保留原始 command；
混合动作仍是一条原生调用。MCP 工具保留 server，dynamic 工具保留 namespace，
嵌套参数保持可见。共享 UI 不解析原生字段。terminalInteraction 仍按未知观察
处理，未据此制造命令、执行结果或成功状态。

## 本轮协议适配

- Codex worker 消费 `serverRequest/resolved`，严格匹配 native thread 和原始
  request ID，清除物理答复令牌并发出中立的 `ExtensionRequestResolved { id }`。
  外部 thread、不同类型 ID 和重复 resolution 不影响当前对话框。
- Domain 和 Backend 只清除当前 generation 中 ID 匹配的 pending request、
  deadline 和 reply version。WaitingForInput 回到 Streaming/Running，
  不伪造 AgentSettled，也不结束仍在执行的 turn。
- 原生 `turn/completed` 必须先通过 projection 的归属校验，随后仅取消属于
  同一个 turn 的审批；旧 turn 的重复 completion 不再取消新 turn 的审批。
- 服务端 resolution 也撤销尚未写出的同 ID 回复；已开始写出的 JSONL 帧不能
  截断，已发送的答复不能撤回。数字/字符串身份和待写字节计数有独立回归控制。
- 原生超时取消及显式答复也发布匹配的中立清理事件。过期本地 token 不再被
  `extension_response_typed` 错报为已接受；worker 仍复核已排队答复的 owner。
  本地审批 token 包含 runtime generation，重启后旧 token 不能命中新审批。

测试用真实 Node 子进程协议 peer 控制通知顺序，不使用真实模型服务或用户 hook。
新增/扩展控制涉及 numeric/string ID、foreign thread、重复通知、旧 turn completion、
已撤销答复、Domain 幂等性、Backend generation/version 和首发交错。

## 截图中的 hook 超时

`hook timed out after 10s` 与版本匹配源码的 hook runner 原生错误一致，不是
Octarium 的 RPC 超时。`PreToolUse` 的 timeout/error 路径保留 `should_block=false`；
工具可能继续执行。普通 command hook 未配置 timeout 时默认值为 600 秒，
不是 10 秒；部分生命周期事件另有更短限制。

因此截图本身不能确定哪个配置/插件把 timeout 设为 10 秒，也不能证明 hook
为何卡住。本轮没有读取或修改用户 hook/登录配置，没有隐藏 hook 失败、延长
全局 timeout 或自动批准操作。真实 hook 根因需要对应运行的配置来源和进程日志。

## 仍未宣称支持

`item/tool/requestUserInput` 尚无对应交互实现；未知服务端请求明确拒绝，不自动
同意。审批 UI 也不能宣称完整表达 network/additionalPermissions/availableDecisions
等所有原生形状。Active-turn rejoin、完整 Codex/Pi 功能对等、外部 provider 和原生
桌面操作仍有独立验收边界。本轮没有为这些能力扩大声明。

## 第一轮验证记录

- 首发组合竞态：修复前确定性失败（精确 StaleRevision），修复后通过。
- resolution 生命周期：修复前失败；适配后 numeric/string ID 控制通过。
- `cargo nextest run -p octarium-backend --lib -E 'test(extension_resolution) | test(prompt_ownership)' --locked --offline`：15/15。
- Domain/Backend/Codex 的 lib、app_server、backend_registration 合并回归：
  初次合并回归 1063 passed；补充待写回复控制后的回归 1064 passed。
  加入重启 token 控制后最终以 `-j 1 --no-fail-fast` 合并验证：
  1065 passed，4 个默认安装环境控制 skipped；不是外部服务/桌面验收。
- 工作区格式检查、`cargo check --workspace --all-targets --locked --offline`、
  严格 Clippy 检查通过。完整工作区测试（追加 `--no-fail-fast`）完成：
  2860 passed，5 failed，4 ignored。失败分别涉及桌面导航 registry 预期、
  旧 Codex 文件描述符恢复 fixture、旧 activation writer flush 预期、Pi Node
  extension 启动 fixture、Markdown 表格跨行复制。前三处源码/fixture 与当前
  持久化和 native locator 契约不一致；未用基线比较证明其发生时间，也未修改
  无关逻辑或测试刷绿。
- 后续并行合并回归另遇一次启动前的 `Busy: producer accounting is busy`，
  被当前 Backend start 路径作为 terminal WorkerFailed 返回；发生于 Codex
  worker 派发之前，不能算作协议通过。本轮保留记录；追加串行合并回归
  1065/1065 通过，不能据此宣称并发 accounting 竞态已修复。
  临时日志不是长期验收依赖。

## 第二轮验证

- 新增首发回归在旧实现上复现精确 StaleRevision；展示回归在旧实现上仅有思考行、
  缺失两条工具行，MCP 名称缺失所属服务。修复后相关 Backend 87/87、
  Domain/Codex/ui-message lib 194/194 通过。
- 独立审查发现同 ID 异名误去重、重复 ToolStart 复用旧参数两项问题。新增用例
  修复前均失败；最终 Domain/ui-message 141/141 通过，复审无剩余阻断问题。
  start 身份变化会通过宿主同步门；同次调用的普通更新仍保持稳定并停止重复通知。
- 最终工作区格式、all-targets check、all-features 严格 Clippy 和 diff whitespace
  检查通过；最终变更的 Domain/UI 五个路径主动 LSP 检查无 warning/error。
- 修复后 Codex App Server/Backend 注册集成 29/29 通过。显式运行本机真实 Codex
  控制 4/4 通过，覆盖会话续接、实际命令/文件写入、策略和同线程模型设置。
  这些控制使用隔离配置及本地脚本 provider，不依赖用户凭据或外部模型。
- 完整工作区测试在初次合入版本运行，2876 passed、4 failed、4 ignored。
  四项失败均在第一轮记录中出现过；未单独证明它们在用户改动前的基线状态：
  `apps/octarium-desktop/src/startup/navigation/tests.rs:114` 的 registry 断言；
  `apps/octarium-desktop/tests/capture/codex.rs:238` 的冷恢复成功断言；
  `apps/octarium-desktop/tests/recovery.rs:176` 的 `addressed generation is no longer active`；
  `crates/ui-text/src/markdown/tests/table_copy.rs:94` 的跨行复制内容断言。
  独立审查后的修正另外完成上述最终 141 项、集成和静态检查，未将全工作区标记为通过。
- `cargo build --bin octarium-ui --locked --offline` 成功，最新本地调试程序位于
  `target/debug/octarium-ui`。未替换发行包，未做真实桌面窗口点击验收；原生 hook
  10 秒超时的现场配置和具体阻塞源仍缺少证据，未修改或隐藏该失败。

## 第三轮：hook 更新与后台命令回执

针对仍有 `preToolUse` 失败和工具长期 Running 的反馈，使用本机 0.165.0、
隔离 `CODEX_HOME` 和本地脚本 Responses provider 捕获原生通知。实际序列是
`item/started(commandExecution)` → `turn/completed(completed)` →
`item/commandExecution/outputDelta` → `item/completed(commandExecution)`。
命令 yield 后可以在模型回合结束后继续执行；turn 结束不等于进程退出。

旧 projection 在 turn 结束时中断并清除所有工具，随后把真实的迟到输出/完成
拒绝为 completed-turn 事件。修复只为已保留的 commandExecution start 接受
同 thread/turn/item 的后续事实，保留原生状态与最终输出，释放对应容量；
不重新发 AgentStart/TurnStart，也不打断较新回合的正文或思考。未观察过的晚到
item、错误类型/身份、非终态 completion 继续拒绝。失败/取消的回合只中断
自己的未完成工具，不能清除更早回合仍在后台执行的命令。

`preToolUse`、`userPromptSubmit` 等 14 种已安装 schema 的 hook 事件使用
`hook/started` / `hook/completed` 更新同一 run 行，不生成重复操作或工具结果。
回归检查 Domain 和共享展示器的同长度更新、稳定行身份、末尾输出、状态刷新和
幂等观察。hook failed 不会推断工具 failed，工具 Running 也不会因助手回答结束
而被伪造为成功。真实 hook 超时错误仍显示。

真实 App Server 控制另生成一个 `sleep 2`、timeout 1 秒的 PreToolUse hook，
用原生 `hooks/list` 的内容哈希只批准隔离目录里的该 fixture，观察 Running →
Failed、同 ID 一行、实际命令继续执行，以及回合结束后的真实输出和成功回执。
没有绕过生产信任策略、修改用户配置或依赖真实登录/provider。它证明这条处理链
可以正确更新，不能确定截图里 10 秒超时的具体 hook 来源，也不能断言截图中
九条仍在运行的进程都已实际结束。

本轮新增的修复前回归明确失败：期望 Running，旧实现为 Interrupted。
修复后 Codex/ui-message lib 144/144 和单独的真实 hook/后台命令控制 1/1 通过。
最终 App Server/Backend 注册集成 29/29、显式本机 Codex 控制 5/5 通过；
默认集成运行另有 5 个安装环境控制跳过，已由上述显式运行单独验证。
工作区格式、all-targets check、all-features 严格 Clippy 和 diff whitespace
检查通过。主动 LSP 检查 7 个相关路径：6 个确认干净，1 个未能确认，未报告诊断；
编译检查不受该 LSP 覆盖限制影响。

完整工作区 `cargo test --workspace --all-targets --no-fail-fast --locked --offline
-- --test-threads=1` 结束，汇总 2883 passed、6 failed、5 ignored，不能标记为通过。
六项失败为：

- `apps/octarium-desktop/src/startup/navigation/tests.rs:114`：registry session 断言。
- `apps/octarium-desktop/tests/capture/codex.rs:238`：冷恢复成功断言。
- `apps/octarium-desktop/tests/recovery.rs:176`：`client-state encoding failed: addressed generation is no longer active`。
- `crates/pi/tests/architecture.rs:14`：要求 `src/runtime.rs` 不存在。
- `crates/ui-app/src/app/tests/selected_controls.rs:3084`：foreign owner 应拒绝的断言。
- `crates/ui-text/src/markdown/tests/table_copy.rs:94`：跨行复制得到 `ther`，预期 `ther\nalp`。

其中桌面三项和跨行复制在前轮记录中也失败；Pi 架构和 foreign owner 两项本轮
全量运行失败，未做干净基线归因。上述失败未通过修改无关源码或测试预期消除。
`cargo build --bin octarium-ui --locked --offline` 成功，最新调试程序为
`target/debug/octarium-ui`；没有替换发行包或完成真实桌面窗口点击验收。

## 一手来源

- [官方 App Server 文档](https://developers.openai.com/codex/app-server/)
- [官方 Hooks 文档](https://developers.openai.com/codex/hooks/)
- [0.165.0 protocol/common.rs](https://github.com/openai/codex/blob/rust-v0.165.0/codex-rs/app-server-protocol/src/protocol/common.rs)
- [0.165.0 protocol/v2/notification.rs](https://github.com/openai/codex/blob/rust-v0.165.0/codex-rs/app-server-protocol/src/protocol/v2/notification.rs)
- [0.165.0 hook command runner](https://github.com/openai/codex/blob/rust-v0.165.0/codex-rs/hooks/src/engine/command_runner.rs)
- [0.165.0 PreToolUse](https://github.com/openai/codex/blob/rust-v0.165.0/codex-rs/hooks/src/events/pre_tool_use.rs)
- [0.165.0 hook discovery](https://github.com/openai/codex/blob/rust-v0.165.0/codex-rs/hooks/src/engine/discovery.rs)
- [0.165.0 App Server 原生事件处理](https://github.com/openai/codex/blob/rust-v0.165.0/codex-rs/app-server/src/bespoke_event_handling.rs)
- [0.165.0 hook 列表与信任控制](https://github.com/openai/codex/blob/rust-v0.165.0/codex-rs/app-server/tests/suite/v2/hooks_list.rs)
