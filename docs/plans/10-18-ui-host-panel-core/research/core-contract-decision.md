# C1 Identity Contract Clarification

## Request and Decision

Native request `1ae3615d-d2ab-42a8-b13c-6095ec6dcb7b` from core continuation
`8bc099de-f0d0-490e-9ec6-6bff12d32e7c` proposed public key-parameterized host,
registry and close types to preserve unchanged Workspace callers. No source had
changed in that continuation before the request.

Parent replied through the owning native supervisor channel: retain the reviewed
concrete `PanelKey` live engine and use data-only Workspace compatibility
conversions. This clarifies the approved design/codec rule; it does not change
product scope, owners, target tree or the v1 public contract. No additional user
approval or material planning change is required.

## Reason

The approved codec design requires existing legacy kinds and newly registered
kinds to coexist in the same scoped host. A host specialized on the closed
`WorkspaceTabKey` enum cannot represent an arbitrary future kind without
extending that enum or introducing another path. A shared generic implementation
would not remove this representability restriction from the legacy instance.
Injected codecs should yield the same framework `PanelKey` representation.

## Compatibility Rules

- Workspace may wrap one concrete `DockHost`, preserving old entry points through
  key/payload conversions and configuration. No second retained panel map,
  recursive restore tree or close/pending-state engine is allowed.
- A Workspace-only compatibility `CloseRequest` may expose the current
  `Option<WorkspaceTabKey>` projection and required display metadata, while
  retaining the original opaque framework request. Resolution/removal forwards
  that exact request, never a request reconstructed from its logical key.
- Host/scope/request/exact-registration fences and pending suppression remain
  exclusively with the framework. The wrapper grants no independent removal or
  feature resource authority.
- `is_unavailable` and saved-slot status derive from the original framework
  request. A registered future key lacking a legacy projection is not an
  unavailable slot. Project saved legacy identities only through their codec.
- Compatibility presentation helpers adapt callbacks into framework-owned
  presentation. They do not copy its renderer or close implementation.
- Generic content builder functions and private helpers remain available;
  public live-key/host/registry/close types remain concrete.

## Execution

The same live writer can continue its original grant immediately with the
supervisor's self-contained reply. Previously verified reads and snapshot gates
remain reusable. Only a concrete unrepresentable caller signature or unresolved
identity/fence conflict warrants another contract escalation. Core and consumer
acceptance remain open until their actual implementation and verification.
