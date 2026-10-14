# Implementation and verification

1. Capture the current dirty source/index baseline outside the repository; retain the original diagnosis receipts.
2. Backend component: add a red first-prompt-to-thinking regression using a real controlled offline catalog and actual issued runtime receipts; implement automatic current-generation settings initialization; verify capability recovery, stale replies and unchanged delivery/selection ownership. Run Backend session/settings/first-prompt coverage serially.
3. UI component: add painted Stop/settlement regressions for both queue modes and images, and an empty clear_queue overwrite regression; implement visible payload continuity with consistent idle Prompt ownership and merge restoration; update the superseded running-to-idle expectation while retaining its independent-draft and next-keystroke assertions. Run panel/controller/resource regressions.
4. Integrate only after both durable component handoffs. Review task-only differences against captured baseline, including original assertions and scopes.
5. Trellis checker: read full applicable contracts; inspect typed and legacy data flow; fix only in-scope findings; run focused and broader affected-package tests, architecture checks, formatting, compilation, strict Clippy, and active LSP diagnostics where available.
6. Update executable settings/draft contracts with the final verified behavior, preserving historical evidence and broader open gates. Report actual checks and any unrelated baseline limitations. Leave edits unstaged and uncommitted.

## Commands

Use `--locked --offline -j1` and `-- --test-threads=1`. Keep one Cargo owner at a time. Capture full logs outside the repository and return summaries.

- `cargo test -p minipi-backend --lib --locked --offline -j1 -- --test-threads=1`
- `cargo test -p minipi-ui --lib ui::sessions --locked --offline -j1 -- --test-threads=1`
- `cargo test -p minipi-ui --test ui_architecture --locked --offline -j1 -- --test-threads=1`
- `cargo check -p minipi-backend -p minipi-ui --all-targets --locked --offline -j1`
- `cargo clippy -p minipi-backend -p minipi-ui --all-targets --locked --offline -j1 -- -D warnings`
- Scoped rustfmt and diff whitespace checks for task-owned changes.

Initial diagnosis encountered an unrelated missing AppView import in a chrome test. Preserve any original failure and classify whether it still exists before using a scoped test-enabling change. Do not suppress warnings or remove tests. Broad workspace gates are useful only after affected-package gates; do not claim whole-workspace acceptance from scoped passes.
