# C3 Execution

Entry: parent final-plan approval and accepted C1/C2 interfaces/source receipts.
Read the full applicable UI guide and the active child-Stream contract before
touching its adapter; product changes remain with that task.

1. Capture the current feature/Application inputs and original behavior tests.
2. Add Files adapter and thin retained-editor Panel; drive dirty close decisions.
3. Add Subagents/Agent registration and preserve drawer/float/child view semantics.
4. Finish Application scoped factories/close/restore and Workspace group actions.
5. Exercise all pages in real mixed Dock fixtures across split activation,
   workspace selection, late restore, actual close decisions and repeated opens.
6. Remove superseded generic sources only after all actual callers migrate;
   compare delivered paths/dependencies and original test mapping with the tree.

Run serially:

```sh
cargo fmt --all -- --check
cargo check -p minipi-ui-framework -p minipi-files-ui -p minipi-subagents-ui -p minipi-workspace-ui -p minipi-app-ui -p minipi-desktop --all-targets --locked --offline -j1
cargo clippy -p minipi-ui-framework -p minipi-files-ui -p minipi-subagents-ui -p minipi-workspace-ui -p minipi-app-ui -p minipi-desktop --all-targets --all-features --locked --offline -j1 -- -D warnings
cargo test -p minipi-ui-framework -p minipi-files-ui -p minipi-subagents-ui -p minipi-workspace-ui -p minipi-app-ui -p minipi-desktop --all-targets --locked --offline -j1 -- --test-threads=1
```

Keep original failing receipts and avoid attributing unrelated repairs to this
child. Roll back only exact owned adaptations, preserving concurrent feature work.
