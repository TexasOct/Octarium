# Workspace, session tab and Files redesign

[Plan](README.md) · [Implementation gates](implement.md) · [Evidence](records.md)

**Status: proposal. Product decisions are confirmed; implementation and native acceptance are pending.**

## 1. Intent and governing boundaries

Make workspace creation a first-message action, expose frequent file operations,
and make navigation objects consistently manageable without changing execution
ownership. The user confirmed Q2–Q19 and replaced the initial Q1 recommendation
with deferred workspace creation. The replacement is authoritative throughout
this plan; project registration must not create an empty workspace.

Use [DESIGN](../../../DESIGN.md), the
[controls](../../spec/ui/ui-controls-contract.md) and
[layout](../../spec/ui/ui-layout-contract.md) contracts. The supplied Paseo image
is an interaction reference for the new-workspace page, not a feature list or a
replacement visual system. Work targets mounted NSH, not historical GPUI code.

Preserve these existing contracts:

- [First-prompt admission](../../spec/sessions/first-prompt-delivery-contract.md),
  [composer transitions](../../spec/sessions/session-composer-transitions-contract.md)
  and [stream controls](../../spec/sessions/session-stream-controls-contract.md).
- [Client preferences](../../spec/workspace/client-preference-persistence-contract.md),
  [workspace switching](../../spec/workspace/workspace-switch-contract.md) and
  [Dock snapshots](../../spec/workspace/workspace-dock-snapshot-contract.md).
- [File authority](../../spec/architecture/pi-rpc-gui-contract.md) and
  [file presentation](../../spec/ui/file-presentation-contract.md).

The worker/daemon owns real execution and filesystem effects. The client owns
unsent drafts, navigation, dialogs and view preferences. Views never substitute
labels, paths, process presence or output silence for authoritative identity or
execution receipts.

## 2. Current-source baseline

These findings describe the inspected working tree, not completed changes:

| Area | Existing seam / limitation |
| --- | --- |
| Add project | `apps/octarium-client/src/nsh/runtime/workspace.rs`, `Worker::add_project` currently registers a project and an empty workspace. The daemon/store project-registration operation itself need not create either a workspace or session. |
| Workspace/session creation | `RegisterWorkspace`, `CreateSession`, `CreateSessionInitialized` and `CreateSessionWithProjectAgent` exist; the last can atomically bind session membership/agent/project default, not create the workspace and deliver its first prompt. |
| Delivery recovery | IPC deduplication in `apps/octarium-daemon/src/ipc/ledger.rs` is bounded and in-memory. It does not provide a durable composite creation/send identity across reconnect or daemon restart. |
| Drafts | `SessionDraftPersistence` and `ComposerDrafts` require a real `SessionKey`. They cannot represent a pre-workspace draft by inventing a session key. |
| Terminal agents | Existing adapters support Claude Code, Codex, OpenCode and Pi launch/observation. The facade lacks a correlated first-prompt admission/acceptance port. PTY write acceptance is insufficient. |
| Naming | Project display metadata and workspace names are persisted separately from identity. Workspace naming provenance is absent. First-message fallback currently titles sessions, not workspaces. |
| Status | Native session and terminal-agent evidence already exists, but the sidebar lacks a workspace aggregate. Terminal runs are not entries in ordinary `session_ids`. |
| Host metadata | Backend ID and service epoch exist. Handshake identity has no discovered machine hostname; endpoint DNS/IP is not a substitute. |
| Files | Mounted toolbar only exposes Refresh through an ellipsis. Listing uses directories-first/name order and includes dotfiles. No general create/mkdir/rename/copy command is exposed. |
| File metadata/editor | Tree input already carries optional mtime/size, but visible projection drops them. Editors retain canonical buffers and drafts; there is no live rename/rekey/undo migration protocol. |
| Tabs/menus | Existing Split moves the selected tab into another pane; it never clones a session. The shell menu helper supports icon+label actions; no common naming input dialog is mounted. |

Some documentation still describes earlier migration checkpoints. In particular,
statements that NSH cannot register projects are stale relative to the inspected
client entrypoint. Reverify source before implementation and update only the
contracts/owner READMEs affected by an implemented slice.

## 3. New-workspace interaction and local drafts — Q1, Q9

### Entry and navigation

- Adding a project only validates/registers its directory and display metadata.
  It neither creates a workspace nor starts any session or process.
- Each project group exposes New workspace, including an empty project. A global
  New workspace action remains available in both grouping modes.
- These actions open a new-workspace draft page in the main area. After adding
  the first project, show that project and the draft composer instead of an
  empty conversation. Existing workspaces remain independently selectable.
- Default to the current project and its saved agent selection. With no project,
  the project chooser offers Add project. Creation cannot proceed without a
  valid registered project.
- The composer can select an existing project or add one, select Session agent
  versus Terminal agent, then select an available product. Model/thinking and
  other parameters are shown only when that product advertises them.
- Host identity is part of the selection model and has a layout extension point,
  but no host picker, remote connection workflow or enabled host switching ships
  in this scope. Do not reserve a large empty control in the layout.
- Keep the composer in the primary reading column, near the lower part of a tall
  empty page; short windows must retain selectors and Send without giant fixed
  spacers. Use existing Modern width, spacing and input recipes.

### Draft ownership

One unsent workspace draft belongs to each logical client window. It has a
stable client-only draft identity, selected backend/project, agent kind/product,
capability-validated settings, payload and revision. A window restoration key is
not an OS pointer or a fake backend/workspace/session ID.

Persist the draft locally off the engine thread. Navigation, project or agent
changes, window resize and client restart preserve the body. Product changes
revalidate parameters and payload capabilities; unsupported retained content is
explained, never silently dropped. Selecting an agent must not launch it.

Reuse composer editing, IME and payload rules where applicable, but keep its
pre-session identity and persistence separate from `session-drafts-v1`. Existing
attachment payloads remain immutable and capability-checked; screenshot-only
attachment import or other features are not added by this plan.

Send is an explicit action under the existing input policy. The Send control is
visible, single-admission and disabled during unsafe composition, invalid
selection, unsaved required draft state or an unresolved original operation.
This plan does not change existing keyboard submission policy.

## 4. First Send is a recoverable operation — Q10, Q11

### One original intent, multiple effects

There is no transaction capable of atomically committing registry persistence,
external process startup and external agent acceptance. Represent the user action
as a durable, correlated provisioning operation rather than a chain of fire-and-
forget UI commands. Conceptual states below are a design model, not claims of
existing enum or API names:

1. **Draft:** local only; no backend resources.
2. **Validating:** confirm durable payload revision, backend/project authority,
   product capabilities and known launch prerequisites; no creation on refusal.
3. **Provisioning:** persist the original operation identity and immutable
   payload association; create a placeholder workspace once, then acquire/bind
   the chosen ordinary session or terminal-agent run under that operation.
4. **Delivering:** transfer draft custody to the exact real destination and
   submit the first payload through that product's guarded delivery owner.
5. **Accepted:** a matching downstream acceptance receipt or adapter-proven native
   acceptance settles delivery. Transfer navigation only to the correlated
   destination; clear only the submitted draft revision/content, preserving any
   newer edits. The task is not yet completed.
6. **Failed / unknown:** keep the original payload, identities, receipts and
   recovery state. Distinguish proven refusal from an unobservable outcome.

Persist operation-to-workspace/session/run correlation before each irreversible
step. A stable operation ID survives reconnect/client restart; durable daemon
records correlate created resources and known outcomes. Do not rely on the
connection-origin/RequestId ledger alone. Scope records to authenticated client
and backend identity, apply bounded storage/payload limits, and retain unresolved
records rather than evicting them as if their effects never happened.

An uncertain external acceptance may be impossible to prove after a crash.
In that case the result remains unknown and blocks replay; durable bookkeeping
must not be marketed as exactly-once delivery across arbitrary native failures.
Reconciliation reads are permitted; automatic replay of business mutations is not.

### Failure behavior

- A definitive validation failure creates nothing and leaves the draft editable.
- Once a workspace exists, keep it if later startup/delivery fails; do not delete
  it automatically. It shows initializing, needs attention, failed or unknown as
  supported by evidence, with its original draft/recovery action reachable.
- Retry after a proven pre-acceptance failure reuses created resources when safe,
  with a new explicitly authorized attempt under the original correlation. It
  never blindly repeats a successful creation or an uncertain prompt.
- Authentication/setup waiting is visible. No readiness is inferred from a
  process, shell prompt, hook connection or byte-write acknowledgment alone.
- Double-clicks cannot acquire a second operation. Leaving the page does not
  cancel an admitted effect; late results cannot steal focus after the user
  navigates elsewhere. A pending intent is not silently retargeted by changing
  the visible project or agent.
- On reconnection, check the exact original operation and destination before any
  recovery action. Foreign service generations, expired evidence and mismatched
  native IDs fail closed.

### Session-agent branch

Reuse existing creation/membership/agent-default admission, native identity
persistence, history/settings fences and first-prompt owner. The pre-session
payload moves into the real session's durable draft only after its exact identity
is known. Keep an import/handoff receipt so a crash cannot clear both copies or
independently send both. Project default changes follow successful creation
semantics, not mere chooser interaction.

### Terminal-agent branch

Maintain terminal identity as a terminal/run identity, not an invented
`SessionKey`. Capability discovery must work before a workspace/run exists and
report installation/configuration and supported first-input behavior without
starting the product.

Add a product-specific first-input seam to the existing terminal adapter owner.
It must preserve payload, executable/storage authority, exact native identity,
run generation, private configuration and trusted hooks. Use documented product
startup/input APIs and native acceptance evidence verified against the actual
supported version; no guessed command-line flags, blind keystroke injection or
unrelated transcript-title heuristics.

Cover the currently adapted terminal products; no new products are in scope.
Only products with a reliable implemented first-input path are selectable for
Send. Unsupported/unavailable products show a reason. Disabling every terminal
product is not completion of the terminal-agent slice; adapter-specific real
launch/input evidence and any remaining exclusions must be recorded explicitly.

## 5. Names, aliases and migration — Q1, Q2, Q7, Q14, Q18

### Object semantics

- Project rename changes display metadata only, never the canonical project
  path, directory name or project ID.
- Workspace rename changes its presentation name only, never workspace identity
  or session membership. Use a name-specific, revision-fenced backend mutation;
  do not submit a stale full `WorkspaceDefinition` from a dialog and overwrite
  membership, ownership or another concurrent update.
- Ordinary session rename uses the existing guarded native rename operation
  where supported. It must not create another session or let rename bypass a
  held first prompt's admission fence.
- Terminal-agent tab rename uses a durable Octarium display alias when native
  rename is unsafe/unavailable. The alias is tied to verified retained native
  session/restore identity, not a title, PID or ephemeral terminal tab number.
  Do not modify third-party transcript/history files.
- User session names/aliases survive tab moves, reopening and restored layouts.
  Native title updates cannot overwrite an explicit user alias.

### Workspace one-shot naming

Use a placeholder New workspace, then New workspace 2, etc. under the existing
per-project name uniqueness rule when provisioning begins. Add explicit durable
naming provenance (placeholder / first-user-text / user / legacy-preserved), a
naming revision and a settled one-shot marker. These are proposed semantics,
not existing fields.

A qualified source is the first nonempty user text confirmed as accepted by any
associated user session, including an eligible terminal agent. It must belong
to the exact workspace and source session/run; rejected messages, draft changes,
assistant text, shell commands, native generated titles and readiness hooks are
not evidence.

Normalize controls/whitespace, merge line breaks, and take at most 32 visible
Unicode grapheme clusters for the base title. Respect the existing 256-byte
persisted name bound as well; never split a scalar/grapheme. Append a collision
suffix under the current per-project comparison rule, reducing the base if
needed to fit the storage limit. No extra model call is made.

A textless/image-only first message leaves the workspace eligible until the first
qualified text arrives. A terminal adapter lacking trustworthy accepted-user-text
evidence leaves the placeholder in place. Later messages, native renames and
completion events cannot change an already settled automatic name.

The backend serializes competing eligible events; the first admitted qualified
receipt wins, not a comparison of client wall clocks. An explicit user rename
atomically records user provenance and permanently closes auto naming. It wins
against a late or concurrently pending auto-title write. Repeated observer events
and restart cannot perform a second automatic rename.

### Shared naming dialog

Menus use Rename… to open an identity-bound dialog with the original name
prefilled and selected. Enter confirms when valid and not composing; Escape
cancels. Show length/empty/collision errors and actual asynchronous submission
failure. Do not rename optimistically before the matching successful receipt.

Reuse a small shared dialog recipe for session/project/workspace and Files,
while leaving validation, authority and effects with each feature owner. A
stale dialog or backend replacement cannot rename the newly selected object.
On close, restore focus to the trigger or an appropriate retained target.

## 6. Workspace activity and grouping — Q3, Q12, Q13

### Evidence and aggregation

The daemon/service owns the aggregate input inventory and evidence reduction;
the client projects the result. Include every associated user session whether
selected, visible or currently represented by an open tab. Terminal-agent
associations require explicit typed membership with stable native/restore
identity plus current service/run generation; do not overload ordinary session
IDs. Child agents contribute through the parent session, and ordinary shell
terminals do not count as agent tasks.

Retain latest trustworthy task outcome facts for dormant/reopened members where
needed, but do not persist Running as a restart-truth flag. Rebuild liveness
from current ownership and reconciliation; persisted evidence is fenced by task,
member and authority. Closing remains the existing real close/release protocol,
not a new hide-tab command. A successful view removal alone proves no task
outcome.

The aggregate contains one primary state plus independent running/attention/
error counts or equivalent concise indicators:

| Priority | State | Evidence rule |
| --- | --- | --- |
| 1 | Error | A current associated task has authoritative failure, or provisioning definitively failed. Keep a concurrent running indicator. |
| 2 | Needs attention | No failure, but an actual pending permission/input/setup decision exists. Generic waiting/silence is insufficient. |
| 3 | Running | Some task is starting, executing, retrying, compacting or stopping, and no higher-priority state applies. |
| 4 | Unknown / offline | No known active task or higher-priority state, but coverage/connection/outcome is insufficient to prove settlement. |
| 5a | Completed | Every participating latest task has authoritative successful settlement; idle alone or prompt acceptance is insufficient. |
| 5b | Idle | No task has run, or a participating latest task was explicitly stopped/interrupted without any current failure, attention or activity. |

Members without a task are neutral for successful settlement of other members;
an interrupted latest task prevents an all-success label. Ambiguous settlement
remains unknown rather than being relabeled success or cancellation. Ready,
process exit, a lost observation, clearing unread and closing a tab are not
success receipts. Reading a completed workspace does not change task outcome.

A valid new task for the same member supersedes that member's old failed-turn
status; historical errors remain readable. Do not clear independent connection,
persistence, history or uncertain-operation failures merely because execution
starts. Another member's current error continues to dominate.

### Navigation modes

- Default **By project**: registry project groups with stable identity, empty
  projects and project-local New workspace actions.
- **By status**: Error, Needs attention, Running, Unknown/offline, Completed,
  Idle groups in that order; omit empty status groups. Retain global New workspace.
- Workspace rows carry name, primary state, concurrent-running indication, and
  secondary project/host metadata. In By project, the group already supplies the
  project label; By status shows it on the row.
- Use a hostname/host icon and daemon display name, defaulting to server hostname.
  Secondary labels may truncate, but connection/task state cannot be hover-only.
  Tooltip/details expose the full project path and daemon identity.
- Within each group, sort by latest meaningful task activity, then a stable
  identity tie-breaker. Polls, view refreshes, title hydration and focus alone
  are not task activity. Sorting does not change backend registry order.
- Retain selection by complete workspace key. A state/group change reveals the
  selected object's new parent without restarting its session, stealing focus
  or replacing the retained content tree. Persist grouping choice and expansion
  state in client preferences, not backend workspace definitions.

## 7. Host and daemon metadata — Q8

Add negotiated server-reported hostname/display metadata to the appropriate
handshake/discovery path and immutable client projection. Keep existing stable
backend ID, service epoch and authenticated endpoint/pin semantics separate.
Neither hostname nor configured endpoint DNS/IP is a unique machine/daemon key.

The default daemon display label is the server hostname, with an unavailable
label when it cannot be obtained; never falsely label a remote daemon Local.
No OS username, home directory, secret or raw environment data is required.
Multiple daemons may have the same hostname. Workspace/member/clipboard/menu
keys remain scoped to complete backend/workspace/native identities.

Reserve selection/data interfaces for multiple hosts, but ship only the current
connection authority. Do not merge backend registries, enable a host switch,
change connection trust or add remote process management in this slice.

## 8. Session tabs and shared command surfaces — Q6, Q7, Q18, Q19

Every context-menu action targets the right-clicked identity without first
activating that tab or switching workspace. Capture an exact target and recheck
current authority/incarnation/admission when executing, not only when opening.

- Session tab menu: Rename…, Split left/right/up/down, plus applicable existing
  tab actions. Terminal-agent tabs expose rename/alias and the same valid layout
  actions. Existing file-specific semantics are not replaced with session rename.
- Split retains the current move-existing-tab behavior. Moving a sole tab moves
  its pane; splitting the workspace's only tab against itself is disabled.
  Width/pane minimums and composition pins still apply. New session is separate.
- Header menu retains equivalent actions for the active tab. Project/workspace
  rows offer the same icon+label style, Rename… and their applicable existing
  actions; project-local New workspace opens the draft page.
- Use existing shell menu machinery and standard NSH keyboard/focus semantics.
  Include platform context-menu/keyboard paths and explicit row actions when
  required for touch; right-click is an accelerator, not sole access.
- Modal labels, icons, disabled reasons, progress and errors use typed bilingual
  copy. Stable identity, no-replay and owner methods are shared across menu,
  toolbar and keyboard entrypoints; styling helpers do not own business state.

## 9. Files toolbar and resource operations — Q4, Q5, Q15–Q17, Q19

### Toolbar and tree projection

Expose one line in this order: sort icon+current field dropdown, ascending/
descending, Refresh, Show hidden, New file, New folder. Do not move these back
into an ellipsis. Extremely narrow/large-text presentation scrolls the row
horizontally with keyboard reachability rather than shrinking hit targets.

Support Name / Type / Modified time, directories first in both directions, and
a deterministic name/identity tie-breaker. Type is a filename/extension category,
not fabricated MIME information. Reuse existing mtime input; unavailable values
sort after known values. Default Name ascending and Show hidden enabled, preserving
current dotfile visibility. In the current supported filesystem, hidden means
dot-prefixed entries; do not claim unimplemented Windows hidden-attribute support.

Persist sort field/direction/hidden in client view preferences. Keep initial
scope application coherent during preference hydration and preserve other
preferences. Filtering/reordering does not recreate editors, lose tree expansion
or close an open hidden file. Refresh invalidates the root and relevant expanded
loads through the existing actor/watch owner; it is not filesystem polling or
implicit editor-content reload.

### Targeting and menu contents

Toolbar creation target: selected folder, selected file's parent, otherwise
project root. Row menu commands target that row even if it is not selected.
Empty-area/root menu uses the root.

| Command | Semantics |
| --- | --- |
| Open | File → guarded internal editor; folder → expand. System external open / Reveal in Finder are out of scope. |
| New file… / New folder… | Show naming dialog in the captured destination; create an empty file or directory. Open a created file internally; expand/select a created directory. |
| Rename… | Rename the actual directory entry within its parent, not only a tree caption. Project root is not a renameable tree item. |
| Copy / Paste | Copy filesystem resources inside this exact workspace, not file text or immediate duplication. Folder/background Paste targets the folder/root; a file target uses its parent. |
| Copy path | Copy daemon-resolved absolute path as local clipboard text. |
| Copy relative path | Copy a project-root-relative path as local clipboard text. |

New/rename names are one component, not arbitrary paths: reject empty, traversal,
absolute/separator forms, unsupported platform names and collisions as appropriate.
Create/rename never silently overwrite existing entries. Copy uses a descriptive
copy suffix before the extension, then numbers; it never overwrites or merges.

The resource clipboard stores an opaque source reference with complete workspace
identity and source-entry evidence, not an arbitrary client-supplied absolute path.
An invalidated source/authority requires recopy or explicit recovery. No cross-
workspace/daemon copying, cut/move, deletion or Finder resource interop is included.
Text-path clipboard operations are distinct from this resource clipboard.

### Filesystem authority and failure

Extend typed feature ports, IPC and daemon/store operations. No view or client
code enumerates/mutates the local filesystem as a shortcut. Capture source and
destination directory-entry identity separately from canonical editor identity;
otherwise renaming a symlink can accidentally rename its referent.

Apply existing pinned-root/verified-handle containment and no-follow mutation
policy to both ends. Reject traversal/escaping aliases and copying a directory
into itself/descendants. Recursive copy does not dereference symlinks: copy a
link entry only when its target remains verified within the project from both
source and destination; otherwise reject it explicitly. Unsupported entry kinds
must not be silently skipped. Bound recursion, resource use and payload sizes;
keep all filesystem work off the UI engine thread.

Use exclusive creation/collision checks and safe same-filesystem mutation where
supported, revalidating race-sensitive identities at effect time. Return typed
original operation outcomes. Prefer staging complete copies before publishing
the final destination; an exposed partial result must be identified honestly.
Never blindly retry an uncertain mutation; receipt/source/destination evidence
must distinguish not-started, completed and unknown results. A watch event is not
by itself a mutation receipt.

### Open editor safety during rename

For a file/folder rename, discover every affected retained editor in the client
workspace, including descendants and aliases. Preflight all affected documents
before committing close decisions. If composing, saving, conflicted or dirty,
use the real Save / Discard / Cancel close protocol and wait for its matching
receipts. Cancellation or failed save prevents the disk rename.

Safely close affected old-path hosts before the admitted rename. On success,
optionally reopen the active file at its mapped new path; on failure, leave a
recoverable old-path open route. Do not claim undo, cursor or dirty-buffer
migration. Unconfirmed edits must not be lost; explicitly discarded edits are
not silently resurrected. Other clients' external buffers use normal filesystem
conflict detection; this client cannot claim to have flushed them.

Copying a file copies its confirmed on-disk bytes, not another buffer's unsaved
text. Explain that distinction where a dirty source is involved.

## 10. Data placement and compatibility

| Data | Owner |
| --- | --- |
| Project/workspace display metadata and naming provenance/revision | Backend registry/domain/store |
| Durable provisioning identity, resource correlation and known receipts | Backend service/store, plus client-local payload custody |
| Pre-workspace drafts, stable draft/window identity, handoff proof | Client-local persistence; separate from backend runtime and real-session draft namespace |
| Terminal native association and durable user display alias | Backend typed association/metadata, fenced by verified native identity |
| Current task evidence and workspace aggregate | Service owner; persistence only for scoped historical outcome facts, not live flags |
| Grouping, disclosure, Files sort/hidden | Existing validated client preference coordinator |
| Hostname/display discovery | Daemon-reported metadata; client immutable projection |
| File operation effects and durable/retained outcomes | Daemon/store, never shell UI state |

Current documents use backend-state V1, client-state V4 and session-drafts-v1;
strict readers may deny unknown fields. Do not assume additive fields are
rollback-safe. Define explicit codec/version evolution, old-document defaults,
validation and supported compatibility before changing any writer.

- Preserve every existing project/workspace identity, membership, name, agent
  owner, session epoch, draft/import proof and unrelated preference.
- Existing workspace names migrate as legacy-preserved/auto-name-closed; do not
  unexpectedly retitle old workspaces on first observation after upgrade.
- New grouping/Files fields default to By project, Name ascending, Show hidden;
  missing host metadata is unavailable, not guessed.
- Do not persist client-only draft objects as backend workspaces or reinterpret
  terminal IDs as ordinary session IDs.
- New wire operations/metadata need coordinated schema/capability handling.
  Older services must refuse unsupported mutations safely. Document old-client /
  new-daemon, new-client / old-daemon and downgrade behavior rather than making
  malformed data look like an empty/default registry.
- Rebuild compatible client/daemon/supervisor artifacts together when required;
  do not terminate an old daemon or replay commands to force an upgrade.
- Logs contain bounded identities/state and diagnostics, not raw first-message
  bodies, copied file contents, private configuration or credential data.

## 11. Implementation ownership

Use current owner modules, splitting new cohesive production modules by filename
and declaring them with ordinary `mod foo;`. No test-only `#[path]` pattern for
production modules and no revival of retired UI crates.

| Owner | Primary existing entrypoints |
| --- | --- |
| Domain/API | `crates/domain/src/workspace/registry.rs`; `crates/api/src/commands.rs`, `crates/api/src/terminal_agents.rs`, `crates/api/src/files.rs` |
| Registry/persistence/files | `crates/store/src/workspaces/api.rs`; `crates/store/src/persistence/backend_state.rs`, `crates/store/src/persistence/client_state.rs`, `crates/store/src/persistence/session_drafts.rs`; `crates/store/src/files/service.rs` |
| Execution/evidence | `crates/service/src/session.rs`, `crates/service/src/prompt.rs`, `crates/service/src/terminal_agents.rs`; `crates/sessions/src/resource/routing.rs` |
| Terminal adapters | `crates/terminal-agents/src/lib.rs` and its product adapters; `crates/ui/ui-terminal/src/controller.rs` |
| Daemon/transport | `apps/octarium-daemon/src/backend/state.rs`, `apps/octarium-daemon/src/backend/pty.rs`, `apps/octarium-daemon/src/backend/files.rs`; `apps/octarium-daemon/src/ipc/dispatch.rs`; `crates/wire/src/file_access.rs`; `crates/protocol/src/handshake.rs` |
| Client orchestration | `apps/octarium-client/src/nsh/runtime/workspace.rs`, `apps/octarium-client/src/nsh/runtime/terminal.rs`, `apps/octarium-client/src/nsh/window/workspace.rs`, `apps/octarium-client/src/nsh/window/persistence.rs`; `apps/octarium-client/src/preferences.rs` |
| Client adapters/UI | `apps/octarium-client/src/ipc/control.rs`, `apps/octarium-client/src/ipc/files/tree.rs`, `apps/octarium-client/src/ipc/files/source.rs`; `apps/octarium-client/src/nsh/ui/shell/sidebar/model.rs`, `apps/octarium-client/src/nsh/ui/shell/sidebar.rs`, `apps/octarium-client/src/nsh/ui/shell/menu.rs`, `apps/octarium-client/src/nsh/ui/dock/tabs.rs` |
| Feature UI | `crates/ui/ui-sessions/src/composer/state.rs`, `crates/ui/ui-sessions/src/controller/drafts/composer.rs`; `crates/ui/ui-files/src/ports.rs`, `crates/ui/ui-files/src/browser.rs`, `crates/ui/ui-files/src/navigator/projection.rs`, `crates/ui/ui-files/src/view/files.rs` |
| Shared presentation | `crates/ui/ui-theme/src/design.rs` / `crates/ui/ui-theme/src/style.rs` and typed `crates/i18n` copy; keep effects out of style recipes |

Detailed stage dependencies and all blocking validation criteria live only in
[implement.md](implement.md). Actual execution receipts belong only in
[records.md](records.md); this proposal claims no compiled or native acceptance.
