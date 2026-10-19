# Main-owner registry/restore slice

## Status and current direction

Partial implemented delivery, not C1/core acceptance. The main session took over
after run `c5ad53ec-719a-48a3-aa47-e4ab220f037a` failed automatic acceptance for
missing command evidence. It preserved the native failure and session rather
than fabricating evidence. The [D4 direction](./core-migration-no-compat.md)
subsequently removed host API compatibility work.

## Source and assertion mapping

- Framework `registry.rs` now retains concrete scoped `PanelKey` instances,
  injected codecs, kind/name collision checks, exact-view deduplication, encoding
  round trips and owner-supplied leaf validation.
- Framework `dock/restore.rs` implements complete saved preflight before view
  construction and current-tree reconstruction/late replacement preserving live
  order, active indexes and equal-JSON unknown instance identities.
- Framework `dock/placeholder.rs` owns the original placeholder behavior and its
  original payload/focus test. Workspace's private placeholder name refers to
  this moved implementation; it is not a legacy host API facade.
- The 8 accepted snapshot tests remain intact. The placeholder test plus those
  8 tests produce 9 framework unit tests; Workspace retains 13 original tests.
- Three new `tests/public_registration.rs` tests exercise legacy/future keys in
  one actual framework registry, full backend validation with a real contained
  file path longer than 512 bytes, persisted future `id` rejection at 513 bytes,
  duplicate preflight without constructing placeholders, foreign-scope refusal,
  and exact live future-slot replacement after movement with retained unknown
  peers. These are registry/restore proofs, not complete page-factory/host proofs.
- D4 withdrew the provisional Workspace registry facade. Its original source is
  byte-exact to the pre-edit packet, SHA256
  `7063e844e9deae6299447342f508f4a57001c524c4e846a9d764b20ff5a60b4a`.
  Workspace's 13 current tests therefore exercise the original host; they do not
  prove adoption of the new framework engine.

## Commands run

Post-D4 command receipts all exit 0:

```sh
rustfmt --edition 2024 --config skip_children=true --check crates/minipi-ui-framework/src/lib.rs crates/minipi-ui-framework/src/identity.rs crates/minipi-ui-framework/src/registry.rs crates/minipi-ui-framework/src/dock.rs crates/minipi-ui-framework/src/dock/restore.rs crates/minipi-ui-framework/src/dock/placeholder.rs crates/minipi-ui-framework/tests/public_registration.rs crates/minipi-workspace-ui/src/registration.rs
cargo check -p minipi-ui-framework -p minipi-workspace-ui --all-targets --locked --offline -j1
cargo clippy -p minipi-ui-framework -p minipi-workspace-ui --all-targets --all-features --locked --offline -j1 -- -D warnings
cargo test -p minipi-ui-framework -p minipi-workspace-ui --all-targets --locked --offline -j1 -- --test-threads=1
```

Tests: 9 framework unit + 3 public registry + 13 original Workspace = 25 passed.
One earlier new-test run failed because the fixture used a Tabs root where full
canonical validation requires Stack. Corrected the fixture; validation unchanged.
Existing unused workspace-dependency/future-incompatibility warnings remain.

Logs and exact exits:
`/var/folders/z1/x_q902n155vc8_nypm6nw_sc0000gn/T/minipi-ui-host-c1-0ppnwvef/core-main-57kv26sy/commands/direct-migration-*`.
The unchanged original baseline was not rerun as baseline preparation.

## Preservation and next inputs

The accepted lock remains
`40d8ac6f815b285bb515781b0e0c9e18b951998b2e70f9c45b9fe8332af0b95d`.
No staging/reset/restore/stash/commit/push commands were issued. A later
observation found changed staged inputs, including other task work; attribution
is unknown. Preserve them, do not restore the older index. The next input packet
captures the actual current raw index, logical entries, full staged patch, source
hashes/modes and 14 source files:
`/var/folders/z1/x_q902n155vc8_nypm6nw_sc0000gn/T/minipi-ui-host-c1-0ppnwvef/core-main-57kv26sy/direct-input`.
Logical index entries SHA256:
`7b31d364025087c75a9489a32ea49d14c2fb84e569eb311d8828c669a2395759`.
Full-index/no-external-diff staged patch SHA256:
`1db406abfb647c6d057fdc179dfe7e6c4bf7b0e97931d25efb2b59f50f0e52ed`.

Remaining core work: real standard `PanelRegistration`/presentation builder,
exact original close protocol with pending/cancel/refuse/accept suppression,
connected `DockHost`, registered factories and correlated late completion,
generic renderer/action injection, public page/lifecycle tests and fresh review.
No empty Window modules. Consumers remain queued until that connected core is
implemented and reviewed; C1/C2–C4/B5 acceptance remains open.
