# octarium-ui-sessions

[Conversation features](../../docs/code-index/conversation/README.md) · [Code index](../../docs/code-index/README.md)

The Sessions feature owner: one `SessionController` per workspace, running on
the client feature worker. Backend owns execution, runtime startup/stop, history
workers and release; this crate never does.

Entry points: [Cargo manifest](Cargo.toml), [controller](src/controller.rs)
(worker-side owner), [composer](src/composer.rs) (UI-thread composer
protocol) and [row](src/row.rs) (`SessionRow`, the immutable per-session read
model the worker publishes and views read). Production dependencies are `octarium-api`, `octarium-domain`,
`octarium-ui-subagents` (child reader, evidence and inspection records; the
reverse edge is forbidden), `octarium-ui-message` (transcript rows in
`SessionRow`), `octarium-ui-text` (shared bounded image admission/resident
leases and native preview, with no reverse Sessions edge), `octarium-sync`
(neutral lock recovery), `octarium-logging` (optional injected owner-local
history diagnostics; logging never links back to UI), `nsh-core` (`SharedString` in the editor protocol),
`serde` and `serde_json` (protocol values and UTF-8 file framing). Attachment
acquisition also uses `base64` for original image payload/clipboard encoding and
`image` with default features off and only PNG support requested, used here to
encode already-admitted oriented pixels;
all decoding policy stays in ui-text. Unix-only `libc` supplies
`O_NOFOLLOW`/`O_NONBLOCK` for race-safe regular-file imports. On macOS only, for
the composer host and views: `nsh-base`, `nsh-platform-macos`, `octarium-i18n`
and `octarium-ui-theme`.

`SessionRow.state` retains the observed `RuntimeState`. Views use the shared
`octarium_ui_message::locale::runtime` mapping for localized labels and match
the enum for state-dependent UI.

## Composer protocol (UI thread)

| Module | Responsibility |
| --- | --- |
| [composer/protocol.rs](src/composer/protocol.rs) | `EditorRequest`/`EditorEvent`/`EventKind`, completion key/policy and UTF-16 `Selection`: the plain-data contract with the retained platform editor |
| [composer/binding.rs](src/composer/binding.rs) | One in-flight native transaction; only a correlated observed snapshot yields `Effects::adopted`, the sole Bound proof. Marked (IME) and quarantined mounts never adopt |
| [composer/edits.rs](src/composer/edits.rs) | `LocalEdit` FIFO and `EditAck`: head-only submission, coalescing of unsent same-source edits, retirement only on an exact ACK once the observed row caught up, Adopted proofs only after every edit reached the worker |
| [composer/completion.rs](src/composer/completion.rs) | Agent slash completion: UTF-16 query bounds, menu generations, advertised rows only, explicit Accept, insertion awaiting correlated adoption. Unchanged scope/catalog publications reuse filtered rows; keyboard selection changes keep mounted row owners while actions read the current menu claim |
| [composer/state.rs](src/composer/state.rs) | `Composer<M>`: the retained composer half split from the client `ViewState` — binding, edit FIFO, Adopted proofs, completion, composition pin, pending submissions — and the per-frame steps `submit_pending` → (app adopts model, `observe_watermarks`) → `retire_applied`. Reads app-owned facts through `ComposerModel`, directly or from a narrow retained-host projection; page/selection/navigation stay with the app |
| [composer/view.rs](src/composer/view.rs), [composer/view/](src/composer/view/) | macOS only: Modern presentation — `panel` keeps one retained native editor inside the reading-width, token-styled composer; its transparent toolbar wraps whole advertised Model/Thinking chips instead of truncating them (Thinking uses the brain icon); a chip's focus ring follows the keyboard only, so choosing a value leaves no highlight border on it; the Agent and Model menus use a wide popup whose advertised rows alone scroll inside a region that grows to 400 points or half the window, so Model's search field and key hint stay pinned, while the Thinking menu sizes to its content with no scroll; Model's search takes the keyboard as its popup lays out (Menu itself never focuses a popup field) and its text is owned by `Composer` through `PickerSearch`, so a re-render cannot rebuild the field empty and a reopened menu starts from an empty query; running-only `stop_action` and `send_action`, with the existing composition/adoption gates. The Agent selector and the app's jump-to-latest control use separate left/right content-sized floating chips above the surface: it sits outside the input, hangs over the end of the stream by one control height plus the surface's top inset, so rows scroll beneath it while the stream's final inset keeps the last row above it, and the input starts directly where the stream's viewport ends; Connect and Cancel-first permission cards remain in a separately bounded shelf; borderless queue rows share the composer surface color and highlight on hover inside their independently bounded viewport; the row insets follow the composer's hint and toolbar, and long summaries truncate before the trailing actions; queue/recovery feedback goes to toast without a status-only layout slot. Attachment occurrences and slash completion keep their source keys, source fences and keyboard policy. Slash suggestions use a left-aligned selected-command preview above 32-point command/inline-description rows, a window-budgeted viewport capped at 320 points, and minimal selected-row reveal instead of jumping visible rows to the top; complete labels remain accessible even when visual text is truncated. The bilingual hint truthfully states Enter inserts a newline and Send requires an explicit click. Local presentation copy reads the existing locale signal; backend labels and receipts remain verbatim. Session controls take `Composer<M>`. The shared `SourceEditor` takes proposal/event callbacks and can retain a keyless local source. The Agent chip submits the advertised in-place setting for a fresh session and disappears when the backend withdraws it; `panel` also takes the app's `reading_action` element. Native image/UTF-8 text-file acquisition and pending previews use the attachment worker; no context-usage indicator or queue-item actions are fabricated without backend capabilities |
| [composer/macos.rs](src/composer/macos.rs) | macOS only: the retained NSTextView host (`NAME`, `register`) speaking `composer::protocol`; correlated readback, IME marked text, quarantine on failed readback, completion key claims |
| [composer/port.rs](src/composer/port.rs) | `SessionPort`: the admission-only intents the composer submits (edit, EditAck drain, Bound, composing, send, stop, attachment import/removal, discovery, permission decision, new agent session, settings). `controller::mailbox::SessionMailbox` implements it |

`composer::macos::native_host(emit)` exposes that same retained AppKit component
to the client's experimental GPUI native-surface adapter; `register` uses it for
the default AppKit host. Only the event sink differs. The client owns native
placement/teardown, not proposal adoption, IME or edit/ACK semantics. This crate
does not depend on GPUI; the adapter's clipping/focus limitations are documented
in the [client README](../../apps/octarium-client/README.md#experimental-gpui-fast-host-macos).

These are presentation-side state beside the native input, not worker state.
The client keeps only the app half: page, selection, the published model,
created-session navigation and the frame poll that calls the composer's steps.
`SessionHandle::apply_edit` takes an `EditAck` and returns the same proof only
after the controller applied the edit.

A split workspace retains one `Composer` per conversation pane. The client uses
`Composer::with_sequencer` with one shared `ComposerSequencer` for send, stop,
settings and permission submissions, so scalar worker watermarks cannot settle
a different pane's command. Rejected admission still reserves its ID and
sequence exhaustion never wraps. The connection poll drains applied edits once,
then calls `retire_applied_edits` on each retained composer; only its exact
session/slot/binding/restoration/version proof may retire a local edit. The
single-composer `new` and `retire_applied` entrances remain available.
`Composer::retention_pending()` is a read-only custody predicate for a window
host registry: composition, edit/application/Bound ledgers, completion insertion,
worker watermarks and unadopted binding handoff all prevent disposal; hidden or
missing model rows do not cancel them. A stable adopted binding is not pending.
An ordinary same-source/connection/epoch proposal that loses a witnessed native
text/selection race is retried without a user-facing failure: the old owner's
correlated Changed snapshot must match the rejection and differ from the captured
predecessor. This grants no adoption or Bound proof and does not settle local
edits. Unproven/cross-source refusals, lost one-shot actions and readback quarantine
remain visible; persistence and delivery errors keep their existing reporting.

The [local draft panel](src/composer/view/draft_panel.rs) mounts a retained editor, its keyed attachment tiles and toolbar without requiring a live session. The caller supplies model/thinking selectors and Send actions; it owns discovery, draft persistence and navigation.

## Composer presentation invalidation

Send/Stop admission and the Send label are equality-filtered derived values;
the attachment action has its own busy/admission value. Marked input short-circuits
Send before subscribing to native snapshots, local edits or binding receipts.
Candidate/caret updates still run the exact editor protocol, but do not republish
unchanged control properties. In a live delivery context, Send uses whether the
latest committed editor text contains a non-whitespace character. Attachments by
themselves do not enable the button. Edit ACK and disk settlement do not toggle
that state: a click captures the current payload and waits for the matching
durable draft and handoff before entering the mailbox. An intervening draft or
delivery-context change cancels the deferred click rather than sending new text.
The mounted regressions cover unchanged properties, IME commit, delayed draft
save, exact Send payload, labels, Stop and selection withdrawal.

## Modern native presentation boundary

The retained plain-text host uses the shared 13.95pt size. AppKit's actual font
metrics size natural line fragments, caret and selection; the 22.32pt reading
advance contributes only nonnegative paragraph line spacing, with no fixed
minimum/maximum fragment height that could stretch the caret or clip fallback
CJK/emoji. Explicit family names resolve without inheriting the system face's
PostScript name. Default, existing-text and typing paragraph attributes update
together only outside marked text/quarantine; presentation never sets selection
or recreates the input. Typing refresh keeps the selected typing face rather
than promoting the first glyph's fallback into the entire draft.
The native scroll view retains 15pt horizontal and 7.5pt vertical insets with
zero line-fragment padding; the same retained wrapper supplies the remaining
6pt top inset. TextKit's used/extra-line extent and actual font's one-line
minimum drive auto-growth/shrink up to the shared 240pt ceiling and measured
pane budget. The shared minimum is a COMPOSER-derived bootstrap only, replaced
by native measurement (including on font/width changes). Height-only callbacks
have no adoption or edit authority. The retained subclass still only adds
native paste routing and frame measurements; proposal/readback and IME custody
remain intact.
`panel` receives app-owned font and optional focus callbacks together in
`ComposerOptions`. They are the existing presentation handles: focus registration
still targets the exact retained native editor, without remounting it or creating
a second focus owner.

`composer/view/source_editor.rs` owns that shared native host. Its `SourceEditor`
callbacks expose proposals, completion policy and typed editor, measurement,
attachment-paste and completion observations without requiring a `Composer<M>`,
`SessionController` or session row. A pre-workspace owner can use the existing
`Source { key: None, .. }` protocol rather than manufacturing a `SessionKey`.
Rendering a proposal or receiving a measurement grants no editing, sending or
backend authority. The session `panel` delegates to the same host, including
native focus registration, occlusion, font and measured-height rules.
[`composer::local_draft::LocalDraftEditor`](src/composer/local_draft.rs) owns the
Local Draft page's keyless binding, UTF-16 restore/reset proposals and current
paste fence. It sends correlated edits, composition and errors to client
callbacks; the client owns the document, attachment intake and receipt policy.
A restore proposal is not ready until the exact native adoption is observed.
Workspace Draft and the session panel also share the composer column, surface,
toolbar, picker (including Model search), and attachment tray and tiles. The
shared views own presentation; the two callers still own their selections,
attachment removal and Send commands.
This seam alone does not mount a local draft page or enable first Send. Scoped
binding, host-protocol and panel tests are headless evidence, not native IME,
focus or clipboard acceptance.

Attachment acquisition is one paperclip icon. Native text paste falls through
to NSTextView; files and image gestures freeze the adopted proposal and native
snapshot before entering the existing asynchronous import. TIFF/BMP conversion
uses the bounded worker decoder, not the native UI thread. Import failures use
the existing global ComposerFeedback toast, once per failed occurrence; failed
custody remains removable. The 64pt tiles sit above the text in one horizontal
scroll row, with tooltip/AX metadata, preview and separate compact removal.

The compact authoritative queue stack uses ordinal, single-line summary, image
count and icon controls; native commands keep their original receipt fences.
One to three bars use natural height; more scroll within the smaller of three
bars or 18% of pane height. The queue shelf and retained native draft input hide
only their scroll indicators; overflow, wheel/trackpad scrolling and keyboard
access remain native. The transcript also hides scrollbar indicators while
retaining its scroll owner and navigation behavior.
Queue/recovery diagnostics, settings/agent feedback and completion errors publish
through `ComposerFeedback`, deduplicated by source identity and message transition.
They never create warning icons, text rows or status-only viewport height.
Control enabled/loading flags are admission state, not diagnostic evidence:
normal temporary disablement and catalog loading never synthesize an unavailable
toast. Only explicit producer status/errors publish settings or agent feedback.
Normal draft/save/send progress stays silent: queue submission awaiting its
receipt and a successfully applied queue operation do not publish toasts.
Stop also stays silent while waiting for receipts and on ordinary success. If
Stop returns non-empty queue work to the draft and there was no Stop failure,
it shows one info toast after the local save is confirmed. Refusal, malformed
receipts, uncertain outcomes and paused work still notify. A later draft save
does not repeat a Stop failure or change receipt custody.
Acknowledged actions add no permanent success prose. Feedback never imports,
ACKs or retries the retained operation; queue cards and permission decisions
retain their original custody and action gates.
Permission controls keep a separate bounded shelf. Their measured heights,
attachment tray and hint are subtracted before computing the textarea cap.
These local budgets preserve a minimum native line and do not establish fit at
arbitrarily tiny heights. Headless geometry, custody, offscreen TextKit and
isolated pasteboard probes are not native IME, physical Cmd-V, AX or screenshots.

## One owner, one handle

`SessionController` has no renderer host generic. It owns, for one workspace:

| Module | Responsibility |
| --- | --- |
| [workspace.rs](src/controller/workspace.rs), [workspace/client.rs](src/controller/workspace/client.rs) | The one bootstrap/subscribe pair, cursor filtering and resync; validated immutable `WorkspaceObservation`; permission-consumer acquisition. Withdrawal revokes observation and registration, never original requests |
| [permissions.rs](src/controller/permissions.rs) | Exact advertised permission decisions and their original observers; settled unknown/accepted tombstones move intact between withdrawn and current controllers, never reissued on reconnect |
| [custody.rs](src/controller/custody.rs) | The single `Custody` allocation for drafts, queue, actions and inspections, its atomic `inherit_custody` handoff, and the weak `SessionHandle` |
| [drafts.rs](src/controller/drafts.rs), [drafts/](src/controller/drafts/) | All three draft slots, ordered attachment occurrences, binding/restoration/append provenance, pending IO and immutable transactions, recovery-import proofs, original Open/Send handles |
| [queue.rs](src/controller/queue.rs), [queue/](src/controller/queue/) | Stop originals, successful-clear restoration, recovery consumer and claim/ACK observers, with the source snapshots restoration needs |
| [actions.rs](src/controller/actions.rs), [actions/](src/controller/actions/) | Original `SessionSettings`, atomic `CreateSessionWithProjectAgent` and command `Discoveries`, with handles, created-session receipts, catalogs and watermarks |
| [inspections.rs](src/controller/inspections.rs) | Original child Inspect/Refresh requests: exact scope/generation/target revalidation, the original handle, unknown-outcome tombstones, correlated reply adoption and the retained `ui-subagents` `Reader` per request |
| [history.rs](src/controller/history.rs) | Per-session saved-history paging and navigation: opaque cursor, bounded prefix, source-view fence, the retained entry window, its admission bound and check ([admission.rs](src/controller/history/admission.rs)), Follow/JumpLatest, and live-snapshot projection. `SessionMailbox::load_older`/`navigate_messages` are the UI entries |
| [mailbox.rs](src/controller/mailbox.rs) | The UI↔worker crossing. `SessionMailbox` (UI) implements `SessionPort` plus focus, inspection and created-session receipts and only queues. `SessionInbox` (worker) applies the latest edit per draft slot with bounded EditAck storage, dispatches intents against the connection's request fence, the published model's request and the current snapshots (composition gates, refusal text, stale intents never retargeted), records `Watermarks` and projects only source- or locally-dirty rows' session views (returning exact rebuilt keys; unchanged rows keep their published row handle). The worker supplies Backend, observing controller, snapshots and registry project lookup; App-level errors return as `Outcome::error` |

Views and the connection worker receive only a `SessionHandle`. Cloning or
dropping it neither retains custody nor creates a subscription, consumer or
request ledger; dropping every controller revokes it. `SessionHandle::withdraw`
revokes the recovery consumer, discovery adoption and inspection adoption only.
Accepted Stop, claim/ACK, settings, agent and inspection observers keep running
and keep their receipts.

## Ordering that must not change

- Stop → clear/restoration → discover → claim/import → durable proof → ACK.
  Payload and import proof commit in the same transaction. Only real success ACKs.
- `inherit_custody` validates every previous owner first: observation withdrawn,
  custody withdrawn, at most one source, factory xor source. It then moves the
  whole allocation and the permission records; no step after that can fail. It
  never merges draft maps, reloads another store, recreates handles or replays
  commands.
- Recovery is admitted only after fallible workspace acquisition and the atomic
  handoff (`attach_recovery`). Refusal is a diagnostic, not fake recovery.
- Native Proposal/readback/IME/FIFO/EditAck/Bound stay UI-owned. An EditAck still
  follows the actual mutation.
- An inspection dispatch receipt is not history. Only this request's own
  correlated reply completes it; an inherited reading is marked as carried. A
  refresh moves the reader to the new request and the old original keeps only
  its receipt, so a late old reply cannot overwrite the current reading.

## Not mounted

Saved-tab reopening after daemon replacement is mounted through the scoped
Sessions mailbox: missing snapshots can admit an original Open once per service
identity. Stale or not-yet-published attempts release their queue marker so the
next reconciliation can retry admission; admitted outcomes are not replayed.

The NSH reading column mounts [`transcript`](src/transcript.rs) (own-viewport
virtual list scrolling, follow/pause, paging demand, prepend anchoring,
[`jump_latest`](src/transcript.rs) and passive excerpt preview) together with
[`history_feedback`](src/history_feedback.rs) for paging state and retry actions.

History paging is mounted here: [`controller/history.rs`](src/controller/history.rs)
owns the per-session page cursor, bounded saved-history prefix and in-flight
query, while `SessionMailbox::load_older(request, key)` is the UI entry point
and the projector joins each installed page to the live snapshot. A page from a
different service or opening incarnation is refused rather than joined; a page
whose source `view` changed resets the prefix and requires a fresh tail.
`SessionMailbox::navigate_messages(request, key, intent)` fences viewport,
Follow and JumpLatest by the published namespace and monotonic sequence; NSH
publishes these rows as `SessionRow.transcript` and forwards navigation here,
with no client `SessionMessageManager` left.

History paging accepts an optional injected `octarium-logging` `Logger` and
emits nothing when it is absent. Events carry bounded static metadata only:
INFO lane open/replacement and JumpLatest; DEBUG page request/install,
structural projection and Follow changes; WARN page failures and newly degraded
joins. Message bodies, payloads, cursors, views, native IDs and error strings
never enter fields, and a stream-only revision change does not emit a new
projection event.

Rename, extension replies, input-mode policy and child steering are still not
mounted. Dock close and logical restore have their current owners in the NSH
window modules. The former legacy implementations were deleted with their host
generic. The
[behavior ledger](../../../.archive/nsh-client-ui-boundary/README.md#行为账本删除了什么以后落到哪里)
records each one, its archived source and target owner. Implement them on this
controller when the UI mounts them; do not restore the host generic or
`SessionResource`.

Legacy GPUI reference sources have been removed; previous implementations remain
in Git history. This does not close the unmounted behavior gaps above.

## Tests

```sh
cargo nextest run -p octarium-ui-sessions --lib
# macOS only: harness=false keeps real offscreen AppKit on the process main thread
cargo test -p octarium-ui-sessions --test composer_metrics
```

`composer_metrics` exercises the actual retained native host in an unordered
NSWindow: real font/line/glyph/caret/selection bounds and measurement events for
Chinese/English, empty/trailing/blank lines, wrapping, emoji, family switches,
UTF-16 selection and native marked-text font deferral. This is offscreen layout
evidence, not physical keyboard/IME candidate, screenshot, focus/AX acceptance.

Unit tests cover composer drafts, the local edit FIFO and ACK retirement,
Stop/recovery, inspection reply adoption and withdrawal, and the
subscription/permission lifecycle. They do not establish real Backend, persistence or native outcomes.

## Composer attachment acquisition and delivery

The toolbar mounts native multi-file selection and an explicit Paste attachment
control (clipboard files first, otherwise an image), without replacing the retained
NSTextView or intercepting its text/IME paste. Each source is fenced to the exact
session/slot/binding/restoration before worker admission. Removed pending job IDs
cannot reappear; only the automatically settled visible queue slot moves jobs to
Prompt. Existing image multiplicity, original encoded bytes and receipt ownership
are unchanged. The tray shows pending/error status, image thumbnails, independent
Preview/Remove, and a modal with actual image/text content. Images open the shared
`ui-text::image::mount_viewer` directly (no thumbnail or second modal inside), with
Fit/100%, zoom controls, pointer-anchored wheel zoom, drag/arrow pan and Escape.
Closing returns focus to the exact attachment trigger; acquisition/removal fences
and original payload ownership do not change.

Two process-bounded import readers accept regular, nonsymlink files only, with
4 MiB per source, 8 MiB per draft lane and 16 pending/loaded items. Unix opens use
O_NOFOLLOW/O_NONBLOCK and recheck the descriptor; reads stop at limit+1 and UTF-8
is strict. PNG/JPEG/GIF/WebP bytes are sniffed and bounded-decoder validated off
thread. Ordinary files are **UTF-8 text only**, not binary/PDF uploads; the picker
label states this and unsupported imports remain visibly failed until removed.

Text files retain independent `PromptFile` payloads in the same revision-fenced
SessionDraft document. Only Send freezes them into an ordered JSON array of
`{name,text}` appended to the wire prompt, leaving the caption untouched locally.
The final framed text+images is checked by the existing input policy, and the
normal PromptWithImages command delivers actual contents, never local paths or
image-disguised bytes. Accepted receipts remove only submitted occurrence IDs;
new equal files and later captions survive, while refused/unknown originals keep
custody. Returned backend queue payloads contain this already-framed text and
retain normal recovery/proof semantics, not reconstructed file objects.

Scoped tests cover acquisition bounds, duplicates, saved reload, source fences,
import order/cancellation/settlement, final framing budgets and original delivery
receipts. Native picker/clipboard/modal, IME, focus, responsiveness and live
provider acceptance remain independent gates; these source tests do not close them.

## Authoritative queued cards and controls

`row::SessionRow.queue` projects `SessionSnapshot.queue`, including immutable
waiting/unknown-flight cards, exact `QueueItemId`, source text and image count.
`composer/view/queue.rs` mounts Edit/Delete/Priority/Continue queue controls;
`controller/queue/items.rs` retains one original typed `ChangeQueueItem` handle.
The mailbox fences connection, composition and unapplied editor edits; controller
admission checks full lease/opening, capabilities, observed mutable inventory and
paused exact-head Resume. Terminal operations refresh observation and wait for a
newer authoritative snapshot; there is no optimistic local queue or replay.

Edit removes only the selected queue occurrence and appends returned text/images
to the visible draft without replacing its existing caption, files, image IDs or
pending attachment jobs. Returned framed text files stay exact encoded text, not
reconstructed file objects. Failure/Stop recovery keeps source modes until idle.
Priority means next steering boundary (or follow-up lane front), never Abort.
Continue queue explicitly resumes a paused head under confirmed settings. Normal
idle Send retains `Prompt`/`PromptDelivery::Now`; during a supported turn the same
explicit action is labelled Add message to queue. Arbitrary selected-item
interrupt-and-send is **not supported** and is not emulated using the unsent draft.

Direct item/Stop receipt imports and late claimed batches can share an operation
and full lease but contain independent occurrences. They now use separate
`receipt_imported` and `claimed_imported` proofs in the existing SessionDraft
CAS document. Only a confirmed claim-origin proof permits late ACK. Old
`imported`-only records have ambiguous origin: matching new transfers stay
retained with a diagnostic, without another import or ACK. Custom persistence
ports that cannot commit the complete document fail closed. A late key denotes
one immutable backend batch, not an unbounded sequence of payload updates.

Scoped controls cover projection, exact commands/receipts, stale/foreign/denied
and Unknown cases, no replay, Edit/Stop receipt orders, multi-send attachment
custody, direct-tail + late-flight real-store reload, failed persistence/no ACK,
and mounted NSH Core queue buttons. These are not native IME/accessibility,
visual, provider or cross-process acceptance.
