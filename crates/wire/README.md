# octarium-wire
[Core index](../../docs/code-index/README.md)
Typed business vocabulary shared by the client and the local daemon. It keeps
`octarium-api` out of the envelope: DTOs are owned, tagged and validated, and
`octarium-api` conversions happen at the adapter edges.
| Entry | Purpose |
| --- | --- |
| [src/lib.rs](src/lib.rs) | Schema version, operation names and re-exports |
| [src/catalog.rs](src/catalog.rs) | Query/command/result DTOs, capabilities, bootstrap and workspace lifecycle |
| [src/files.rs](src/files.rs) | File preview, save targets, fingerprints and loaded/stat answers |
| [src/ids.rs](src/ids.rs) | Validated backend/service/workspace/session/file identities and terminal agent snapshots |
| [src/error.rs](src/error.rs) | Error codes, conflicts, limits and `WireBackendError` |
| [src/clock.rs](src/clock.rs) | Bounded elapsed/remaining millisecond values for producer-relative clocks |
| [src/numeric_map.rs](src/numeric_map.rs) | JSON object encoding for maps keyed by integer block indexes |
| [src/conversation.rs](src/conversation.rs) | Owned transcript, timeline, activity and conversation snapshot DTOs |
| [src/subagents.rs](src/subagents.rs) | Owned subagent observations, inspections and requests |
| [src/session_update.rs](src/session_update.rs) | Cursor-fenced subscription-local field replacements |
| [src/payload.rs](src/payload.rs) | Openings, settings, queue receipts, history previews and release authority |
## Rules
- Current schema/min is 13/13: upgrade client and daemon together.
- Schema 13 adds `SessionUpdated`: only changed session fields are transmitted.
  Model/thinking selections, choices and controls are independently replaceable;
  catalog and history updates omit unchanged settings/history/catalog data.
  Bootstrap/new sessions and explicit resync still use full snapshots. Each
  patch names its subscription's last delivered cursor; the daemon advances its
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
