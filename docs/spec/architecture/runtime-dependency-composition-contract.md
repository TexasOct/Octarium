# Runtime dependency composition contract

[Architecture contracts](README.md) · [Spec index](../README.md)

This document records a historical composition increment. Source ownership has
since moved: current entry points are [AppView](../../../crates/ui-app/src/app.rs)
and [client remote startup](../../../apps/octarium-client/src/app/startup/remote.rs),
with concrete runtime composition in [daemon agents](../../../apps/octarium-daemon/src/agents.rs).
Local process lifetime is composed through the [daemon manager](../../../crates/daemon-manager/README.md)
and independent [supervisor](../../../apps/octarium-supervisor/README.md);
control/workspace reconnections share a captured connector. Remote management,
platform login services and atomic stop/update remain deferred.
The former desktop package and client in-process startup fixtures are removed.
Current cross-boundary controls use real daemon processes from the independent
[client/daemon test package](../../../crates/client-daemon-tests/README.md).
The test inventory and results below describe the original source version.

## 1. Scope / Trigger

This contract covers the independently accepted runtime dependency composition
increment and asynchronous startup forwarding. Changes to injected construction,
candidate composition, recovery, or startup adoption must preserve these rules.
The bounded checker PASS accepts this increment only. Detached physical-worker
joining, idle/coherent typed owning/controller/composer/close/switch integration,
B2-L/L3/B3/B4/B5, native, installed-SDK, provider, remote, and whole-task acceptance
remain open. In the historical implementation below, the legacy controller
owned its own runtime supervisor; that is not the current daemon process owner.

## 2. Signatures

`RuntimeDependencies` is `Clone` and selectively re-exported through the backend
app facade. Its factory, reader, and `BoxedRuntimeAdapter` remain private.

```rust
pub fn new<F>(runtime_factory: F, offline_reader: OfflineReader) -> Self
where
    F: Fn() -> Box<dyn RuntimeAdapter> + Send + Sync + 'static;

pub type OfflineReader =
    Arc<dyn Fn(&Path) -> Result<OfflineSettings, String> + Send + Sync>;

// AppServices
pub fn from_config(config: StartupConfig) -> Self;
pub fn from_config_with_runtime_dependencies(
    config: StartupConfig,
    runtime_dependencies: RuntimeDependencies,
) -> Self;
pub fn open_backend(
    &self,
    workspace: Option<octarium_api::WorkspaceKey>,
) -> Result<LocalBackendHost, super::backend_host::HostError>;

// LocalBackendHost
pub fn open(
    metadata_store: &UiMetadataStore,
    draft_store: &DraftStore,
    workspace: Option<octarium_api::WorkspaceKey>,
) -> Result<Self, HostError>;
pub fn open_with_session_root_override(
    metadata_store: &UiMetadataStore,
    draft_store: &DraftStore,
    workspace: Option<octarium_api::WorkspaceKey>,
    session_root_override: Option<PathBuf>,
) -> Result<Self, HostError>;
pub fn open_with_runtime_dependencies(
    metadata_store: &UiMetadataStore,
    draft_store: &DraftStore,
    workspace: Option<octarium_api::WorkspaceKey>,
    session_root_override: Option<PathBuf>,
    runtime_dependencies: RuntimeDependencies,
) -> Result<Self, HostError>;
```

The private boxed delegate implements the existing `RuntimeAdapter` surface:

```rust
fn set_event_ready_wake(&mut self, wake: Option<EventReadyWake>);
fn status(&self, session_id: &SessionId) -> RuntimeStatus;
fn start_selected(
    &mut self,
    session_id: SessionId,
    workspace: &Path,
    session_root: &Path,
    session_file: Option<&Path>,
    selection: &RecordedSelection,
) -> anyhow::Result<u64>;
fn send_command(
    &mut self,
    session_id: &SessionId,
    command: serde_json::Value,
) -> Result<String, RuntimeCommandError>;
fn extension_response_typed(
    &mut self,
    session_id: &SessionId,
    response: ExtensionUiResponse,
) -> Result<(), RuntimeCommandError>;
fn stop(&mut self, session_id: &SessionId, timeout: Duration) -> RuntimeStopOutcome;
fn poll(&mut self) -> Vec<RuntimeEvent>;
```

Source: [dependency value and delegate](../../../crates/backend/src/app/backend_host/runtime_dependencies.rs),
[services](../../../crates/backend/src/app/services.rs),
[host](../../../crates/backend/src/app/backend_host.rs), and
[runtime trait](../../../crates/backend/src/sessions/service/adapter.rs).

## 3. Contracts

The factory is stored as `Arc<dyn Fn() -> Box<dyn RuntimeAdapter> + Send + Sync>`.
Cloning the value shares construction policy and the reader Arc. Calling the
private `runtime()` invokes the factory and wraps its fresh adapter; calling
`offline_reader()` clones the reader Arc. `Default` stores a closure for
`RuntimeSupervisor::new(RuntimeSupervisor::default_pi_path())` and the
`read_settings` reader without invoking either boundary during construction.
Existing default APIs continue to select this lazy production policy.

`StartupConfig.session_root_override: Option<PathBuf>` captures the resolved
session storage policy once at startup: `OCTARIUM_SESSION_DIR` when explicit,
otherwise `<data>/sessions`. Shared `octarium-paths` defaults data to
`$HOME/.octarium`; `OCTARIUM_UI_DATA_DIR` overrides that data directory.
`metadata_path: PathBuf` selects `<data>/ui-metadata.json`. AppServices shares
that actual store with its persistence coordinator and derives the legacy draft
store from the same metadata path. `open_backend` forwards captured dependencies
and the resolved root without rereading the environment.

The host owns service identity allocation, per-target root resolution, and
`WorkerSpawner::threaded()`. Genuine initial, candidate, and recovery composition
with `factory: None` clones the captured policy and creates fresh scoped service
identities. A genuine `workspace: None` invokes neither injected boundary,
allocates no scoped runtime service, and substitutes no cwd. Preserve the client
session-draft Arc and existing persistence, preference targets, and stores.

All seven boxed methods forward their arguments and results unchanged. Wake
registration/removal, selected start paths and selection, command JSON and
receipt, dedicated typed extension response, stop timeout and outcome, and
already-normalized poll events retain their existing semantics. The wrapper
adds no ordinary receipt to extension delivery and performs no error conversion.

The existing host state machine owns admission, validation, exact release,
fencing, draining, candidate cleanup, recovery, retained failures, and immutable
deadlines. Injecting dependencies cannot bypass target validation, preparation,
physical outgoing/candidate join proofs, or cleanup refusal. This increment does
not establish a new detached-worker joining guarantee.

The historical startup route for this increment was `AppServices -> AppView::with_services ->
SavedUiState -> apply_startup_metadata`. `SavedUiState` captures dependencies
before asynchronous startup. Adoption uses `StartupMetadataResult.metadata_store`,
the captured root policy, and `saved.runtime_dependencies.clone()`. A stale
request or active/pending workspace switch returns before adoption. The
`test_with_services` constructor enters production `with_services`; an isolated
old helper would not prove this route. Original source locations were the former
`crates/ui/src/ui/app.rs` and `crates/ui/src/ui/shell/persistence.rs`; their
surviving owners are `crates/ui-app/src/app.rs` and
`crates/ui-app/src/persistence.rs` (dock-close flush in
`crates/ui-app/src/app/native.rs`).

## 4. Validation & Error Matrix

| Condition | Required result and owner |
| --- | --- |
| Construct/clone defaults or AppServices | No factory or reader invocation; retain configured stores and raw policy. |
| Genuine None or invalid target | Neither injected boundary runs; None creates no scoped service, invalid target retains host validation errors. |
| Scoped initial/candidate/recovery composition | Fresh host service identity and adapter; reader receives the actual target root when catalog work requests it. |
| Stale startup request or active/pending switch | Return before adopting the startup result or constructing its host. |
| Selected start fails | Preserve the adapter's `anyhow::Result<u64>` error and successful generation unchanged. |
| Ordinary command or typed extension rejects | Preserve `NotRunning { session_id }`, `Backpressure { session_id, capacity }`, `Disconnected { session_id }`, `Stopping { session_id }`, and `InvalidCommand` unchanged. |
| Offline reader fails | Preserve its `Result<OfflineSettings, String>` at the reader boundary; existing catalog/API ownership handles delivery. |
| Stop returns | Forward the exact timeout and `Stopped { session_id, generation, code }`, `Forced { session_id, generation, code }`, `TimedOut { session_id, generation }`, or `NotRunning { session_id }`. |
| Candidate cleanup/join fails | Retain existing host error and deadline; recovery follows existing ownership checks and uses fresh composition. |

## 5. Good/Base/Bad Cases

- Good: Supply deterministic adapters/readers, open a real scoped host, request
  its public Backend catalog, rebind, and verify fresh identities, exact roots,
  release ordering, and the shared draft Arc.
- Base: Use default constructors; closure capture remains lazy and the existing
  host/controller ownership and threaded spawner remain in force.
- Bad: Compose None from cwd, eagerly read the SDK during construction, replace
  stores during startup, reuse a retired service identity, or convert typed
  extension errors into ordinary command receipts.

## 6. Tests Required

The seven additive controls assert the production route and forwarding:

| Existing control | Assertion points |
| --- | --- |
| `production_initial_candidate_and_rebound_keep_policy_roots_identities_and_release` | Actual initial/candidate/rebound composition, exact roots and fresh identities, release ordering, retained draft Arc. |
| `none_and_invalid_targets_invoke_neither_boundary_and_defaults_are_lazy` | Zero factory/reader calls for None and invalid targets; defaults are lazy. |
| `production_recovery_uses_fresh_adapter_after_actual_failed_candidate_join` | Real failed candidate join, retained ownership/error, fresh recovery adapter. |
| `boxed_delegate_preserves_every_payload_wake_receipt_and_error_category` | Every method, wake, payload, generation/receipt, command-error category, typed extension path, stop timeout/outcome, and normalized event. |
| `services_keep_lazy_dependencies_and_forward_them_to_actual_scoped_host` | Lazy AppServices, original stores/raw override, actual scoped host and public catalog. |
| `stock_root_async_startup_forwards_dependencies_to_public_backend_catalog` | Initialized GPUI Kit stock Root, production asynchronous adoption, actual result metadata store and saved dependencies, public Backend catalog. |
| `stock_root_async_none_invokes_neither_supplied_boundary` | Asynchronous None startup invokes neither supplied boundary. |

Controls live in [host binding tests](../../../crates/backend/src/app/backend_host/binding/tests/runtime_dependencies.rs),
[services tests](../../../crates/backend/src/app/services/tests/runtime_dependencies.rs),
and the former `crates/ui/src/ui/app/runtime_dependencies_tests.rs` from the
retired package.
Current related controls are in [UI startup controls](../../../crates/ui-app/src/app/tests/startup_controls.rs)
and [remote client startup controls](../../../crates/client-daemon-tests/tests/client_startup.rs);
these links do not imply preservation of the two original `stock_root_async_*` tests.
The sole insertion in `binding/tests.rs::stepped_fixture` is the lazy
`runtime_dependencies` field. Reversing only that insertion reconstructs the
entire original binding test file, including the original 124-line helper,
`factory: None`, workers, assertions, and deadlines.

The accepted independent executions are Backend436/API20/UI646/architecture12,
1,114 distinct cases counted once. Strict Clippy, eleven-path read-only rustfmt,
and whitespace each retain exit0. Documentation reuses these original receipts;
it executes no tests. Writer executions, predecessor BLOCKED reports, interrupted
UI attempts, HTTP/2, tooling, coverage, and schema failures remain separate.
Retain the `block v0.1.6` future-incompatibility notice. The frozen inventory
contains 6,478 inputs and 6,571 retained copies; it is not an exact compile graph.
Unchanged Python helper strings and tempfile callers retain exact hash/full-mode
and body certificates, including supplemental setup coverage separate from the
old incomplete range. This documentation stage authorizes no Python execution.
Report identity and historical limits are recorded in the
[task acceptance record](../../../.archive/10-04-extract-backend-capabilities/research/runtime-dependencies-composition-contract.md#independent-bounded-composition-acceptance).

## 7. Wrong vs Correct

Wrong: Rebuild default dependencies inside `apply_startup_metadata`, open against
a replacement store, or construct a scoped host for None using cwd.

Correct: Capture dependencies in SavedUiState before startup, use the result's
actual metadata store and `saved.runtime_dependencies.clone()` during guarded
adoption, and let the host retain raw root policy and genuine None behavior.
Preserve [workspace switching](../workspace/workspace-switch-contract.md) and
[UI ownership](../ui/ui-module-guidelines.md).
