# B2-L activation blocked on the concurrent UI session

Recorded 2026-10-09 by the parent session (TexasOct, task
`10-04-extract-backend-capabilities`). This is a status record, not a code
change and not an acceptance claim.

## State

The deferred B2-L desktop activation (sub-steps (a) bootstrap/migration
activation and (b) `SessionController`→API driver swap, inventoried in
`B2-L-desktop-activation-remaining.md`) could not start. The writer that was
dispatched for it made **no source edits** and stopped in a holding state.

No source was changed for this attempt. HEAD is still
`8c659c50b852fc8458f0c9f180022a932c3ae30b`; nothing was staged, committed or
pushed. Evidence logs from the attempt are under
`/Users/texas/Workspace/.minipi-ui-recovery/b2-l-evidence/`.

## Blockers

1. **The unrelated UI-styling session is still actively editing this checkout.**
   `crates/minipi-ui/src/ui/workspace/dock/skin/tests.rs` (untracked, owned by
   that session) advanced its mtime (02:21:54 → 02:22:57) while the writer
   watched it. It is a live writer, not the stopped session the dispatch brief
   assumed.

2. **`crates/minipi-ui` does not currently compile for tests.** The same file
   fails with `rustc` error `E0277` at `dock/skin/tests.rs:63` (`view.update_in`
   needs `VisualContext`; a `VisualTestContext`/`Context` mismatch). This is the
   single error blocking `cargo test -p minipi-ui --no-run`, so **no** minipi-ui
   test target builds.

## Impact

- Sub-step (b) must preserve and relocate 107 controller tests
  (`ui/sessions/controller/tests/*`) and 90 app tests (`ui/app/tests/*`); none of
  them can run while the crate does not build.
- Any `minipi-ui` edit would race an active writer, risking exactly the
  two-authorities / weakened-test / placeholder states the task forbids.

## Baseline that is still green (blocker is isolated)

- `cargo check --workspace --lib --locked --offline -j1` → exit 0.
- `cargo test -p minipi-api -p minipi-backend --locked --offline -j1` → exit 0;
  api 14/0, backend 212/0.
- `cargo test -p minipi-ui --no-run` → exit 101, blocked solely by the external
  `dock/skin/tests.rs` file.

## Recommended sequence

1. Wait until the concurrent UI-styling session lands a compiling tree (or is
   stopped), so `cargo test -p minipi-ui` builds.
2. Re-dispatch B2-L activation as **(a) first** on that green tree — metadata
   activation, `LocalBackend` bootstrap in `shell/persistence.rs`,
   `app/services.rs`, desktop worker ownership — verified by its own focused
   tests.
3. Then run **(b)** as a separate bounded pass (UI `SessionController` driver
   swap, `close.rs`/`switch.rs` API receipts, the remaining Command/Query arms,
   with the test move inventory), so neither pass leaves two authorities.

Fixing the external session's compile error (option C in the writer's request)
was declined: that file is another writer's work in progress, and editing it
would be an out-of-scope change to a file this task does not own.
