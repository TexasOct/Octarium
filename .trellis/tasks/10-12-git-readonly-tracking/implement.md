# Git tracking execution plan

Dependency: backend read/parsing can be developed independently. Complete shared sidebar/dock/persistence integration after language and preview deliveries; do not infer scheduling from parent links.

1. Read parent plan, backend/API boundary specs and source-backed Git machine-readable research.
2. Define neutral repository/worktree/status/diff/graph contracts using existing identity/facade patterns.
3. Add installed Git capability checks and bounded/cancelable query adapter with optional index refresh disabled.
4. Verify typed parsing against real fixture repositories, correct path scope and staged/unstaged/conflict semantics.
5. Add generation-bound observation/refresh and stable-tip paginated graph data.
6. Integrate Files/Git sidebar, status aggregation, branches/worktrees, graph/unified diff panels and neutral restore data.
7. Route worktree opening through validated registry/navigation; preserve draft and stale-callback guards.
8. Execute G1–G7 and parent AC17 controls, then complete full-scope review and required gates.

```sh
cargo test -p minipi-backend --lib workspaces:: --locked --offline -j1 -- --test-threads=1
cargo test -p minipi-backend --lib files:: --locked --offline -j1 -- --test-threads=1
cargo test -p minipi-ui --lib ui::workspace:: --locked --offline -j1 -- --test-threads=1
cargo test -p minipi-ui --lib ui::files:: --locked --offline -j1 -- --test-threads=1
cargo test -p minipi-ui --test ui_architecture --locked --offline -j1
```

Add actual Git fixture/parser/panel test filters after module creation and apply parent fmt/check/clippy/test gates. Retain raw command errors, true stale-result rejection and source-bound index/ref observations. No fake snapshots as substitutes for real Git acceptance.
