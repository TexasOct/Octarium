# Daemon 持久化会话名称（B1/B2/B3）

用户改名与 agent 解耦：名称由 daemon 存储，native/history 观察只能 seed，不能覆盖。
本计划拆成三个可并行、文件所有权互不重叠的批次；UI 收口（S5/S6）另行推进。

## 文件所有权（避免与其他 session 冲突）

| 批次 | 拥有这些路径 | 不碰 |
| --- | --- | --- |
| B1 store | `crates/store/src/persistence/state/backend_state.rs`、`.../backend_state/codec.rs`、`crates/store/src/workspaces/api/sessions.rs`、对应 tests | service / client / ui |
| B2 service | `crates/service/src/backend/session.rs`、`session/admission.rs`、`lifecycle/opening/{start,complete}.rs`、`crates/sessions/src/resource/{state,routing}.rs`、对应 tests | store / client / ui |
| B3 client | `apps/octarium-client/src/runtime/session/naming.rs`、`runtime/rename.rs`（含 tests）、`nsh/window/rename.rs` 的 `SessionCapture` 用法 | `nsh/ui/dock/tabs/**`、`ui/**` |
| 收尾（B3 最后一步，S5 之后） | `nsh/ui/dock/tabs/commands.rs` 的 agent 门禁一行 | 其它 tabs 文件 |

B1、B2 可同时开工（B2 依赖 B1 的新 API 时先按接口写、后编译）；B3 可先改 runtime 侧，
唯一冲突点是 `tabs/commands.rs`，等 S5 落地后由 B3 owner rebase 再删门禁。

## B1：store 持久字段与迁移

1. `BackendStateV6` 更名 `BackendStateV7`，`BACKEND_STATE_VERSION = 7`；保留
   `BackendStateV2..=V6` 别名指向新结构。
2. 新字段 `session_titles: HashMap<SessionId, String>`，
   `#[serde(default, skip_serializing_if = "HashMap::is_empty")]`，`new()` 初始化为空。
3. `codec.rs` 增加 `6 =>` 升级分支：按新结构解析 v6 文档（无该字段）并把 `version`
   置为 7；否则既有 v6 文档会被判 `UnsupportedVersion`。
4. `validate()` 增加 `validate_session_titles`：会话仍在 `session_epochs`、标题 trim 后非空、
   ≤256 字节、无控制字符；`mutate` 归一化时随 membership 变更 prune。
5. API：`set_session_title(&self, id, Option<String>) -> Result<CommandResult>`
   （`mutate_inner`；相同值 `RegistryMutation::Unchanged`）与
   `session_title(&self, id) -> Result<Option<String>>`；新增
   `BackendStateError::InvalidSessionTitle` 并映射到 `InvalidInput`。

验收：`cargo ck -p octarium-store`；`cargo nextest run -p octarium-store --lib`（编解码、
v6→v7 升级、标题校验与 prune）。

## B2：service 放宽并落实优先级

1. `backend/session.rs::set_session_title`：删除 “dormant + 无 pending history” 前置条件；
   先 `registry.set_session_title` 持久化，再 `resource.set_user_title(name)`、更新 catalog
   summary、`publish_session`，返回 registry revision。
2. `SessionResource` 增加 `user_title: Option<String>`：
   `set_user_title` 同时写 summary；`set_observed_name` 仅在 `user_title.is_none()` 时生效。
   `crates/sessions/src/resource/routing.rs` 的 `SessionInfoChanged` 与
   `lifecycle/opening/complete.rs` 的 `HistoryEffect::SessionName` 改调 `set_observed_name`。
3. 准入（`session/admission.rs::retain_session_initialized`）先查 durable title，有则覆盖
   summary 并 `set_user_title`；发现合并（`lifecycle/opening/start.rs::merge_catalog_sessions`）
   同样用 durable title 覆盖 `saved.summary.name`。
4. 同步 `crates/service/src/backend/tests/rename*`：dormant-only 断言改为任意 retained，
   并补“native 标题更新不覆盖用户命名”。

验收：`cargo ck -p octarium-service`；`cargo nextest run -p octarium-service --lib rename`；
`cargo nextest run -p octarium-sessions --lib`。

## B3：client 改发 SetSessionTitle

1. `runtime/session/naming.rs`：删除 `SessionCapture.agent` 与
   `matches!(agent, "pi"|"codex"|"claude")`、`settings_agent` 门禁；`rename()` 改发
   `Command::SetSessionTitle { session, name: Some(name) }`，校验复用
   `octarium_ui_sessions::tab::validate_session_title`。
2. `nsh/window/rename.rs::session_current` 与 `runtime/rename/tests.rs` 的构造同步去掉 agent。
3. `runtime/rename.rs`：确认 `session_phase` 覆盖 `Applied/Rejected/Unknown`，ticket 轮询沿用
   现有 `CommandResult` 路径。
4. S5 落地后，删除 `nsh/ui/dock/tabs/commands.rs` 中 `settings_agent.clone()?` 的 rename 门禁。

验收：`cargo ck -p octarium-client`；
`cargo nextest run -p octarium-client --lib nsh::ui::shell::naming`、
`--lib nsh::ui::dock`（S5 之后）。

## 端到端验收

- ACP 会话、运行中会话均可改名；`SetSessionTitle` 不再要求 agent 能力。
- daemon 重启后名称保留；native `SessionInfoChanged` 与历史 `SessionName` 不覆盖用户命名。
- store 旧 v6 文档可无损升级；新文档版本 7。
