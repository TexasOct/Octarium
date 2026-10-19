# Panel and Window Hosting Framework

## Status

Approved for implementation, 2026-10-18 (“直接开始”). Window scope A and full existing
Dock-page adoption are confirmed (D1/D2 in `prd.md`). The user also requires the
authoritative target tree and migration map in `implement.md` (D3). Public names
below are the reviewed v1 contract; C1 is active under its execution contract.

## Architecture

Introduce one substantive `minipi-ui-framework` crate. Reuse Kit's Dock engine
and project-owned appearance. Its direct production dependencies are GPUI Kit,
shared `minipi-ui`, neutral `minipi-domain` layout values and `serde_json`.

```text
Desktop composition / Application UI
  | registers feature factories, supplies scoped policies and persistence
  v
Feature UI crates -----> UI hosting framework -----> shared UI / GPUI Kit
                         ^
                         |
                 Workspace UI / Shell UI
```

The framework must not depend on feature UI, Application UI, Workspace UI or
Shell UI. Its shared UI dependency must not introduce a reverse edge. Business
identities may be adapted by composition; the generic host does not match
Session/File/Terminal enum variants. Existing leaf features may continue using
their public service contracts independently of this hosting interface.

The previous B5 plan assigns generic Dock code to Workspace UI. This proposal
refines that ownership: reusable hosting moves down to the framework; project
and workspace navigation, scope selection and legacy snapshot adaptation remain
above it. Adoption requires an explicit migration map coordinated with B5.

The canonical target file tree, phase/path owners, source-to-destination mapping
and retirement conditions are in [implement.md](./implement.md#target-file-tree).
Do not independently redefine that tree in child tasks.

## Concepts and Contracts

| Concept | Responsibility | Excluded authority |
| --- | --- | --- |
| Content View | Feature rendering and local view state, implemented with GPUI | Host placement and global shutdown |
| Panel | Dock presentation, stable logical key, focus and activation hooks | Canonical runtime/file ownership |
| Panel registration | Kind/factory/capabilities and restoration codec supplied by callers | Hard-coded business-kind dispatch |
| Dock host | Retained registrations, live Kit layout, select/insert/remove and pending slots | Resource acquisition policy |
| Window host | Native window/root installation, window-local services and close interception | Application-wide quit authority |
| Layout adapter | Convert/capture/restore presentation state through accepted persisted values | A second live layout tree or writer |

Start with the smallest contract needed by real consumers. Use defaults or a
standard Panel wrapper for simple pages, with optional close/restore capabilities.
Do not require every page to implement unused persistence or asynchronous work.
Do not introduce a universal controller/state container or a plugin ABI.

### Public v1 interface

| Public concept | Interface callers use | Hidden implementation |
| --- | --- | --- |
| `PanelKind`, `PanelKey` | Declare kind and bounded resource-local identity | No matching on business enums inside framework |
| `PanelRegistration` | Supply retained content, key, presentation and optional close/restore capabilities | Kit Panel/PanelHandle adaptation and exact instance capture |
| `PanelPresentation` | Provide current title/tab name, optional toolbar/menu and activation notifications | Stock renderer integration; no duplicated page state |
| `PanelRegistry` | Register a kind's codec/factory once; reject conflicting claims | Factory lookup, restored-key preflight and instance deduplication |
| `DockHost` | Adopt/register an instance, open/select, request close, capture/restore | One retained DockArea, placement, pending slots and revalidation |
| `CloseRequest`, `CloseResolution` | Resolve an original request as pending, accepted, cancelled or refused | Request/instance fences and repeated-action suppression |
| `WindowHost`, `WindowSpec` | Construct a normal Root-hosted window; bind window close policy | Root setup, window-local interception and retained close state |
| Snapshot conversion functions | Convert accepted neutral Dock values and Kit wire values | Lossless field/variant mapping, not a second live layout |

These define behavior, not unverified upstream API overloads. Keep the exported
surface on `lib.rs`; implementation submodules are private unless a documented
caller needs them. A simple page supplies an existing GPUI Render/Focusable
entity and metadata to a standard registration builder. Advanced pages provide
title/menu/activation hooks through presentation adapters. Existing Kit Panel
implementations can be adapted behind the same registration, without a second
registry or a second product close path. Only this crate needs to understand the
Kit Dock handle mechanics.

Restore capability is optional. Factories take an original validated leaf and
injected acquisition context, then yield a retained registration, a correlated
pending request, or an explicit unavailable/error outcome. Opening the same
scoped key focuses its retained instance; existing pages keep one instance per
logical key. Multiple roots in tests use distinct host scopes.

### Identity

Keep separate:

1. Registered kind identity (namespaced and stable across releases).
2. Resource/page logical key inside an opaque original host scope.
3. Exact mounted entity/registration identity for asynchronous operations.
4. Request identity for a pending restore or close.

Backend/workspace bindings are supplied by their actual owner. A display key or
caller-supplied string never grants command authority. Factory/registry keys
must reject duplicate kind registration deterministically. Page instances use
their declared deduplication policy within scope; one existing resource can
retain one view or support separate views only when explicitly declared.

The existing `WorkspaceTabKey` and `WorkspacePanelPayload` remain legacy
compatibility types outside the generic host. Each feature's `host.rs` maps its
existing resource identity and legacy leaf to the framework contract. Preserve
the persisted `panel_name`, `children` and `info` shapes. New kinds use the
existing bounded future-kind envelope, as specified in
[codec compatibility](./research/codec-compatibility.md); no new domain business
enum member or arbitrary persisted state object is required.

The v1 live host, registry and close protocol use concrete `PanelKey` identities;
they are not parameterized by a caller's business key type. Injected persisted
legacy and future-kind codecs yield the same scoped representation within one
host. Consumers directly retain and resolve original framework requests with all
exact-instance/request/scope fences. D4 supersedes the earlier permission for a
Workspace compatibility facade: no legacy host API/request wrapper is required
or maintained. Generic content builders/private implementation helpers remain
allowed. See the [current migration decision](../10-18-ui-host-panel-core/research/core-migration-no-compat.md).

### Registration and restoration

```text
Feature/application registers a kind and factory
  -> open or restore request with original host scope
  -> resolve existing retained instance, or create a pending saved slot
  -> factory obtains content through the original feature owner
  -> revalidate scope/request/slot before adopting completion
  -> replace the exact slot in the current live tree
```

The host preserves user changes made during loading. Closing/replacing a slot
invalidates its pending adoption, with the original owner settling any admitted
resource work. Unknown kinds preserve their complete raw saved leaf; failures
render actionable state with retry/close policy. Invalid layout/duplicate keys
must fail before mutation. Unknown payload equality never implies view identity.

### Close and lifecycle

```text
Captured close request
  -> feature/application admission and optional user decision
  -> pending original operation, cancellation or refusal
  -> accepted settlement for that same target
  -> verify scope + exact current registration
  -> remove layout registration
```

The framework owns the generic close request protocol, pending UI suppression
and exact-target checks. Feature/application policies own dirty-file choices,
runtime stop/release, terminal cleanup and persistence. A view-only Subagent
close remains view-only. Tab movement preserves an original close target;
replacement/removal invalidates it. Repeated actions must not duplicate work.

Activation is per displayed Dock group. Keyboard focus is window-local. Hidden
or detached content is not proof of a stopped resource. Application shutdown
aggregates original feature owners and their retained obligations under the
existing deadline; the framework must not start a competing finalizer.

### Window hosting — confirmed scope A

D1 fixes this delivery to a real shared native Window/Root construction and close
interface, adopted by the existing main window. Isolated TestPlatform fixtures
verify secondary construction, independent focus/overlay state, and pending,
cancelled and accepted close callbacks. Production Open in new window, Dock
detach/return and multi-window restart restoration are outside this task.

Settings remains a Root-hosted dialog. Sidebars and dialogs consume the correct
window-local facilities without being forced into a Dock Panel interface.

Window construction must initialize Kit/plugins before Root construction and
retain the supplied Window in window-bearing callbacks. Platform chrome remains
consistent with the current macOS/Windows/Linux contract. Window-local overlay,
focus and close state must not leak across roots.

## Migration and Compatibility

Establish the framework with existing behavior, adapt Session and Terminal as
real consumers, then migrate File, Subagents and individual Agent/child Stream.
Each page adopts the framework directly. Do not adapt awaiting pages through old
Workspace host APIs. Their original implementations may remain during staged
migration; retirement follows the last real caller, and final acceptance still
requires a single framework-owned registry/restore/close engine. Keep original
behavior tests available until their equivalent assertions move to the new path.
Keep resource state/controllers in their feature crates. Workspace retains its
navigation and application scope. Shell retains its layout/chrome presentation;
shared native-window plumbing can move only after the lifecycle interface is
proven. Application UI remains the business coordinator; Desktop injects concrete
adapters and persistence authority.

Preserve all existing valid saved layouts, unknown leaves and current external
dependency resolution. Keep original behavior tests and move them with their
real owners, adding cross-host assertions only for the approved Window scope.
Feature internals, backend behavior, File preview/Git functionality and
child-Stream product changes keep their owning tasks. Adapter work for an
existing retained File editor must not become a new editor implementation or an
expansion of preview/Git scope.

The current bootstrap still refers to an unexported Workspace application path.
Record this as observed incomplete assembly, without claiming compiler evidence.
At execution entry, preserve the actual live B5 delivery and classify failures.
The Window child owns launch/Root wiring needed for its real public host; the
adoption child owns feature registration/placement wiring needed for D2. Backend
service repairs and unrelated feature acceptance stay with B5. No existing task
status or historical receipt is changed to imply acceptance of those repairs.

## Validation and Rollback

- Test new-page admission through the public interface and application registry.
- Test real painted controls for activation, focus, menus and close decisions.
- Exercise late restore, changed layout, stale close, duplicate opens and unknown
  kinds with original resource/instance identities.
- Assert dependency direction and GPUI-free headless graphs.
- Preserve legacy wire fixtures and client writer authority.
- Separate virtual-window results from actual OS chrome and desktop evidence.
- Use per-stage source/test mappings; roll back only task-owned edits. Do not
  restore from HEAD over the substantial existing dirty tree.

## Planning Review Gate

Product scope is converged. Execution entry must still capture live inputs,
confirm source handoff and read complete applicable guidelines. These are
technical execution checks, not unresolved product choices. The user's later
explicit approval of the final summary satisfied this gate; C1 is now active.
