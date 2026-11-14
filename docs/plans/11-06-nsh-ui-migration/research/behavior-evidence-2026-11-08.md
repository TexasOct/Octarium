# P0 交互回归证据 — 2026-11-08

> 状态：**历史**调查。下文的版本、源码路径、结论和测试数量限于原核对日期；当前 API 与进展从 [迁移入口](../README.md) 复核。

状态：当前 GPUI／领域／真实 Unix socket 的代表性回归种子 **22 项通过**。
这不是 T01–T10 的完整覆盖率，不是 NSH 提取完成或原生／多端验收。
与 [行为契约](../design/behavior-reuse.md)、[源码注册核对](source-registration-2026-11-08.md)
和 [实施记录](../implement.md) 配合阅读；目录保持 `crates/<crate>/` 扁平原则。

## 1. 本次执行

- T01–T09：`cargo nextest run`，9 个已有 package 的 `--lib`，显式选择下表 20 个测试，
  `--no-fail-fast`；结果 **20 passed、1268 skipped**。skipped 是该次过滤未运行，不是通过或 ignore。
- T10：`python3 scripts/test_client_daemon.py --test backend_events -E '<下表两项过滤>'`，
  由 runner 构建并传入真实 daemon／supervisor 路径；结果 **2 passed、21 skipped**。
- 日志：`/tmp/octarium-b02-validation/p0-behavior-regression-seeds.log`、
  `p0-connection-regression-seeds.log`。临时日志不是长期冻结构建归档；HEAD／dirty 边界见源码核对文档。
- 以下只描述这些断言实际覆盖的语义，不用代表性测试推算功能完成率。

## 2. T01–T10 到测试的绑定

每个 package 的 lib 用例可用 `cargo nextest run -p <package> --lib -E 'test(<符号>)'`
重跑；同一行多个符号以 `|` 组合。T10 必须使用上述 artifact runner，不能猜测 `target/debug` 路径。

| 交互 | 当前文件与 package | 本次通过的测试符号 | 可证明的边界 |
| --- | --- | --- | --- |
| T01 输入／草稿 | `crates/ui-sessions/src/panel/tests/composer.rs`；`octarium-ui-sessions` | `focused_enter_sends_once_and_guards_refusal_busy_empty_and_ime`；`accepted_sink_preserves_newer_resource_draft_exact_bytes` | GPUI 事件级 Enter／候选保护、refusal／busy／empty 准入、原文与后续编辑保留；不单独证明 uncertain receipt 不重发 |
| T02 导航 | `crates/ui-app/src/app/tests/selected_controls/navigation_controls.rs`；`octarium-ui-app` | `navigation_rapid_selection_and_stale_chooser_keep_original_terminal_owner` | 原 terminal entity 保留、一次 start、零 shutdown request，旧 chooser 不安装到新选择 |
| T03 关闭／身份 | `crates/ui-app/src/app/tests/selected_controls/session_lifecycle.rs`；`octarium-ui-app` | `painted_session_close_keeps_exact_intent_through_cancel_refuse_pending_and_accept`；`session_commit_settlement_preserves_different_registration_with_same_key` | cancel／refuse／pending／accept 保留 exact intent，同 key 的不同 registration 不被旧结算删除 |
| T03 保存布局 | `crates/ui-framework/src/snapshot/tests.rs`；`octarium-ui-framework` | `shared_panel_codec_preserves_every_existing_leaf_and_exact_wire_bytes` | 现有 leaf 与 exact wire bytes 往返；不授权替换成新 Dock 的私有 JSON |
| T04 消息身份／原文 | `crates/ui-message/src/presentation/tests.rs`；`octarium-ui-message` | `committed_source_identity_adoption_retains_rows_but_not_a_stale_cached_source`；`tool_timing_rejects_wrong_name_and_unknown_history_and_clears_removed_sidecar`；`ansi_diagnostic_preview_is_visible_but_prepared_source_stays_exact` | 区分 source／row 身份、拒绝错误 tool name／unknown history，ANSI 可见预览与 exact source 分开；timing 测试不是完整执行成功证明 |
| T05 保存 | `crates/store/src/files/resource/tests.rs`；`octarium-store` | `dirty_save_and_close_wait_for_matching_success`；`edits_during_save_remain_dirty_and_prevent_close` | 只接受匹配的 save 结算；保存期间新编辑仍 dirty，不绕过下一次关闭决定 |
| T06 child steer | `crates/ui-subagents/src/subagents/control/tests/exact_send.rs`；`octarium-ui-subagents` | `exact_send_keeps_edits_and_parent_draft_and_clears_only_matching_accepted_text`；`failed_receipt_read_preserves_unknown_original_and_never_reenables_resend` | exact payload／原请求、child 与 parent／新编辑隔离；观察失败保持 unknown，不能自动恢复 resend |
| T07 hydration | `crates/ui-settings/src/state/tests.rs`；`octarium-ui-settings` | `early_system_and_font_reset_override_late_load`；`invalid_fonts_and_closing_preserve_preferences_and_feedback` | 早期显式选择压过晚到 load，invalid／closing 保留偏好与反馈 |
| T07 writer 关闭 | `crates/store/src/persistence/finalization/tests.rs`；`octarium-store` | `write_error_disconnect_and_revision_mismatch_remain_sticky_after_join` | writer join 后 write error／disconnect／revision mismatch 仍是失败；scheduled 不能冒充 saved |
| T08 控件／菜单 | `crates/ui-component/src/controls/tests.rs`、`menu/tests.rs`；`octarium-component` | `disabled_icon_action_rejects_pointer_and_keyboard_activation`；`shared_dropdown_preserves_activation_pointer_disabled_dismissal_and_focus` | disabled 不调用动作，菜单 Esc／dismiss／触发器焦点；菜单测试包含对上游 disabled 键盘导航缺陷的规避，不是完整可访问性验收 |
| T09 终端 | `crates/ui-terminal/src/panel/input/tests.rs`、`runtime/tests.rs`；`octarium-ui-terminal` | `central_clipboard_commands_respect_terminal_scope_control_bytes_and_ime`；`shutdown_request_is_not_cleanup_observation` | PTY control bytes 与应用剪贴板分开，fixture 未 reap 时 cleanup 不成立；fixture reap 不是真实进程清理证明 |
| T10 原请求 | `crates/client-daemon-tests/tests/backend_events/request_identity.rs`；`octarium-client-daemon-tests` 的 `backend_events` binary | `request_identity::repeated_prompt_receipts_keep_the_original_remote_request_identity` | 独立连接序列下 delivery／retained outcome／嵌套 retained query 保留原 typed RequestHandle ID |
| T10 EOF／重连 | `crates/client-daemon-tests/tests/backend_events.rs`；同一 binary | `backend_eof_wakes_readers_with_a_typed_invalidation_and_unknown_outcome` | 真实 daemon SIGKILL → subscription close／EndOfStream／pending UnknownOutcome；EOF 后命令 Closed；显式 replacement 得到 fresh epoch／resnapshot，不是独立的重复发送计数证明 |

## 3. 不能由上述通过推断的验收

| 交互 | 仍须另有证据 |
| --- | --- |
| T01 | NSH 输入事件桥，中日文真实软键盘，旋转／后台／sheet 关闭不发送不清空；unknown outcome 的完整恢复策略 |
| T02 | NSH mount／unmount、手机列表／Back 与原生 window close／quit；导航保留不是 physical cleanup |
| T03 | NSH 在移除前 veto／受控 close、捕获实例校验、unknown／late leaf 精确位置与手机投影 |
| T04 | NSH 虚拟视口锚点、选中／复制、字体宽度变化、授权链接、Mermaid／图片／Markdown 等真实渲染 |
| T05 | NSH buffer／undo／capture-ack revision／alias；真实 conflict／父路径替换 I/O、visible watch 门控 |
| T06 | NSH child 导航／详情独立草稿、full AgentIdentity、history／live handoff 与后台 polling withdrawal |
| T07 | locale／theme／font live fan-out 不重建丢状态，成对 writer retirement、durable revision 反馈与本机／宿主 scope |
| T08 | NSH 焦点圈、嵌套 topmost Esc／Back、销毁 anchor、pointer capture 与系统屏幕阅读器 |
| T09 | NSH grid／Unicode／resize、bracketed paste／mouse／Shift、真实 PTY reap、exact locator restore 与远端背压 |
| T10 | TLS／公网认证、手机后台／凭据恢复、真实 provider、浏览器传输；本次仅认证 Unix socket + deterministic fixture |

B01–B05 的 service／consumer／本地持久化／原子事务定向证据继续单独记录，
不能用本表代替它们，也不把 Backend 前置工作合计成 NSH 实现百分比。
