Status: BLOCKED

Implemented a connected initial `DockHost` and close protocol over the existing framework registry/restore engine. **The requested complete public core remains unfinished**, so this is not a core acceptance handoff. There is no external blocker or pending approval.

Current changes:

- `panel.rs` adds retained `PanelRegistration::from_panel`, adapting an existing Kit Panel entity and capturing its exact removal operation.
- `close.rs` adds opaque `CloseRequest` and `CloseResolution::{Pending, Accepted, Cancelled, Refused}`.
- `dock.rs` adds `DockHost`, using the existing `PanelRegistry` for open, dedup/select, capture, saved restore, and live rebuild.
- Close admission suppresses repeated requests for a pending logical key. Resolution verifies the original host, request sequence, exact registry registration, and exact currently mounted view before removal.
- `tests/host_lifecycle.rs` proves duplicate open, pending suppression, cancellation, rejection of a cancelled request’s later acceptance, accepted removal, and repeated-resolution rejection through the public API.

The lifecycle test uses direct public method calls. It does **not** establish painted close-control routing, focus/activation retention, cross-host rejection, replacement fencing, factory completion, or unknown-leaf close behavior.

Read the complete direct handoff, D4 migration decision, main delivery receipt, and current registry/facade/Dock sources. Preserved the existing registry, restore, snapshot, fixtures, and original assertions. No Workspace compatibility facade was added. No excluded feature, consumer, Window, root manifest, or lockfile was edited.

Commands run:

| Command | Exit | Evidence |
|---|---:|---|
| `cargo check -p minipi-ui-framework --all-targets --locked --offline -j1` | 0 | `/tmp/minipi-core-direct-logs/check.log`, `.exit` |
| `cargo test -p minipi-ui-framework --all-targets --locked --offline -j1 -- --test-threads=1` | 0 | `/tmp/minipi-core-direct-logs/tests.log`, `.exit` |
| `cargo clippy -p minipi-ui-framework --all-targets --all-features --locked --offline -j1 -- -D warnings` | 0 | `/tmp/minipi-core-direct-logs/clippy.log`, `.exit` |
| `rustfmt --edition 2024 --config skip_children=true --check crates/minipi-ui-framework/src/lib.rs crates/minipi-ui-framework/src/panel.rs crates/minipi-ui-framework/src/close.rs crates/minipi-ui-framework/src/dock.rs crates/minipi-ui-framework/tests/host_lifecycle.rs` | 0 | `/tmp/minipi-core-direct-logs/fmt.log`, `.exit` |

Owned files were formatted with `rustfmt --edition 2024 --config skip_children=true` before these checks. Tests passed: **9 existing unit + 3 existing public registration + 1 new lifecycle = 13**. The unchanged Workspace baseline was not rerun. No callable LSP diagnostic tool was exposed; command-line compilation and Clippy provide the verification reported here.

Preservation evidence matches the direct-input receipt:

- Full-index staged patch SHA256: `1db406abfb647c6d057fdc179dfe7e6c4bf7b0e97931d25efb2b59f50f0e52ed`.
- Cargo.lock SHA256: `40d8ac6f815b285bb515781b0e0c9e18b951998b2e70f9c45b9fe8332af0b95d`.
- No staging, reset, restore, stash, commit, push, merge, branch switch, or desktop automation occurred.

Remaining core work includes standard Render/Focusable content adaptation and `PanelPresentation`, actual mounted close controls, registered factories and correlated late completion, exact unknown-slot close support, generic Material skin with injected actions, and the required painted lifecycle/focus/stale-target proofs. `DockHost::open` currently returns an error for a retained registration whose view is no longer mounted; that behavior also needs review against remount requirements.

The original Workspace engine remains for unmigrated callers under D4. Consumers must remain queued until the complete framework core is implemented and independently reviewed. Prior failure reports remain unchanged.