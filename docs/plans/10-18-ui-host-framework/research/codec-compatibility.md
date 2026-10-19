# Extensible Page Registration Without a Layout Format Change

## Sources and Scope

Read current source on 2026-10-18; this is a design conclusion, not a test receipt.

- `crates/minipi-domain/src/workspace/dock.rs:135`: size/header validation.
- `crates/minipi-domain/src/workspace/dock.rs:148`: legacy typed payload decoding.
- `crates/minipi-domain/src/workspace/dock.rs:234`: future-kind allowed fields.
- `crates/minipi-domain/src/workspace/dock/payload_wire.rs:39`: unknown raw values.
- `crates/minipi-backend/src/workspaces/dock.rs:507`: recursive validation.
- `crates/minipi-backend/src/workspaces/dock.rs:573`: legacy identity/availability.
- `crates/minipi-backend/src/workspaces/dock.rs:640`: future-kind path validation
  and raw unavailable descriptors.

## Existing Limits

Legacy kinds are session/subagents/agent/file/terminal, with fixed panel names and
typed fields. These retain their existing encoder output and domain keys.
Unknown kinds accept only `kind`, optional `id`, and optional `path`.

- Entire payload: at most 16 KiB.
- Kind: nonempty, at most 64 UTF-8 bytes, no control characters.
- Optional id: nonempty string, at most 512 UTF-8 bytes, no control characters.
- Optional path: valid WorkspaceFileId; restore validates containment through the
  real resolver. A path field does not grant permission to open a file.
- Panel name: nonempty, at most 128 UTF-8 bytes, control-free, not a container name.
- Current recursive limits remain: depth 32, nodes 2048, open leaves 256.

Future kinds currently produce Unavailable descriptors with their original raw
leaf and no WorkspaceTabKey. This is the canonical storage/availability result,
not a prohibition on a UI-registered page understanding that leaf later.

## Chosen Design

1. Use framework-local `PanelKind` and `PanelKey` for live hosting. Keys are scoped
   by the original host binding and do not enter domain as GPUI-bearing types.
2. Feature registrations supply the `(panel_name, persisted kind)` association,
   key decoder, encoder and restore factory. Duplicate kind/name claims fail
   deterministically; reserved legacy kinds cannot be claimed by another page.
3. Legacy adapters keep exact existing names/fields and convert domain keys at
   the feature/application boundary. No new business enum branch is required
   inside the generic framework when adding a kind.
4. A new sample page can use, for example,
   `{"kind":"minipi.sample.v1","id":"sample-1"}` under its registered panel name.
   Version is expressed in the new kind's spelling; do not add a rejected
   `version`, `state`, `sessionId` or arbitrary `data` field to a future leaf.
5. Validate the complete saved workspace through its existing owner first. UI
   registration may then claim a future leaf using its original host scope.
   The factory separately validates its key and resource availability using
   injected owners. It does not rewrite the backend validation result or bypass
   file/session authorization. Unregistered, invalid-version or unavailable
   registered pages retain their raw leaf and explicit placeholder/error.
6. Preflight all registered decoded logical keys in the generic host before
   installing a layout. Backend currently deduplicates only legacy keys; future
   kind duplicates therefore also need UI-host preflight. No partial tree is
   installed on a collision. Unregistered unknown leaves remain separate
   instances even when their JSON is equal.
7. Extra transient view state stays with retained feature entities. Existing
   persisted drafts/preferences keep their existing client stores. Persistent
   arbitrary new page state is not promised by this delivery; it needs an
   explicitly designed store or later compatible format extension.

## Required Proofs

- Legacy fixture JSON values/schema round-trip exactly through the new live
  adapter and existing canonical writer; live geometry normalization is qualified.
- Full canonical validation accepts the new sample leaf, with no changes to the
  domain business enum or persisted schema.
- The same UI registration saves/restores its sample and preserves its key.
- Unknown/no-factory, duplicate keys, wrong panel-name association, reserved kind
  collision, oversized id/kind and escaping path follow explicit errors or
  placeholders without mutating the mounted layout.
- Factory completion after slot close/replacement cannot adopt into another
  instance or scope; original admitted work still settles with its owner.
- New-page integration edits only feature implementation/registration and app
  composition, not framework dispatch or backend/domain business-kind enums.
