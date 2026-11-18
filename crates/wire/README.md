# octarium-wire
[Core index](../../docs/code-index/README.md)
Typed business vocabulary shared by the client and the local daemon. It keeps
`octarium-api` out of the envelope: DTOs are owned, tagged and validated, and
`octarium-api` conversions happen at the adapter edges.
| Entry | Purpose |
| --- | --- |
| [src/lib.rs](src/lib.rs) | `WireEnvelope` and the schema window (`MIN_WIRE_SCHEMA_VERSION`, `WIRE_SCHEMA_VERSION`, `schema_is_supported`, `check_schema`); module routes and nothing else |
| [src/catalog.rs](src/catalog.rs) | Query/command/result DTOs, capabilities, bootstrap and workspace lifecycle |
| [src/conversation.rs](src/conversation.rs) | Owned transcript, timeline, activity and conversation snapshot DTOs; [src/conversation/patch.rs](src/conversation/patch.rs) conversation field and exact-tail timeline patches; [src/conversation/notice.rs](src/conversation/notice.rs) message notices |
| [src/conversation/history_preview.rs](src/conversation/history_preview.rs) | Owned saved-session preview source, recorded selections and preview |
| [src/subagents.rs](src/subagents.rs) | Owned subagent observations, inspections and requests |
| [src/lifecycle.rs](src/lifecycle.rs) | Retained outcomes, cancellation, permissions, models, settings controls and subscriptions; [src/lifecycle/controls.rs](src/lifecycle/controls.rs) advertised controls |
| [src/session.rs](src/session.rs) | Session snapshots, openings, settings intents and queue payloads; [src/session/patch.rs](src/session/patch.rs) cursor-fenced subscription-local field replacements; [src/session/reading.rs](src/session/reading.rs) service-persisted message keys, read state and unread counts |
| [src/files.rs](src/files.rs) | File preview, save targets, fingerprints and loaded/stat answers; [src/files/access.rs](src/files/access.rs) editor/image access and directory watches |
| [src/git.rs](src/git.rs) | Git jobs, observations and mutation receipts |
| [src/pty.rs](src/pty.rs) | PTY mappings, redacted output grants and terminal snapshots |
| [src/registry.rs](src/registry.rs) | Registry snapshots/removal, captured authority, import and project validation |
| [src/clock.rs](src/clock.rs) | Bounded elapsed/remaining millisecond values for producer-relative clocks |
| [src/error.rs](src/error.rs) | Error codes, conflicts, limits and `WireBackendError` |
| [src/ids.rs](src/ids.rs) | Validated backend/service/workspace/session/file identities and terminal agent snapshots |
| [src/numeric_map.rs](src/numeric_map.rs) | Private JSON object encoding for maps keyed by integer block indexes |
## Module routes
Every business domain is a module and every type is reached through its owner:
`octarium_wire::catalog::WireCommand`,
`octarium_wire::session::WireSessionUpdate`,
`octarium_wire::session::WireFieldUpdate`,
`octarium_wire::files::WireFileAccess`,
`octarium_wire::registry::WireCapturedRegistryAuthority`.
`octarium_wire::*` and `octarium_wire::Wire<Domain>` paths do not exist; the
crate root exposes only the schema entry points and [`WireEnvelope`](src/lib.rs).
Child modules are private implementation files re-exported by their owner, so
the owner path above is canonical and the file name still names the module.

## Rules
- Current schema/min is 21/21: upgrade client and daemon together.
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
