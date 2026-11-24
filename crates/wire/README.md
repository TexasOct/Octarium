# octarium-wire
[Core index](../../docs/code-index/README.md)
Typed business vocabulary shared by the client and the local daemon. It keeps
`octarium-api` out of the envelope: DTOs are tagged and validated, and
`octarium-api` conversions happen at the adapter edges.

Message-stream leaves are not mirrored: a message element whose JSON shape and
field types already match the domain (roles, states, kinds, targets, plans,
notices, markers) derives serde on the domain type, and this crate re-exports it
under its `Wire*` name. Mirrors survive only where the encoding is a decision:
producer-relative clocks, integer-keyed maps, and the aggregates whose whole
payload must be validated against a delivered baseline.
| Entry | Purpose |
| --- | --- |
| [src/lib.rs](src/lib.rs) | `WireEnvelope` and the schema window (`MIN_WIRE_SCHEMA_VERSION`, `WIRE_SCHEMA_VERSION`, `schema_is_supported`, `check_schema`); module routes and nothing else |
| [src/catalog.rs](src/catalog.rs) | Query/command/result DTOs, capabilities, bootstrap and workspace lifecycle |
| [src/conversation.rs](src/conversation.rs) | Owned transcript, timeline, activity and conversation snapshot DTOs; [src/conversation/patch.rs](src/conversation/patch.rs) conversation field and exact-tail timeline patches; [src/conversation/notice.rs](src/conversation/notice.rs) message notices |
| [src/conversation/history_preview.rs](src/conversation/history_preview.rs) | Owned saved-session preview source, recorded selections and preview |
| [src/conversation/subagents.rs](src/conversation/subagents.rs) | Owned subagent observations, inspections and requests |
| [src/observe.rs](src/observe.rs) | Foundation typed observation controls and delivery DTOs; contextual validation and atomic apply for one exact subscription |
| [src/lifecycle.rs](src/lifecycle.rs) | Retained outcomes, cancellation, permissions, models, settings controls and subscriptions; [src/lifecycle/controls.rs](src/lifecycle/controls.rs) advertised controls |
| [src/session.rs](src/session.rs) | Session snapshots, openings, settings intents and queue payloads; [src/session/patch.rs](src/session/patch.rs) cursor-fenced subscription-local field replacements; [src/session/reading.rs](src/session/reading.rs) service-persisted message keys, read state and unread counts |
| [src/files.rs](src/files.rs) | File preview, save targets, fingerprints and loaded/stat answers; [src/files/access.rs](src/files/access.rs) editor/image access and directory watches |
| [src/files/create.rs](src/files/create.rs) | Exclusive file-create capture/execute and original-only receipt inspection; serialized evidence is not a grant |
| [src/workspace.rs](src/workspace.rs) | [Naming](src/workspace/naming.rs) owns provenance, revision and settlement DTOs; [provisioning](src/workspace/provisioning.rs) owns durable reservation originals, membership facts and execution DTOs |
| [src/git.rs](src/git.rs) | Git jobs, observations and mutation receipts |
| [src/pty.rs](src/pty.rs) | PTY mappings, redacted output grants and terminal snapshots |
| [src/registry.rs](src/registry.rs) | Registry snapshots/removal, captured authority, import and project validation |
| [src/clock.rs](src/clock.rs) | Bounded elapsed/remaining millisecond values for producer-relative clocks |
| [src/error.rs](src/error.rs) | Error codes, conflicts, limits and `WireBackendError` |
| [src/ids.rs](src/ids.rs) | Validated backend/service/workspace/session/file identities and terminal agent snapshots |
## Module routes
Every business domain is a module and every type is reached through its owner:
`octarium_wire::catalog::WireCommand`,
`octarium_wire::session::WireSessionUpdate`,
`octarium_wire::session::WireFieldUpdate`,
`octarium_wire::files::WireFileAccess`,
`octarium_wire::registry::WireCapturedRegistryAuthority`.
Related contracts with their own public modules are reached at
`octarium_wire::files::create`, `octarium_wire::conversation::subagents`,
`octarium_wire::workspace::naming`, and `octarium_wire::workspace::provisioning`.
Other implementation files, such as `files/access.rs`, remain private and their
public types are exposed by the owning module. The crate root does not expose
business DTOs directly; it owns the schema entry points and [`WireEnvelope`](src/lib.rs).

## Typed observation foundation

`octarium_wire::observe::{WireControl, WireEvent, Receiver}` is the typed
boundary for backend member summaries, exact session detail, a single Files
directory and a scoped Git overview. This module does not register product
routes or advertise a new handshake generation. At integration, validate Open
against the authenticated connection, install the receive slot before sending
it, and keep one receiver per exact stream. Invalid delivery does not advance a
cursor; loss requires invalidating the projection and opening a fresh stream.
Resolved Git worktree changes require a fresh baseline. A parsed DTO does not
authorize or acquire any resource.

## Rules
- Current schema/min is 28/28: upgrade client and daemon together.
- Schema 28 delivers an active streaming draft as bounded UTF-8 suffix
  appends (`WireStreamDelta`: source/stream identity, the delivered
  revision and per-slot byte offsets) instead of resending the whole
  draft. A start, end, structural change, incompatible peer or unprovable
  suffix still uses the field patch or the full draft; the append is an
  observation, never a canonical commit.
- Schema 20 carries the fenced `switch_draft_agent` session settings action.
- Schema 19 carries `WireSessionReadState` in snapshots and field patches plus
  the typed `mark_read` command. This is a service read-state batch, not the
  complete S1b reading/cursor product: read state is persisted by the service,
  not client-local, and unread `unknown` stays distinct from zero.
- Schema 18 preserves the typed `WireCanonicalEntryKind` (`unknown`, `message`,
  `other`) on `WireEntryMetadata`; older metadata input defaults to `unknown`.
  This is serialization preservation only: the wire class is not server-side
  branch authority, and the full S1b reading/cursor work is not complete.
- Schema 17 adds `WireConversationPatch`: conversation fields are independently
  `Unchanged`/`Set`, while the timeline is `Unchanged`, an exact-tail `Append`
  (last delivered identity and sequence), or a full `Replace`. Unprovable tail
  changes, duplicate baseline identities, and window slides replace the
  timeline rather than guessing; patches
  still require the exact delivered cursor and are never bootstrap data.
- Schema 16 permits larger bounded history pages: 512 source entries, 512 KiB
  returned source bytes and 2 MiB scan work. Schema-15 clients are refused rather
  than receiving pages beyond their older validation limits.
- Schema 15 adds `windowed` and `metadata` subscription modes. Desktop startup and
  resynchronization request `windowed`: historical reading is an explicitly partial
  recent suffix selected by the daemon's observation policy (currently at most 300
  timeline items), with no historical-payload byte cutoff. Wire only encodes the
  window selected by `SessionSnapshot::windowed`; it does not choose its size. Completed activities are retained when referenced by that suffix;
  live activities remain independent. Coverage is carried through snapshots and
  field patches. Transport object limits still apply; the item cap is not a byte
  or heap bound. Runtime, permissions and retained operation custody remain
  independent. Native saved-history pages are fetched separately on user demand;
  they are not current-branch snapshots.
  The legacy `full` mode remains explicit, not a fallback for an expired page view.
- Schema 14 adds `SessionHistoryPage`: bounded native saved-history reads with
  service/incarnation fences and opaque reader-local continuations. Expired or
  changed views require a new tail read; they are not silently exhausted. This
  does not change bootstrap snapshots into paged subscriptions.
- Schema 20 additionally requires captured service/opening session rename fences,
  exact workspace naming and file-create receipt contracts. Peers at 19 or below
  cannot satisfy the combined authority contract and are refused. Transport
  `PROTOCOL_VERSION` remains 5.
- Schema 13 adds `SessionUpdated`: only changed session fields are transmitted.
  Model/thinking selections, choices and controls are independently replaceable;
  catalog and history updates omit unchanged settings/history/catalog data.
  In `full` mode, bootstrap/new sessions and explicit resync use full snapshots;
  `windowed` projects both the initial snapshot and later events before retaining
  a subscription-local baseline. Each patch names its last delivered cursor; the daemon advances its
  baseline only after delivery. Missing baselines request a fresh subscription,
  and a loss barrier terminates the old patch stream. Client merges are atomic
  and cannot cross service lifetimes or rewind the cursor.
- Schema 12 retains optional agent-neutral message notice facts and existing
  supervisor request display facts across saved and streaming transcript payloads.
  These owned DTOs grant no live state or reply/control authority; original
  blocks, details and raw source remain unchanged. Missing metadata keeps the
  generic message path. Older peers are refused rather than silently losing the
  adapted rendering; unknown notice enum tags are not guessed.
- Schema 11 adds producer-reported message creation instants.
- [pty](src/pty.rs) owns `pty.output.attach`, the redacted one-time grant and bounded
  output metadata. `pty.binary_output.v1` advertises the served feature. Production
  output bytes use protocol OutputData; `pty.read` remains diagnostic only.
- Attach results are transient: only the original response carries the grant.
  Repeated/outcome requests expose `TransientCompleted` / `ResultNotRetained`,
  never retained secrets. The latter maps to API Unsupported, not fake success.
- `MIN_WIRE_SCHEMA_VERSION..=WIRE_SCHEMA_VERSION` is checked on every request and on
  the bootstrap; a schema outside the window is refused before the backend executes
  anything. `Hello`/`Ready` negotiate the highest common schema.
- `WireCapabilities` carries the host's schema window and non-operation `features`;
  the client gates affordances on the served inventory.
- `files.tree_stream.v2` adds opt-in per-directory entry deltas to the v1 push
  stream. Each interest token starts with a snapshot; subsequent upserts and
  removals apply only to that token’s seeded baseline in stream revision order.
  An error or a snapshot without a delta base clears the baseline. A missing
  revision requires resubscription, never a periodic directory read.
- The additive `files.create.v1` operation is served only with
  `files.create_file.v1`. Capture/Execute bind the full daemon service, acquired
  workspace, connection-owned one-use grant and immutable directory evidence.
  Serialized evidence is not a grant. Inspect uses the backend/workspace/operation
  key independently of the old epoch, acquisition or root and never executes.
  Receipt phases remain Prepared/InFlight/Completed/Refused/Unknown; a missing
  record, Busy or lost reply never authorizes replay. Folder creation additionally
  requires `files.create_directory.v1` and an exclusive publication from the
  daemon’s same-filesystem private stage.
  Unsupported peers refuse the additive operation; it adds no separate schema bump.
- The additive `workspace.provisioning.v1` operation requires the served
  `workspace.provisioning.reserve.v1` feature. Reserve binds the full expected
  service, frozen intent and one retained workspace/session proposal. Inspect
  reads the original operation on the same backend, including at a replacement
  epoch; it never reserves or executes. The authenticated daemon supplies its
  stable backend-local client correlation; requests and replies carry no claimed
  client namespace. Reservation validation uses durable session identities
  (1–512 UTF-8 bytes, no controls; whitespace preserved) and registered agent keys
  (1–128 ASCII alphanumeric/`-_.` bytes), not workspace-shaped identities or
  editable labels. Missing/Busy/Unknown never authorize replay. Neither operation
  starts a process, acquires a workspace, hands off a draft or claims Send/native
  acceptance. Unsupported peers refuse; there is no separate schema bump.
- Separate `workspace.provisioning.execute.v1` requires
  `workspace.provisioning.execute_pi_text.v1`; `workspace.provisioning.execute_images.v1`
  requires `workspace.provisioning.execute_pi_images.v1`. Both use schema/minimum 21/21
  and share the same retained original and Inspect contract.
  [workspace/provisioning/execution](src/workspace/provisioning/execution.rs) owns
  strict Execute/Inspect envelopes for the exact reserved original. Execute may
  start only a newly armed Pi text original; Inspect and duplicates are reads,
  never restart permission. The existing `AcceptedInProcess` tag projects durable
  historical native-ACK evidence, including after restart: its original service
  epoch/generation/opening/request/dispatch revision grants no current runtime
  authority, draft handoff or task completion. Execute/Inspect prefer it over
  stale process state. Unknown remains uncertain; neither Reserved nor Missing
  permits automatic replay or draft clearing. Unsupported peers refuse.
- Every enum is internally tagged (`kind`/`state`) and every string identity is
  validated when converted from the wire.
- `TryFrom<Wire*>` validates; `From<&api::*>` is total. Unsupported API variants
  are named in the error instead of being mapped to a success.
- The additive `discover_session_commands` and `create_session_with_project_agent`
  commands preserve single original request custody. Their result DTOs include
  the exact discovery lease or created session. Unsupported peers refuse unknown
  operations; adapters never emulate discovery or atomic creation with split calls.
- Schema 7 makes `WireQueueControlReceipt::recovery` required: `control_clear`
  identifies the control receipt's recoverable payload; `queue_item` identifies
  recovery owned by the original item receipt. Observer request translation does
  not change this tag or the stable operation ID. Missing/unknown ownership is
  rejected, not defaulted. Older peers fail schema negotiation before execution;
  request/operation inequality is never used to guess recovery ownership.
- Schema 6 adds independent `recovery.acquire`/`recovery.release` custody and
  `WireCommandRequest::recovery_grant` for claim/ACK commands. The authenticated
  connection, workspace and exact live grant must match. Claims return stable
  transfer/claim identities and authoritative payloads; ACK carries the matching
  claim token. Only the observer request ID is translated, never the transfer or
  claim token. Older peers must fail negotiation rather than use unowned ACKs.
- Schema 5 binds permission decisions to the exact connection/workspace grant in
  `WireCommandRequest::permission_grant`. Missing, released or foreign grants are
  refused; a queued decision cannot borrow a newly acquired grant. Older peers
  must fail schema negotiation rather than silently ignoring this authority.
- Schema 4 adds daemon PTY mappings with the retained byte window used by a
  newly connected observer. Schema 3 adds backend-owned `SettingsControls` and exact `SettingAction` DTOs
  to the command/query/result catalog, streaming subscriptions and request
  cancellation. Older schemas are refused before execution rather than silently
  dropping composer controls. Message/session clocks cross as
  bounded producer-relative milliseconds, never as a receiver-local default.
  Physical execution remains daemon-owned; wire DTOs do not execute it.
