# C1 Execution

Depends on parent final-plan approval and an attributable live source handoff.
Read parent PRD/design/implement, both research files and the applicable complete
UI guide before source changes; injected prefixes are insufficient.

1. Capture dirty inputs/index and baseline commands. Classify inherited failures.
2. Record exact paths/tests against parent P0/P1 and its migration map.
3. Add the substantive framework core and public facade; preserve dependency pins.
4. Move registry/restore/presentation/skin/snapshot with original assertions.
5. Adapt Session and Terminal and the minimum real application registration.
6. Exercise canonical legacy/future validation, unknown/duplicate/stale cases,
   actual focus/activation and close outcomes through public controls.
7. Check target-tree/retirement conditions and publish scoped source/test receipts.

Parent D4 applies: Session/Terminal adopt the framework directly. Do not build
Workspace host API or close-request compatibility facades for later pages. Keep
their original implementation until direct migration, record transitional
assembly limits, and retire the old generic engine after the final caller moves.

Owned paths: root Cargo manifests; framework core excluding `window.rs`/
`window/`; Session/Terminal `host.rs` and narrow panel exports; Workspace generic
sources being moved; minimum App registration imports. All other feature/resource
internals remain outside scope except a necessary documented interface fix.

Run serially after the crate exists:

```sh
cargo fmt --all -- --check
cargo check -p minipi-ui-framework -p minipi-sessions-ui -p minipi-terminal-ui -p minipi-workspace-ui -p minipi-app-ui --all-targets --locked --offline -j1
cargo clippy -p minipi-ui-framework -p minipi-sessions-ui -p minipi-terminal-ui -p minipi-workspace-ui -p minipi-app-ui --all-targets --all-features --locked --offline -j1 -- -D warnings
cargo test -p minipi-ui-framework -p minipi-sessions-ui -p minipi-terminal-ui -p minipi-workspace-ui -p minipi-app-ui --all-targets --locked --offline -j1 -- --test-threads=1
```

Unrelated failing original tests stay attributed and block claiming their scope
green. C1 exit does not accept C2–C4 or B5. Roll back only exact child-owned edits.
