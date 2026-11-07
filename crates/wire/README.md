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
| [src/payload.rs](src/payload.rs) | Openings, settings, queue receipts, history previews and release authority |
## Rules
- `WIRE_SCHEMA_VERSION` is checked on every request and on the bootstrap; a
  mismatch is refused before the backend executes anything.
- Every enum is internally tagged (`kind`/`state`) and every string identity is
  validated when converted from the wire.
- `TryFrom<Wire*>` validates; `From<&api::*>` is total. Unsupported API variants
  are named in the error instead of being mapped to a success.
- Schema 4 adds daemon PTY mappings with the retained byte window used by a
  newly connected observer. Schema 3 adds backend-owned `SettingsControls` and exact `SettingAction` DTOs
  to the command/query/result catalog, streaming subscriptions and request
  cancellation. Older schemas are refused before execution rather than silently
  dropping composer controls. Message/session clocks cross as
  bounded producer-relative milliseconds, never as a receiver-local default.
  File watch, Git and terminal-process execution remain outside the wire claims.
