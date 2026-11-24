# ui-terminal — the Terminal feature

[Surfaces](../../docs/code-index/surfaces/README.md) · [Code index](../../docs/code-index/README.md)

`octarium-ui-terminal` owns terminal observation end to end: the VT emulator
and its observer thread, explicit launch/attach/close custody, applied-input
completions and pointer custody, key/paste/mouse encoding, frame capture, the
original launch settlement and, on macOS, the NSH terminal leaf with its
retained AppKit grid. The daemon owns the process. The client adapts its daemon
PTY lane to this crate's one I/O seam ([`pty`](src/pty.rs)) in
`apps/octarium-client/src/ipc/pty/terminal.rs`; no Wire value appears here.

Read here for terminal launch/close receipts, generation fences, parser
reset/prelude rules, input encoding, frame capture or the grid protocol.

- [Manifest](Cargo.toml): NSH, AppKit and localization edges are macOS-only, for `view`
- [Facade](src/lib.rs): `controller`, `focus`, `frame`, `input_protocol`, `palette`,
  `pty`, `runtime`, `settlement`, `view` (macOS)
- [Terminal/Dock contract](../../docs/spec/workspace/workspace-dock-snapshot-contract.md#terminal-tabs-and-retained-ptys)

## Module groups

| Group / source | Responsibility |
| --- | --- |
| [pty.rs](src/pty.rs) | The one PTY I/O seam: `Pty` (mapped cursor, nonblocking output/wake/parsed credit, split control; legacy read for fixtures) and `PtyOpen` (open a named terminal, attach an id), with `PtyRead`/`PtyStatus` in this crate's terms |
| [controller.rs](src/controller.rs), [controller/](src/controller/) | `TerminalController`: explicit launch/attach custody for event-driven PTYs with receipts retained verbatim and fenced by generation, a bounded command queue and `TerminalView` publication. `control` applies an accepted command to the runtime it already holds; `lifecycle` owns the one launch attempt and the one close settlement; `observation` folds runtime state into the published snapshot; `runtime` owns the emulator and the daemon PTY (parser, gap reset and fresh prelude, bounded parse turns, replies drained outside the emulator lock, sync deadline/EOF flush, resize adopted only after the remote succeeds, close attempted once), with `runtime::control` for the bounded input queue and `runtime::observe` for the bounded parse turn; `operation` carries applied-input completions; `pointer` holds remote pointer custody; `wait` is the coalesced wake |
| [view.rs](src/view.rs), [view/](src/view/) | macOS: the retained terminal leaf (`TerminalLeaf`), header-free body/tab state (`TerminalPageCopy`, `TerminalPageText`) split into shell-facing decisions (`body::actions`) and the body itself (`body::render`), official terminal-agent marks (`agent_icon`), `observation` as the bounded input/geometry boundary between controller and grid (it owns no process, PTY, emulator or AppKit surface), the bounded grid protocol, and the retained AppKit grid (`appkit`, with `draw`/`input`/`text`; `register`, `COMPONENT`). Mounting only observes; explicit open/validated restore admits launch once, confirmed Close acts |
| [view/tab.rs](src/view/tab.rs), [view/page.rs](src/view/page.rs) | macOS: terminal title, close label, accessible status and agent presentation plus body copy. The client supplies locale and exact binding identity and keeps placement, close and window focus authority |
| [focus.rs](src/focus.rs) | One explicit terminal focus handoff: wait for the command's exact popup exit, expire after three ready seconds, and consume only when focus is observed. The client supplies popup observations and all window/placement/IME guards and owns the focus registry |
| [input_protocol](src/input_protocol.rs) | Toolkit-neutral key, paste and mouse encoding driven by Alacritty modes |
| [frame.rs](src/frame.rs) | Owned visible-grid capture from the emulator, consumed after the lock is released |
| [palette.rs](src/palette.rs) | Emulator default colors and color-request replies |
| [settlement.rs](src/settlement.rs) | Original launch result ownership independent of a dropped view |
| [runtime.rs](src/runtime.rs) | `TerminalSize`, `TerminalStartError` and the `TerminalFactory`/`TerminalRuntime` traits the settlement is still generic over |

## Rules that must not change

- Dropping an observation detaches; only an explicit close ends the daemon
  process, and that close is attempted once with its receipt kept verbatim.
- A gap resets the parser; a fresh parser consumes the replay prelude first,
  and synthesized bytes never advance the remote cursor.
- Input is bounded and never replayed; a saturated queue refuses.
- Agent metadata changes never dirty the emulator or recapture the grid.
- Hidden terminals keep parsing output and observing original operation receipts,
  but defer visible-grid capture until display is active again. A show captures
  pending screen changes even when no additional PTY bytes arrive.

## Binary output and parser progress

The controller, mounted view and ordered control queue run as tasks on the
shared background executor. The VT observer keeps its dedicated parsing
thread. Client Unix socket readers and PTY writers share a separate I/O
executor so NSH or synchronous business operations cannot stall socket drains.

Production observers use nonblocking `try_pull`, a registered wake and asynchronous
`parsed(next)` credit. Socket receipt and dequeue do not return credit. Progress
is fed bytes minus VTE synchronized pending bytes; prelude is excluded, and gap
resets discard old pending bytes explicitly. Parse subchunks are at most 4 KiB;
128 KiB synchronized pressure flush and the 150 ms deadline prevent a 256 KiB
window deadlock. VTE replay is nonpreemptible; no two-millisecond bound is claimed.
User input and VT replies share an eight-item ordered writer FIFO; replies have
a 64 KiB staging limit and never perform blocking RPC under the parser lock.
Full FIFO waits preserve parsed credit and sync deadlines. EOF flushes sync and
waits for the reply drain receipt before publishing exit; late metadata still
arrives without read polling. Each VTE parser also reserves a 2 MiB sync Vec:
credit limits are not a per-terminal RSS cap.

## Frame transport and display demand

`TerminalLeaf::with_visibility` binds shell visibility to controller capture and
host conversion. Observation cleanup withdraws display demand without closing
or disposing the retained controller. Workspace navigation retains the original
controller, PTY opener and acquired workspace lease; a new observation can reuse
that owner without launching another shell. Physical PTYs have no new count cap,
but binary output grants/observers are limited to 128 globally and 96 per origin;
excess observation is refused, not silently evicted. The client prunes only
confirmed-retired bindings; pending and Unknown operation
custody is never evicted. Each logical terminal has its own retained native host and
placement; moving one does not move its siblings. Output, queue and replay byte
bounds remain enforced independently of terminal count.

The native property carries only a `{mount, sequence, generation}` notification.
A process-local, revocable mailbox shares the latest immutable typed frame via
`Arc`; neither cells nor palettes are serialized through NSH JSON props. Frames
remain complete snapshots, so an overtaken notification may resolve to a newer
frame. Generation/mount checks, cell/text limits, input admission epochs,
original receipts and pointer custody remain enforced. This removes transport
copies, not the emulator history. Native paint still scans the complete bounded
frame, but skips paint work outside conservative dirty-rectangle rows as described
below. This is not frame-damage scheduling or dirty-cell transport. Live-window
memory and latency measurements are still required.

Input remains single-flight and ordered, but waiting for an original input,
resize or scroll receipt no longer stalls frame/status/operation observation.
The observation worker polls pending receipts at its 16 ms display turn and publishes the
latest frame during the wait; fast 16 KiB chunk receipts do not trigger capture
faster than that cadence. Later input stays queued, and unknown outcomes are
never replayed. Queued text/paste transfers ownership into the worker rather
than retaining full-payload clones for bookkeeping; paste encoding uses one
output buffer while preserving UTF-8 and bracketed/newline rules.

Hidden display demand also releases mailbox/native display snapshots without
retiring the permanent host. Compact input/geometry/ACK facts remain native-owned;
marked composition pins display and an idle show explicitly recaptures a full
frame. Emulator history, live PTY, original input operations and receipts survive.

## Opt-in capacity diagnostics

`OCTARIUM_TERMINAL_MEMORY=1` enables content-free sampled numeric counters through
[`memory`](src/memory.rs); the client emits aggregate counters to stderr every
five seconds. Disabled startup does not register samples or scan frame capacities.
Public active-grid dimensions/history, actual Rust capture/protocol Vec/String
capacities and source-derived parser reservation estimates are deliberately
separate; neither private dependency capacities nor exact heap/physical footprint
are claimed. The [terminal measurement plan](../../docs/plans/11-14-scroll-memory/terminal-memory.md)
owns limits, exclusions, isolated controls and the uncompleted 500-MB A/B gate.

## Native presentation

`view::native_host(emit)` exposes the existing retained AppKit grid to the
client's experimental GPUI native-surface adapter; the default AppKit registry
uses the same factory. Only the event sink and outer composition differ. Frame
mailbox, input custody, IME and Dispose remain with this crate; the client owns
placement/teardown. This is not a GPU terminal renderer and adds no GPUI
dependency here. The GPUI adapter owns measured overlay regions and explicit
ancestor clipping scopes; see the [client's validation limits](../../apps/octarium-client/README.md#experimental-gpui-fast-host-macos).
Other backends keep the original native layout path. Frame parsing, PTY input,
IME, mount identity and retained ownership are shared, not backend-specific.

`focusBlocked` rejects late programmatic focus restoration while an overlay owns
focus; it does not hide the grid or disable direct clicks in uncovered regions.
`displayActive: false` hides the native view and releases its display payload.
Neither fact retires the mount, clears marked text, releases pointer custody nor
closes the PTY. In the GPUI adapter, measured popup/viewport geometry drives both
paint masks and native hit testing. A small menu or drawer therefore does not
blank the entire terminal; a full-window modal covers its whole slot. GPUI's
separate composition input barrier is handled in the client adapter, not by
changing terminal events or synthesizing pointer releases. Native focus/IME and
interactive overlay acceptance remain separate from offscreen routing tests.

`view::agent_icon(TerminalAgentKind) -> Svg` renders the existing official
[agent artwork](../../assets/icons/brand/README.md) at the shared control icon size.
It is decorative: menus and other containing controls own accessible names.
Claude/Pi retain their brand fills; Codex/OpenCode inherit foreground color.
Their bounds clip intrinsic SVG overflow so large source viewBoxes do not add
scroll range to menus. These marks remain separate from the theme's uniform
outline-icon family.

The grid resolves default text, pane and selection colors from the app's current
light/dark appearance. Dynamic OSC color overrides remain distinct from defaults
and win until reset; ANSI colors and truecolor cell ink are not recolored. Theme
changes repaint an idle grid without incrementing its frame/input sequence, and
also update the runtime's default-color query replies.

Native glyph painting skips only exact empty strings; backgrounds, selection,
cursor and decorations remain independent. ASCII spaces remain eligible because
arbitrary installed fonts can give them visible ink. Spaces, combining strings,
other whitespace, fallback/emoji and wide glyphs use the same whole-cell NSString
shaping and clipping. Undecorated empty cells also skip foreground/attribute
resolution. No text or glyph result is retained.

`drawRect:` uses its current dirty rectangle to cull background and glyph work
outside conservative rows, with a two-point decoration/antialias guard. Fractional
edges are not snapped; rotation or invalid metrics falls back to all rows. The
bounded frame is still scanned, and cursor and local IME painting are unchanged.
All existing full-view invalidations remain full-view: frame adoption, theme,
font, backing, show and composition do not depend on a prior paint. In particular,
latest-only/coalesced mailbox adoption is not treated as a painted baseline.
Dirty-row invalidation is deferred until actual painted-baseline and accumulated
pending-damage correctness can be established, including hide/show and local IME.
These changes do not address the previously observed whole-window Mat4 scene cost
and make no native CPU, FPS or whole-window performance claim.

`view::paint` streams consecutive, same-RGB, exactly adjacent background runs
without a plan allocation. The native grid enables merging only for unrotated,
backing-pixel-aligned cell geometry; fractional geometry falls back to the
original rectangles. Wide/spacer overlaps and base/selection overlay order stay
intact (even opaque overlapping fills can accumulate antialiased clip coverage).
Glyph placement, shaping, clipping, cursor and IME geometry are unchanged.
Undecorated cells no longer resolve decoration ink or call `setFill`.

Each paint has two fixed 64-slot direct-mapped caches: resolved-RGB `NSColor`
and font/foreground attribute dictionaries. One font is used for the entire
paint; no text/glyph/raster is cached. Hash collisions replace entries only after
an exact RGB check. All cache references drop at draw end, so theme, OSC palette,
font and backing-scale changes cannot reuse stale resources across draws. These
are cache-entry bounds, not an AppKit autorelease-pool or process memory cap.
A synthetic 24×80 plain frame reduces cell-background fill/`setFill` calls from
1,920 to 24, decoration `setFill` calls from 1,920 to zero, and glyph dictionary
construction calls from 1,920 to one. These deterministic work counts are not
native CPU, allocation-byte or retained-memory measurements. The AppKit host and
current experimental GPUI native-surface adapter share these reductions.

A shared 12pt content inset is used for paint, whole-cell PTY sizing, mouse
hit-testing, captured drags and IME candidate placement. The retained Dock host
reserves the card's 1pt border and clips the actual terminal subtree with only
lower corners rounded; compact mode has neither border inset nor radius. The
body and native grid do not add a competing rounded outline. Native paint clips
to its bounds and the intersection of content bounds with the acknowledged
grid; fractional-cell remainders are background, not input targets. Ordered
font-family settings are resolved name by name before system-monospace fallback.
The body omits routine state and operation-receipt rows; failures, explicit
input recovery and close confirmation remain visible when action is needed.

On macOS, click a local OSC 8 `file://` link or ⌘-click a bare absolute
file path to open an editor tab in the terminal's window. The pointer becomes
a pointing hand over an enabled link, and an explicit link's underline is
emphasized while pressed. Hold Shift to select text over an explicit link;
other text keeps its normal selection or PTY mouse behavior. Relative terminal output is not
auto-linked: scrollback may come from a different working directory. File
navigation uses the daemon-backed editor, never the PTY or OS URL opener.
Diagnostics are never painted over terminal output. The client routes paused
input and its diagnostic through the window's toast host, with an explicit
Resume action; it does not show another pause row inside the terminal.
Overtaken frame notifications and unmapped keys are ignored rather than treated
as terminal failures.

Committed text, IME composition and clipboard paste each accept up to 1 MiB of
UTF-8 text per edit. Native over-limit edits are refused atomically with standard
AppKit feedback, without pausing the PTY or cancelling earlier input. Refused
composition clears the local marked state so controls cannot remain disabled.
IME selection ranges are clamped in UTF-16 units, including unspecified ranges;
they are not treated as input-size failures. Accepted input still uses bounded
queues and 16 KiB writes, preserving order and bracketed-paste encoding. Real
write failures and unknown outcomes still pause admission and require explicit
Resume; queued input is never replayed.

An idle, generation-zero mount does not require pointer custody and is not an
input error. Active observations retry typed custody admission without stealing
another mount's lease or discarding an original pending operation. A wait lasting
500ms shows a localized, secondary notice distinguishing another owner from a
pending input result. It never replaces a real controller error, invents a
failure token, or offers Resume as a way to bypass custody. Acquisition clears
the notice automatically; short handoffs remain silent. The native mount's
initial Resize is deferred without a UI failure until custody becomes ready;
geometry retry requests a fresh resize rather than replaying the stale command.

## Open

- The generic `TerminalFactory`/`TerminalRuntime` host traits still sit between
  `settlement` and the concrete `controller::runtime` (also used by test
  support and the `scroll_latency` example). Design §6.2 folds them into the
  concrete runtime; that is a follow-up, not done in the 2026-11-11 move.
- Native keyboard/IME, process-close confirmation focus and exact visual
  geometry remain live-window acceptance gates, not headless-test claims.

### Saturated input and window-boundary regression (macOS)

The 64-command input queue reserves its last slot for an **original native
pointer release**; ordinary input is refused nonblocking once 63 commands are
queued. A release keeps the same mount/generation/sequence/admission checks and
FIFO position. It cannot bypass an outstanding IO receipt. Real IO failure still
cancels queued input and requires the exact native stroke-reset ACK **and** real
remote `Released` proof before Resume; no release is synthesized or replayed.

Only adjacent, still-queued wheel events with the same mode, native source,
stroke revision, cell and modifiers may coalesce. Each axis keeps its direction
and remains bounded to 20 steps per turn; text and other input remain FIFO
barriers. A dequeued or in-flight event cannot absorb new input. Alternate-screen
scroll encodes a bounded arrow batch into one write/receipt instead of waiting
for a transport round-trip per arrow. Pre-admission queue rejection clears once
admission becomes available again; real IO failures retain their failure token
and still require explicit Resume. No rejected input is retried.

```sh
cargo test -p octarium-ui-terminal --test window_reentry --locked --offline
# Small RED/GREEN input-only loop, without NSApplication/NSWindow:
cargo test -p octarium-ui-terminal --test window_reentry --locked --offline -- release-reserve
# Native hit-test/focus occlusion, with never-shown owned windows:
cargo test -p octarium-ui-terminal --test window_reentry --locked --offline -- occlusion
# Display snapshot release/recapture and IME retention (numeric capacity counters):
OCTARIUM_TERMINAL_MEMORY=1 cargo test -p octarium-ui-terminal --test window_reentry --locked --offline -- hidden-memory
# Identical-motion burst deduplication and fresh input after the blocked write:
cargo test -p octarium-ui-terminal --test window_reentry --locked --offline -- queue-pressure
```

This `harness = false` fixture runs AppKit `MainThreadOnly` NSViews on the process
main thread. It dispatches responder selectors into the real `native_host`, NSH
Core/body, Host and controller, and records only an owned in-memory PTY. Its
assertions run outside NSH's shielded callbacks. The default suite also creates
owned never-shown windows and posts manual resign/become-key notifications, with
application activation prohibited; it never activates windows or posts system
input. Those notifications are **not** proof of a real OS application/window
switch (nor of lost mouse-up). Both AppKit and the experimental GPUI bridge use
the same native grid; the GPUI outer composition/focus boundary and actual
Cmd-Tab/click/tab/pane re-entry still need independent live-window acceptance.
Non-macOS builds explicitly skip this AppKit-only fixture. The optional
`queue-pressure` is an optional burst regression: identical adjacent motions
merge without saturating admission, and fresh input proceeds after the original
write finishes. The default release-reserve regression alternates distinct cells
to exercise real saturation and the reserved original release independently of
that optimization. Neither fixture claims that a real user's OS window switch
caused the original pressure.

## Retained terminal integration (macOS)

`TerminalPageCopy = Rc<dyn Fn(TerminalPageText) -> String>` remains the typed
semantic-copy callback. The superseded `terminal_page` and standalone `terminal`
chrome entry points are removed after all consumers switched to the header-free
API below. The client owns one
`TerminalController::start()` per observation and retains it outside the mounted
view. Build `TerminalScope::new(workspace_key, canonical_root, workspace_terminal_id)`
from an acquired workspace and inject its memory-only `PtyOpener` from
`apps/octarium-client/src/ipc/pty/terminal.rs`. Register `view::register` with the
native components before mounting. The client owns direct launch/attach admission;
`terminal_body` observes the retained controller and no longer exposes a secondary
Start/Attach action. No fake terminal IDs, implicit mount-time launch, restart,
reconnect loop or close retry.
The controller admits only one launch/attach in its lifetime: after failure/end,
a new observation needs a new controller. Do not recreate it on every render.
`TerminalLeaf::with_font` accepts the resolved Terminal font reactively.

The NSH client's + menu creates, launches and requests native input focus in one
step; there is no separate terminal toolbar button. Explicit selection/move of an
Idle terminal also launches it. Validated dock restoration publishes the exact
logical terminal owners, then admits each original launch/attach once. Repeated
restore/reconciliation retains pending, failed or uncertain custody without
creating a replacement or replaying the operation. Focus
intent is workspace/authority/selected-active-pane scoped, cancelled by later
navigation, IME or modal/settings overlays, and consumed only after the native
responder acknowledges it. It never restarts a Running/ended controller.

`input_protocol` preserves application-cursor mode and xterm modifier parameters
for arrows, editing keys and F1–F12. The `window_reentry` `navigation` scenario
restores native focus then sends actual `NSWindow.sendEvent` keyboard events for
Tab, Shift+Tab, arrows, modified keys and application-cursor mode through to the
in-memory PTY. Like the other never-shown-window fixtures, it is not proof of
real OS window switching or every shell/TUI completion policy.

This crate has no i18n dependency; ownership of its manifest remains with the
integrator. Supply a reactive copy closure that resolves the following **typed**
`octarium_i18n::message::MessageId` values through the client's current locale.
Do not use enum debug names, English literals or runtime string-to-key lookup.

| `TerminalPageText` | `MessageId` (arguments) |
| --- | --- |
| `Title` | `TerminalTitle` |
| `NotStarted` / `Starting` / `Running` | `TerminalNotStarted` / `TerminalStarting` / `TerminalRunning` |
| `Exited(None)` / `Exited(Some(code))` | `TerminalExited` / `TerminalExitedCode` (`code`) |
| `Closing` / `Closed` / `CloseFailed` / `Failed` | `TerminalClosing` / `TerminalClosed` / `TerminalCloseFailed` / `TerminalObservationFailed` |
| `Start` / `Attach` / `Resume` / `Close` / `Cancel` | `TerminalStartAction` / `TerminalAttachAction` / `TerminalResumeAction` / `TerminalCloseAction` / existing `NoticeCancel` |
| `ConfirmCloseTitle` / `ConfirmCloseDetail` | `TerminalConfirmCloseTitle` / `TerminalConfirmCloseDetail` |
| `IdleDetail` / `AttachDetail` / `StartingDetail` / `EndedDetail` | `TerminalIdleDetail` / `TerminalAttachDetail` / `TerminalStartingDetail` / `TerminalEndedDetail` |
| `Unavailable` / `InputPaused` | `TerminalUnavailable` / `TerminalInputPaused` |
| `WaitingForInputOwner` / `WaitingForInputOperation` | `TerminalWaitingForInputOwner` / `TerminalWaitingForInputOperation` |
| `Error(reason)` | `TerminalFailed` (`reason`: verbatim external text) |
| `Receipt(receipt)` | `TerminalReceiptAccepted` or `TerminalReceiptRejected` (`operation`, `request`, `generation`; rejected also `reason`) |

For receipts, localize `operation` using `TerminalReceiptLaunch`,
`TerminalReceiptAttach` or `TerminalReceiptClose` based on `receipt.kind`.
Choose accepted only for `receipt.result.is_ok()`; pass the **unchanged** error
payload as `reason` on failure. Keep unsigned request/generation/exit-code values
as numeric interpolation arguments. Reading the locale signal inside the callback
updates labels/status/receipts without rebuilding the retained native grid.

The shell shows the terminal tab/status and real PaneOptions entry actions;
the body retains a two-step Close decision. Set
`TerminalLeaf::with_external_input_recovery()` and subscribe to
`terminal_input_recovery(leaf.clone(), attach)` to present paused input outside
the body. The client uses one persistent toast per retained binding and exact
failure ID, with a localized Resume action. It is withdrawn on recovery or owner
retirement and cannot time out or be swipe-dismissed while recovery is needed.
The callback refuses stale failure IDs, retired mounts and active IME
composition; Resume never replays input. Standalone integrators that do not opt
in retain the inline recovery row.

Close captures the observation generation;
Cancel is first, Escape dismisses only an unsubmitted or admission-refused
decision, and Enter is never bound to approval. An admitted close retains its
captured generation and original request through Pending/Unknown; neither Cancel
nor Confirm is available again. Only an exact successful Close receipt releases
the decision. No automatic focus transfer is made. Native marked-text notifications
disable Start/Attach, Resume, Close and Cancel during composition; the PTY command
protocol, sequence/admission fences and no-replay behavior are unchanged. Unmount
only stops the observation host and never closes the process. Native keyboard,
focus after dismissal, IME and accessibility still require window acceptance.

## Header-free pane integration (Wave 4 → R5)

```rust,ignore
pub fn terminal_body(leaf: TerminalLeaf, attach: Option<u64>, copy: TerminalPageCopy)
    -> impl nsh_core::prelude::IntoElement;
pub fn terminal_actions(leaf: TerminalLeaf, attach: Option<u64>, copy: TerminalPageCopy)
    -> TerminalActions;
pub fn terminal_tab_state(leaf: TerminalLeaf, attach: Option<u64>, copy: TerminalPageCopy)
    -> nsh_core::prelude::Memo<TerminalTabState>;
#[derive(Clone)]
pub struct TerminalActions {
    pub can_launch: Memo<bool>,
    pub can_attach: Memo<bool>,
    pub can_close: Memo<bool>,
    pub confirmation_open: Memo<bool>,
    pub close_decision: Memo<Option<TerminalCloseDecision>>,
    pub can_confirm_close: Memo<bool>,
    pub can_cancel_close: Memo<bool>,
    pub confirm_close: Rc<dyn Fn()>,
    pub cancel_close: Rc<dyn Fn()>,
    pub launch: Rc<dyn Fn()>,
    pub attach: Rc<dyn Fn()>,
    pub close: Rc<dyn Fn()>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerminalCloseDecision {
    pub generation: u64,
    pub request: Option<u64>,
    pub phase: TerminalClosePhase,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TerminalClosePhase { Confirming, Pending, Unknown(String), Failed(String) }
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TerminalTabState { NotStarted, Starting, Running, Closing, Exited, Failed }
```

`TerminalLeaf` is now `Clone`. Construct it once (including `with_font`) per
retained terminal owner, then call these three functions using clones **under
that same live reactive `Owner`**, with the **same `attach` identity**. Any call
order shares a single host. Bind `TerminalLeaf::with_composing(Signal<bool>)`
before cloning: each retained leaf owns a distinct outer-lifetime pin, and the
shell aggregates live pins. Accepted native marked-state events update the pin;
retirement clears only that leaf's pin and never closes the process. Construct `terminal_body` once and keep its element
mounted/keyed for this observation: locale, status and font changes update
narrow text/props, not the grid identity. Body owns no PaneHeader, tab, entry
button or nested page card. Shell owns stable workspace/terminal keys and
PaneOptions; actions may be used only as long as this retained owner is live.

Mounting never launches. `launch` is enabled only for `attach: None`, `attach`
only for `Some(real_daemon_id)`; both enforce composition and one-shot admission.
`close` only opens a generation-captured inline decision **in the mounted body**.
Use `with_external_confirmation()` before projecting to give the shell's one
window Dialog exclusive presentation custody: the body creates no local modal.
The shell consumes `close_decision` for phase copy and the existing guarded
callbacks/memos for native Cancel/Confirm and dismissal. The same callbacks govern
the inline fallback. Cancel comes first; Escape dismisses only Confirming or
admission-refused Failed while IME is not composing; Enter is not approval.
Synchronous controller admission refusal is retained Failed and dismiss-only;
an admitted error receipt is Unknown because `CloseFailed` does not prove the
process stopped. A same-generation controller deadline detail also marks Unknown;
the original operation remains in custody. A Closed status, stale generation or
unrelated receipt cannot dismiss it. No close retry or replay is exposed. Closing a
**tab** must dispose/detach this owner, not call `TerminalActions::close`. Owner
cleanup stops the host, retires callbacks and clears their capability captures;
it never calls controller/process close. A retired leaf cannot be remounted:
create a fresh observation/leaf, attaching to the real daemon id if appropriate.
Do not keep a disposed memo in a new tab.

The coarse tab state is not an action guard: `Closing` is exact even when close
began during launch or after exit; `CloseFailed` maps to `Failed`, never `Exited`
or `Closed`. Detailed `TerminalPageText` feedback goes through `TerminalFeedback`
to the toast host, without reserving a body status band. The new
`Closing` variant is the supervisor-approved minimal §3.4 contract correction;
R5 must update its exhaustive match/spec, not label it as Running or Starting.

Body copy uses the exhaustive typed mapping above, including
`TerminalConfirmCloseDetail` and `TerminalEndedDetail`. The shell's close flow
uses `TerminalCloseAction` when stopping the process and the `WorkspaceClose*`
keys for tab and pane confirmation. The i18n registry groups keys by feature;
there is no separate set of migration copy. Tab labels use `TerminalNotStarted`,
`TerminalStarting`, `TerminalRunning`, `TerminalClosing`, `TerminalExited`, and
`TerminalObservationFailed`. No manifest/i18n dependency was added here.

No new theme token is required. `space`, `typography`, semantic `ColorRole`,
`modern_pane`, `modern_inset`, `label_action` and `empty_state` are the existing
foundation vocabulary. Native window/IME/focus/AX/real PTY and visual acceptance
remain integration gates, not results established by unit tests.

## Tests and scoped checks

```sh
cargo ck -p octarium-ui-terminal
cargo ckt -p octarium-ui-terminal
cargo clippy -p octarium-ui-terminal --all-targets -- -D warnings
cargo nextest run -p octarium-ui-terminal --lib
cargo fmt -p octarium-ui-terminal -- --check
```

Unit tests cover input encoding, frame capture, settlement, runtime replies and
agent metadata, pointer custody and applied completions, and the host's status
projection; header-free API tests cover shared observation/owner retirement,
one-shot launch/attach guards, composition, confirmation-vs-close, and honest
Closing/CloseFailed projection. Real generation-matching in-memory PTY fixtures
exercise the production close callback: withheld completion, admission refusal,
controller deadline/Unknown, exact delayed success, admitted error, stale and
unrelated receipts, no replay, composition and retired callbacks. The client
close-presenter test mounts the public body/actions and global Dialog in a
headless Core, retaining one native Modal node through Pending/Unknown until its
actual successful receipt. These do not establish a real daemon PTY, native
keyboard/IME, focus custody/return, accessibility, or live-window AppKit painting.
Paint tests additionally compare the original background coverage with bounded
runs (selection/inverse/wide/spacer, OSC/theme, scales/dirty boundaries), verify
cache replacement/release and fixed-frame work budgets, and compare offscreen
AppKit bitmap bytes at aligned/fractional geometry. Empty-glyph tests preserve
font-dependent spaces, combining/fallback/emoji eligibility, decorations and
background coverage; dirty-
region tests cover fractional edges, scrollback, invalid geometry and full redraws
across skipped/coalesced frame identities and non-row changes. Offscreen bitmap
comparisons also exercise empty NSString elision and dirty-row background culling.
The bitmap tests create no
application or window and do not establish live host clipping or performance.
