# C2 Execution

Entry: C1 accepted delivery and parent final-plan approval. Preserve its exact
interface/input receipt and read the complete applicable UI/Root guideline.

1. Map the owned paths to parent P2 and freeze live launch/chrome inputs.
2. Add the real generic window constructor and close-interception implementation.
3. Compose Application's root with existing Shell slots and original policies.
4. Update Desktop bootstrap to the actual Application facade and compile main.
5. Drive actual controls in two isolated TestPlatform roots: focus, overlays,
   supplied-Window callbacks and all close outcomes with retained original state.
6. Verify target paths, original chrome assertions and scoped receipts.

Run serially:

```sh
cargo fmt --all -- --check
cargo check -p minipi-ui-framework -p minipi-shell-ui -p minipi-app-ui -p minipi-desktop --all-targets --locked --offline -j1
cargo clippy -p minipi-ui-framework -p minipi-shell-ui -p minipi-app-ui -p minipi-desktop --all-targets --all-features --locked --offline -j1 -- -D warnings
cargo test -p minipi-ui-framework -p minipi-shell-ui -p minipi-app-ui -p minipi-desktop --all-targets --locked --offline -j1 -- --test-threads=1
cargo build --bin minipi-ui --locked --offline -j1
```

Report actual OS/platform checks only when performed through authorized tools.
Virtual roots alone cannot close native evidence. On rollback restore only this
child's window/launch changes, preserving original resources and C1 delivery.
