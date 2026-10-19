# C1 Design

The [parent design](../10-18-ui-host-framework/design.md) and
[target tree](../10-18-ui-host-framework/implement.md#target-file-tree) are
authoritative; this child does not redefine either.

- Own `minipi-ui-framework` identity/panel/registry/close/dock/snapshot modules
  and their public registration, restore and lifecycle tests.
- Own initial Session/Terminal `host.rs` adapters and the minimum application
  registration changes needed to use them. Preserve original feature state.
- Move generic Workspace registry, renderer, placeholder and conversion code
  according to the parent migration table; Workspace scope/actions remain above.
- Inject group toolbar builders and localized labels into generic presentation.
  No concrete feature intent or AppView enters the framework.
- Enforce [codec rules](../10-18-ui-host-framework/research/codec-compatibility.md).
  UI factory recognition is separate from backend resource authorization.
- Pending restores and closes capture scope/request/exact registration; compare
  the current live tree before adoption/removal. Unknown equal JSON leaves are
  distinct mounted instances.
- Live host/registry/close identities stay concrete `PanelKey`. Features adopt
  this contract and original requests directly. The user's D4 instruction
  supersedes earlier compatibility-wrapper permission; awaiting pages keep
  their original implementation without a new host API facade. See the
  [migration decision](./research/core-migration-no-compat.md).

Do not declare C2's empty window modules in advance. C2 consumes the delivered close protocol.

## Retained registration retirement

An omitted layout leaf remains retained so normal remount preserves its entity.
After the original feature owner settles resource release, it may call
`DockHost::retire_detached(&PanelRegistration, &App) -> bool`. This narrow
operation removes only the exact retained registration when it is absent from
the live area. A foreign, mounted, retired or replaced registration is refused;
the operation neither admits nor performs resource shutdown. Pending close and
restore requests remain governed by their original instance fences.

Every public admission path, including `open`/`open_at`, must refuse replacing
an unavailable leaf with the same key while that leaf's close is pending.
Cancellation permits later admission; acceptance removes that original slot.
These refinements retain the existing crate ownership and resource authorities.
