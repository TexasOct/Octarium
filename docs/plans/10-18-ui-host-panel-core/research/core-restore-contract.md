# Parent implementation decision: correlated registered factories

This completes the already approved optional factory/restore capability; it is
not a new product scope or a legacy API compatibility layer. The main session
retains the sole framework source/Cargo lease. Consumers and Window stay queued.

## Contract

- Register a pure kind codec and optionally a factory in `PanelRegistry`.
  Factories are closures bound by the actual feature/application owner to its
  acquisition context. Frame keys/requests do not grant backend authority.
- `DockHost::restore` takes an explicit owner validation callback. Run canonical
  validation and complete UI duplicate/shape preflight before factories acquire
  anything. Then install the saved layout using the existing sole restore engine.
  Update the new framework tests to this direct interface; do not add overloads
  or old Workspace facades to preserve the provisional signature.
- A public opaque `RestoreRequest` captures original host/request/key/exact saved
  slot/leaf. `RestoreOutcome` is ready registration, pending, or explicitly
  unavailable with a reason. Ready and later pending results use one completion
  method with identical fences.
- Completion verifies original host/sequence/current pending request, exact live
  slot and leaf, scoped key, registered codec and absence of pending close before
  changing the current live tree. Preserve placement, indexes and unknown peers.
- Rejecting a completion returns the original `PanelRegistration` to its owner;
  the framework does not silently dispose an admitted resource outcome. A restore
  report carries synchronously rejected request/registration pairs. The owner
  remains responsible for settling its actual feature work.
- One host-owned map tracks pending restore correlation and explicit unavailable
  reasons. This is separate from, and never duplicates, close admission authority.
  Closing/removing/replacing a slot retires its correlation. Failed/unavailable
  requests may be retried explicitly; an in-flight pending request must not start
  duplicate factory work. Late failures/completions cannot alter a replacement.
- Factory exceptions represented by explicit unavailable results remain visible
  through derived failure queries with retry/close; no backend or business-kind
  dispatch enters framework. The application owns presentation of owner reasons.

## Source placement and verification

Keep public request/outcome/report and private correlation in substantive
`dock/restore.rs`; kind factory storage stays in `registry.rs`, orchestration in
`dock.rs`. Selected exports live in `lib.rs`. No new empty module is needed.

Tests must use the actual full backend validator for the public factory example,
prove invalid canonical/duplicate input calls no factory, and exercise ready,
pending, explicit failure/retry, moved slots, equal unknown peers, close pending/
cancel/accept, same-key reopen, cross-host and returned rejected registration.
Existing UI-only tests may supply a trivial fixture validator but must not claim
canonical resource authorization. Retain exact original assertions and receipts.
