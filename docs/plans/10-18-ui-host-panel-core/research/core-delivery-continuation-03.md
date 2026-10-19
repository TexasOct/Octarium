Status: BLOCKED

**The assigned core stage remains incomplete.** This run added scoped identity types and obtained a concrete-key compatibility decision, but did not complete the single-engine migration. There is no unresolved infrastructure, lock, or ownership blocker; this is unfinished implementation, not an accepted core handoff.

Read the complete `research/core-continuation-03.md` and reused the verified prior reads, preserved snapshot increment, original assertion mapping, and passing baseline receipts.

The supervisor confirmed that framework public types must use concrete `PanelKey` identities. Workspace compatibility requests may retain a read-only legacy projection alongside the **original framework close request**, forwarding that request without reconstructing its identity or fences. Public key-generic host types were rejected because legacy and future registered kinds must coexist in one concrete host.

Changes in this continuation:

- Added `crates/minipi-ui-framework/src/identity.rs` with `PanelKind`, opaque `HostScope`, and scoped `PanelKey`.
- Updated the framework facade to export those types.
- `PanelKind` validates nonempty, control-free values up to 64 bytes; `PanelKey` validates nonempty, control-free resource IDs up to 512 bytes.
- Preserved the accepted snapshot implementation and all original tests.

These identity types are preparatory API. They are **not yet connected to registration or a DockHost** and do not establish public new-kind integration.

Verification performed:

- `rustfmt --edition 2024 --config skip_children=true crates/minipi-ui-framework/src/identity.rs crates/minipi-ui-framework/src/lib.rs` — exit 0.
- Formatting triggered an automatic pi-lens Clippy edit in the owned identity file, changing `AtomicU64::fetch_update` to `try_update`. The tool returned the complete authoritative file content.
- `cargo check -p minipi-ui-framework -p minipi-workspace-ui --all-targets --locked --offline -j1` — exit 0 after that edit. Full output and exit file are at `/tmp/minipi-core-continuation-03-logs/check.log` and `check.exit`.

No new tests were added or executed in this continuation. The prior eight moved snapshot tests and fourteen Workspace tests remain the accepted pre-existing evidence; they were not rerun or counted as tests of the new identity API.

The original assertion mapping remains unchanged: eight snapshot tests now belong to framework; fourteen tests remain at Workspace. Registry, presentation, close, renderer, placeholder, and Dock source retirement has not occurred.

Remaining obligations are the concrete registry/codecs/factories, content and presentation adaptation, fenced close protocol, sole retained DockHost and atomic restoration, injected generic renderer actions, Workspace compatibility delegation, original-test migration, public new-kind/lifecycle/restore proofs, dependency checks, and complete scoped post-change gates. Session, Terminal, Application, Files, Settings, and Window implementation remain untouched by this run.