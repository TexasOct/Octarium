# Main delivery: registered factories and original-request completion

Implemented the [parent restore contract](./core-restore-contract.md) in the same
framework engine. No consumer/Window adoption or final independent core review
is claimed. The main session remains sole framework source/Cargo owner.

## Implemented path

`PanelRegistry::register_factory` binds once to an already registered kind;
duplicate/unregistered factory claims are refused. Feature acquisition context
is captured by its actual owner. No business-kind dispatch or backend authority
is introduced in framework production code.

The direct `DockHost::restore` interface now takes the owner's canonical
validation callback, preflights the entire UI tree, then installs placeholders
and invokes factories. Its result is a must-use `RestoreReport`. No compatibility
overload or awaiting-page facade preserves the provisional interface.

Original opaque `RestoreRequest` values fence host, sequence, concrete scoped key,
exact live view and original saved leaf. Ready and delayed results both enter
`complete_restore`. A pending close refuses adoption while returning the original
registration intact; cancellation allows the same completion afterward. Accepted
close, replacement, replay, old failure, same-key reopen and foreign hosts reject
old requests. Actual placement/indexes/unknown peers remain live and unchanged.
Focused placeholders transfer focus to ready content; unrelated focus stays put.

Explicit `Unavailable(reason)` / `fail_restore` records settled owner failure,
queryable through `restore_failures`. Explicit retry creates a fresh request;
pending work cannot start duplicate factory work. Old failures cannot overwrite
the new request. The owner presents its reason and settles its actual feature
resources; framework does not infer cancellation or shutdown.

Synchronous rejected registrations are returned in `RestoreReport::rejected`.
Later admission errors accumulate in `admission_errors` instead of discarding
earlier resource outcomes by returning an error after acquisition has started.
Every individual target is rechecked before its factory runs, so a callback that
removes another saved slot cannot cause that stale slot to acquire resources.

## Real measured-geometry correction

A new rendered test preserved moved order/active index but originally failed:
the live on-screen split sizes were 960/960 while rebuilt declared sizes became
400/400. Locked Kit `dock_area.rs:790–859` confirms `layout()` retains declaration/
last-drag sizes, while `dump()` resolves every split's actual measurements.

`dock/restore::live` now pairs one immutable current `DockArea::dump` with the
current tree's exact PanelIds and retained view pointers. It reconstructs measured
sizes/current indexes without a second mutable layout and preserves equal unknown
instances. The full before/after layout equality assertion remains and passes.
Original zero-size **wire conversion** assertions remain unchanged. New fixtures
use explicit positive sizes because Kit correctly resolves auto/zero loaded
sizes to its visible minimum; the original failed zero-to-visible receipt remains.

## Verification and preservation

Added two fixed JSON fixtures and five `restore_compatibility` public tests:

- Actual full `WorkspaceSnapshotAdapter::validate_for_restore` precedes ready/
  pending factories; new kind and unmigrated Session/File leaves share one live
  host; adoption preserves moved layout, focus and exact equal unknown peers.
- Canonical oversized ID/path escape and UI-codec duplicate preflight call no
  factory and leave the original area unchanged. Codec/factory claim collisions
  retain the original binding.
- Settled failure, retry, old failure refusal, actual painted pending close,
  cancellation, same completion adoption and unrelated focus retention.
- Actual painted accepted close, same-key reopen, late result refusal, host
  identity refusal even with equal scope/key/sequence, and successful fresh result.
- A ready result rejected after its slot disappears remains alive in the returned
  report even when the next target's admission fails. Only one factory acquires.

All final affected commands exited 0:

```sh
cargo check -p minipi-ui-framework -p minipi-workspace-ui --all-targets --locked --offline -j1
cargo clippy -p minipi-ui-framework -p minipi-workspace-ui --all-targets --all-features --locked --offline -j1 -- -D warnings
cargo test -p minipi-ui-framework -p minipi-workspace-ui --all-targets --locked --offline -j1 -- --test-threads=1
```

Owned-file `rustfmt --edition 2024 --config skip_children=true --check` exited 0.
Totals: framework 9 unit + 1 original lifecycle + 4 painted + 3 registration +
5 factory tests, plus original Workspace 13 = **35 passed**. Parent active LSP on
the seven changed Rust paths: clean=7, findings and all other outcomes=0. Original
failed test receipts were kept. This is virtual-window/core evidence, not feature
resource lifecycle, native Window or integrated C1 acceptance.

Frozen source/hashes/modes, command logs/exits, index entries and staged patch:
`/var/folders/z1/x_q902n155vc8_nypm6nw_sc0000gn/T/minipi-ui-host-c1-0ppnwvef/core-main-57kv26sy/restore-main-verified`.
Accepted lock/index/staged patch still match `40d8ac6f...`, `7b31d364...`,
`1db406ab...`; complete hashes are in the packet manifest. Original Workspace
registration remains `7063e844...`. No excluded source/manifests/external package
records or Git staging were changed. Continue generic Material actions and
integrated public documentation/proofs before the independent core reviewer.
