# B2-L remaining: desktop activation and UI driver handoff

This note records the B2-L sub-steps a later bounded pass must complete. It
exists because the current pass delivered only the load-bearing core
(`LocalBackend` composition + its headless integration gate) and deliberately
did **not** perform the single-owner runtime handoff or activate the metadata
migration in the live desktop open path. The deferral was approved by the
supervisor; the subsequent B2-L recheck is expected to return REWORK for this
scope and that is a scope record, not a code defect.

**No in-scope defect fix was required.** The independent check
(`check-B2-L.json`) calls the landed composition sound and its single BLOCKER
"scope-not-met, external to checked sub-increment". Revalidated green on the
current tree: `cargo test -p minipi-backend` 212/0; `cargo test -p minipi-api -p
minipi-domain` 14/0 and 14/0; strict Clippy, `cargo fmt --check` and
`cargo check --workspace` all exit 0; `Cargo.lock` external source/checksum lines
byte-identical to base `8c659c5`; scoped source unchanged since the B2-L handoff
fingerprint.

## What is already in place (verified this pass)

- `crates/minipi-backend/src/backend.rs`: `LocalBackend` implements
  `minipi_api::Backend` by composing
  - the B1-E `RuntimeService<A>` (production `A = RuntimeSupervisor`),
  - the B1-M `FileServiceAdapter` and `WorkspaceRegistryAdapter`,
  - an `EventHub<BackendSnapshot, BackendEvent>` and two bounded `RequestQueue`s.
- `crates/minipi-backend/src/backend/tests.rs`: 11 headless integration tests.
- `crates/minipi-backend/src/lib.rs`: `pub mod backend;`.

Real command/query arms wired now: `Command::OpenSession`; `Query::{Registry,
Session, ResolveFile, ListDirectory, PreviewFile, LoadFile, StatFile,
RequestOutcome}`. All other arms return a typed `Unsupported` refusal rather
than a fabricated success. This is a legitimate partial contract: the trait
declaration is the frozen interface, and each wired arm performs real work.

## Remaining sub-step (a): desktop bootstrap + migration activation

Files/functions that must change, and the acceptance that proves each:

1. `crates/minipi-backend/src/persistence/` (B1-M) already exposes
   `migrate`/`load_activation`/`read_generation`/`paths_for_metadata_store` and
   `WorkspaceRegistryAdapter::{migrate_and_open, open_published}`. The desktop
   open path must call one of these to bring the split store online and to
   apply the preservation/quarantine + write-disable policy when an activated
   pair is invalid. Today only headless tests call it.
2. `crates/minipi-ui/src/ui/shell/persistence.rs::resolve_startup_metadata` and
   `AppView::apply_startup_metadata`: today they read `UiStateV3` and build a
   `SessionController` over `RuntimeSupervisor`. They must instead construct the
   `LocalBackend` (via `LocalBackend::new` + a desktop-owned worker thread),
   validate the activated `(backend-state-v1, client-state-v4)` pair (schema
   versions + backend identity) before hydration, and keep the original v3
   bytes and `drafts-v1` as the rollback input. Do not fall back to cwd for an
   unavailable selected workspace.
3. `crates/minipi-backend/src/app/services.rs` (`AppServices`): must own the
   `BackendId`, the `SplitStorePaths`, the activation manifest publication and
   the client persistence adapters (`FilesClientPersistence` /
   `SessionClientPersistence`) the feature handles will consume.
4. `apps/minipi-desktop/src/main.rs` and `crates/minipi-ui/src/app/bootstrap.rs`:
   wire the backend worker lifetime to the application, so backend work stays
   owned when a view subscription disappears.

Acceptance: interrupted migration, failed writes, repeated startup and
unavailable selected workspaces preserve the source and never partially hydrate;
the desktop runs the local policy (idle 5 s, stop 750 ms, settings 30 s,
coalescing 300 ms, finalization 2 s) unchanged.

## Remaining sub-step (b): replace UI `SessionController` drivers with the API adapter

Files/functions that must change:

1. `crates/minipi-ui/src/ui/sessions/controller.rs` and its submodules
   (`commands.rs`, `lifecycle.rs`, `opening.rs`, `projection.rs`, `runtime.rs`,
   `settings.rs`, `backend.rs`). The controller currently owns start/poll/stop
   scheduling and command receipts directly over a `SessionRuntime` trait. The
   handoff must map these onto `Backend::{command, query}` and the subscription,
   retaining the client projection/entities/presentation/drafts.
2. `crates/minipi-ui/src/ui/shell/close.rs` and
   `crates/minipi-ui/src/ui/workspace/switch.rs`: keep the staged
   prepare/approve/validate/cancel/commit ordering and the exact release
   receipts, now observed via the API `RuntimeLease` receipts rather than
   locally computed generations.
3. `crates/minipi-ui/src/ui/sessions/controller/tests/*` and
   `crates/minipi-ui/src/ui/app/tests/*`: every original assertion must be
   preserved and relocated to its new owner with an explicit test move
   inventory. Do not skip, delete or weaken any test, and do not manufacture
   backend state in place of a production event path.

To make `LocalBackend` cover these paths, the command/query arms still returning
`Unsupported` must be composed: `Command::{CreateSession, Prompt, RenameSession,
Settings, ClearQueue, StopWork, ReleaseSession, PrepareSessionClose,
CancelSessionClose, CommitSessionClose, RespondToExtension, SaveFile, registry
mutations, FlushPersistence}` and `Query::{DiscoverSessions, History, Settings,
ValidateWorkspaceRelease, WorkspaceReleaseProgress}`. Each must drive the real
B1-E/B1-M service operations, and the worker must publish `BackendEvent`s
through the hub (with the wake callback scheduling a frame, never mutating an
entity from a worker).

Acceptance: dormant opens, first-prompt argv capture, settings synchronization,
view entity identity, request receipts and the complete two-phase file/session
teardown pass the Rust/TestPlatform suite.

## Concurrent-session coordination

Another Pi session is editing this checkout for an unrelated UI-styling task and
owns: `crates/minipi-ui/src/theme.rs`, `crates/minipi-ui/src/ui/workspace/dock*`
(including `dock/skin.rs`, `dock/skin/`), `crates/minipi-ui/src/ui/sessions/panel*`,
`crates/minipi-ui/src/ui/sessions/sidebar.rs`, `crates/minipi-ui/src/ui/shell/layout.rs`,
`crates/minipi-ui/src/ui/workspace/navigator.rs`, `crates/minipi-i18n/**`,
`.trellis/spec/backend/ui-module-guidelines.md`, `.trellis/previews/**`.

The sub-step (b) swap touches `ui/sessions/controller*` (not owned by that
session) but the bootstrap in step (a) may need minimal reads/edits near
`ui/shell/*`. Coordinate by re-reading each such file immediately before
writing, making the smallest scoped edit, and never reverting the other
session's work. Cargo may block on the shared target lock while that session
runs `cargo test -p minipi-ui`; that serialization is expected.

## 追加要求（用户 2026-10-12 画面，源码中需要优先处理）

以下四项在用户指定的画面中列为最优先处理项。它们在当前 MAIN 工作树中已核实到具体位置；属于 sub-step (a)/(b) 与退出收尾的范围，是任务尚未完成的部分。

### 1. Terminal 关闭失败后缺少继续或重试路径

`crates/minipi-ui/src/ui/terminal.rs:186` 在 `shutdown_started` 为真时直接返回（`if self.terminal_ui.shutdown_started { return true; }`）。清理超时或 worker 失败后，错误分支只显示 banner，没有转换这个状态。只要相关 Terminal 仍在 registry 中，后续关闭请求就无法重新推进清理和最终保存，可能卡住退出。这是从控制流确认的问题，尚未通过专门的失败场景测试复现。

### 2. 退出过程仍有多段独立计时

Terminal 先等待启动任务完成，再创建自己的 3 秒 deadline（`crates/minipi-ui/src/ui/terminal.rs:220` `Instant::now() + Duration::from_secs(3)`）；之后持久化重新计算预算，Backend shutdown 又使用独立 timeout（`crates/minipi-backend/src/app/backend_host.rs:538` `shutdown(timeout)`，并在 `:550` 插入自己的 deadline）。慢启动等待也没有纳入 Terminal deadline。这个流程尚未满足任务要求的"整个最终退出过程共用一个 deadline"。涉及 Terminal 清理和 Backend 最终关闭。

### 3. 桌面 Session 执行权仍在旧 controller（接入缺口）

启动代码仍构造 `RuntimeSupervisor`，随后调用的是 `bind_typed_client`（生产路径仅有 `crates/minipi-ui/src/ui/shell/persistence.rs:384` → `crates/minipi-ui/src/ui/sessions/controller.rs:393`）；新增的 `bind_backend_authority`（`crates/minipi-ui/src/ui/sessions/controller/authority.rs:51`）目前只被测试引用，尚未由生产启动路径使用。普通 workspace 切换也仍然准备、停止和释放原 workspace 的 Session，再创建新 controller。因此，底层 owner 的测试通过，尚不能证明实际桌面已经实现"切走后 Agent 继续运行"。

### 4. workspace 初始加载占位尚未接入中心渲染（接入缺口）

`crates/minipi-ui/src/ui/shell/layout.rs` 在 `workspace_root.is_some()` 且存在 Dock 时就直接显示 Dock（`Some(area) if self.workspace.workspace_root.is_some()` 分支），没有等待所有初始恢复、catalog 和 history 加载完成。延迟恢复的 Session 仍可能先出现未就绪内容。

### 处理顺序

第 1、2 项（Terminal 重试 + 单一退出 deadline）与第 3、4 项（生产 bind + 加载占位）都属于 R2b1 之后的阶段；必须在 R2b1 孤立区冻结并根据同一根进行独立审查后，再在当前 MAIN 上按最小改动集成，保留既有 staging 与并发会话所拥有的文件。
