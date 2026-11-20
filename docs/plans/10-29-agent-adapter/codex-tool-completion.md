# Codex 工具调用返回与进程退出

观察日期：2026-11-02。本机 `codex-cli 0.165.0`，stdio JSON-RPC，使用当前配置的 `magpie` / `opencode-go/deepseek-v4.1-flash`。实验使用独立临时目录和自有诊断会话，没有替换用户运行中的 Octarium 或修改其配置。

## 故障边界与处理目标

用户重新编译后仍观察到：shell 已返回内容和 process handle，但工具行一直 Running。此前只等待 `commandExecution` 的 `item/completed`，混淆了“本次工具调用返回”和“后台进程最终退出”。用户确认调用返回时就应显示完成。因此需要消费真实调用返回消息，同时保留后台进程后续输出与退出结果。

不增加“未确认结束”界面，不在 `turn/completed` 强制制造工具成功，不从输出里的自然语言推断结束。以下修复依据实际 App Server 通知，不依赖私有 rollout 文件。

## 真实消息序列

`initialize.capabilities.experimentalApi=true` 后，在 `thread/start` 顶层传 `experimentalRawEvents=true`，可以接收 `rawResponseItem/completed`。实际后台命令的单次观察如下，时间从 App Server 启动算起，不是性能保证：

| 时间 | 消息 | 含义 |
| --- | --- | --- |
| 6.911s | `item/started`，commandExecution / inProgress | 记录命令开始和原 thread/turn/item 身份。 |
| 7.914s | `rawResponseItem/completed`，function_call_output，精确 `call_id` | 本次调用已返回；结果包含后台 process handle，进程尚未退出。 |
| 10.687s | `turn/completed` | 对话轮次结束。 |
| 18.779s | 原 turn/item 的 `item/completed`，completed / exitCode 0 / durationMs 11865 | 后台进程最终退出。 |

关键返回通知为 `{threadId, turnId, item: {type: "function_call_output", call_id, output}}`。它和 public ThreadItem `functionCallOutput` 是不同协议对象，后者不提供可用于命令关联的 call ID。

其他真实连接验证了：立即成功可以报告 `durationMs=0`；命令 `exit 7` 时 item 为 failed，而 turn 仍可正常 completed；三个并行后台命令分别按各自身份完成，第二个退出 7；跨轮次 `terminalInteraction.turnId` 属于轮询轮次，最终 item 完成仍归原命令轮次。不能将轮询 turn 替换为命令 owner。

## 实现规则

1. `item/started` 建立已有命令活动及进程关联，状态 Running。
2. 只有已观察命令的精确 thread/turn/call ID 才接受 raw function-call output。未知、空 ID、其他 raw item 和重复回执不制造调用、结果行或关联。输出只校验协议形状，不解析文字决定成功或失败。
3. 调用返回发布 `ToolPresentationUpdated` 和 `ToolEnd(Succeeded)`，停止已有 Backend 本地调用计时。结果正文直接规范化自该返回回执的 string/array output，不再用旧的 aggregatedOutput 缓冲替代。没有原生进程时长时不伪造该时长。这里表示调用返回，后续原生失败仍可修正状态。
4. 保留原生 item、输出缓冲和 process owner，不提前提交 canonical 历史。显式的待退出事件让窗口保留同一工具活动，并阻止自动空闲释放；不将已返回调用重新切回 Running。后台输出和 terminal 注解可继续更新，但不能覆盖已确认的最终输出。原生退出接替临时活动；若运行时停止或断开，则清除待退出状态，不推断进程退出结果。
5. 真正 `item/completed` 仍采纳原生终态、退出码、最终输出和执行时长，并提交 canonical 历史。非零退出变为 Failed，原工具身份不变。返回回执之后的 turn 结束或中断不撤销已经观察到的调用返回。
6. Raw instructions、reasoning、user messages 和其他 response items 不进入第二份转录；`rawResponse/completed` 不重复累计 canonical `thread/tokenUsage/updated` 已报告的用量。
7. 已带可验证终态的工具快照，即使从 `item/started` 到达，也直接按完成路径进入 stream；public `functionCallOutput` 独立结果具有显式 Succeeded，但不虚构缺失的 call ID。仅有局部输出、状态仍为 inProgress 的消息继续流式更新，不能统一判为完成。

代码入口：`crates/codex/src/runtime/worker.rs` 的新线程订阅、`crates/codex/src/protocol/invocation.rs` 的精确返回回执、`crates/codex/src/protocol/terminal.rs` 的原进程关联，以及 `crates/domain/src/session/projection.rs` 的晚到注解处理。UI 继续消费统一活动状态，无额外视觉状态。

## 冷恢复的原生接口限制

0.165.0 的 `ThreadResumeParams` 没有 `experimentalRawEvents` 字段；同版本 `thread_resume_inner` 为 listener 传入 `raw_events_enabled=false`。新 App Server 冷恢复上述自有线程后，又执行后台命令：4.755s 开始、16.622s 完成，原生时长 11865ms；整个连接没有 raw item 或 raw response 通知，尽管初始化启用了 experimental API。

因此当前修复覆盖新建线程及保持原 App Server 连接的后续轮次。冷恢复旧线程仍依赖 canonical 进程完成，不能宣称它也具备即时调用返回。没有传入不存在的参数，也没有用创建伪线程、修改用户配置或轮询私有 rollout 绕过此限制。

## 回归验证

协议回归先复现“返回回执已到，但活动没有完成”，再加入实现。覆盖精确身份、重复回执、raw 私有内容隔离、后台输出、父轮次结束/中断、轮询不重开，以及晚到失败和真实时长。Domain 回归同时验证普通已完成工具及取消/失败工具仍拒绝越界注解。

显式真实 Backend 测试位于 `crates/codex/tests/backend_registration/installed.rs`。它们使用安装的 Codex、当前 provider 和生产 `LocalBackendHost`，通过公共 Query 读取 SessionSnapshot：

- 立即成功进入 Succeeded，并保留真实工具结果。
- 后台调用在 turn 结束和进程退出前已是 Succeeded，本地计时已 Completed；最终结果更新原活动。
- 退出 7 进入 Failed。
- 三个并行调用逐个在返回时完成，最终保留原活动身份及两个成功、一个失败的结果。

这些测试会发送真实模型请求，默认忽略。显式运行：

```sh
OCTARIUM_CODEX_PATH=/absolute/path/to/codex \
cargo nextest run -p octarium-codex --test backend_registration \
  --run-ignored only -E 'test(installed_codex)' --locked --offline
```

`--offline` 只约束 Cargo 依赖解析。另有本机原生 CLI + 隔离脚本模型的成功/后台测试，分别检查调用返回与进程退出，避免只用模拟 projection 证明真实通知语义。原始实验协议留在私有临时诊断目录，不提交用户会话或原始 raw 内容。

调用返回修复阶段的验证结果：Codex/Domain 默认回归 173 项通过，工具状态 GPUI 回归 3 项通过；本机原生 CLI + 隔离脚本模型 2 项通过，当前 provider + 真实 Backend 4 项通过。后两组后台用例均要求在进程退出和 turn 结束前已经观察到调用完成，真实 Backend 用例还检查本地计时已经停止。

当时工作区 `cargo check --workspace --all-targets --locked --offline` 及全 features clippy 通过。全量格式检查仍报告另一处在途文件 `crates/ui-sessions/src/panel/tests/work_time.rs` 的格式差异。全工作区单进程测试在 Backend 停止：943 项通过，`production_initial_candidate_and_rebound_keep_policy_roots_identities_and_release` 失败，报 `transition stalled: Failed { phase: Approving, detail: "Busy: runtime ownership is contended", progress: None }`。没有修改其他并行工作来消除该失败，也不将整套工作区门禁记为通过。

后续结果正文入流修复另通过 Codex 115 项回归及上述 6 项原生控制。新增 [ACP SDK 连接与统一 stream 映射](../../../crates/acp/README.md) 后，ACP/Domain/Codex 共 194 项回归及这三个包的全 features 严格 clippy 通过，真实 `codex-acp` 控制也确认状态和命令输出进入 `ConversationState`。当前全工作区门禁受 Desktop 在途重构缺少 `logging_lifetime`、`startup`、`terminal`、`windows` 模块及其他文件格式差异阻塞；这些新结果不沿用前一阶段的工作区通过状态。

## 参考来源

- [官方 App Server 文档](https://developers.openai.com/codex/app-server/)：请求、通知和 item 生命周期。
- [0.165.0 thread 参数](https://github.com/openai/codex/blob/rust-v0.165.0/codex-rs/app-server-protocol/src/protocol/v2/thread.rs)：新线程 raw-events opt-in 与 resume 参数。
- [0.165.0 thread processor](https://github.com/openai/codex/blob/rust-v0.165.0/codex-rs/app-server/src/request_processors/thread_processor.rs)：start/resume 的 listener 订阅。
- [0.165.0 tool context](https://github.com/openai/codex/blob/rust-v0.165.0/codex-rs/core/src/tools/context.rs)：调用返回的 response item。
- [0.165.0 App Server 映射](https://github.com/openai/codex/blob/rust-v0.165.0/codex-rs/app-server/src/bespoke_event_handling.rs)：raw item 与 canonical item 通知。
- [0.165.0 unified exec watcher](https://github.com/openai/codex/blob/rust-v0.165.0/codex-rs/core/src/unified_exec/async_watcher.rs)：后台退出后使用原 turn/call 完成。
- 本机生成的同版本 experimental schema，以及本次独立的真实连接与 Backend 快照观察。
