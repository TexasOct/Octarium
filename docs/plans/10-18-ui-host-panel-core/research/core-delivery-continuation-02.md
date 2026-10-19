Status: BLOCKED

Implemented and verified the first extraction: **lossless snapshot conversion now lives in `minipi-ui-framework`**, with all eight original snapshot tests moved intact. Workspace delegates through compatibility exports. The assigned core stage remains incomplete: identity, registration, presentation, close, Dock, and restore migration have not yet landed.

The earlier budget and lock issues are resolved. There is no new evidenced infrastructure blocker in this checkpoint; the remaining blocker to acceptance is unfinished implementation.

Changes made:

- Added the framework member, workspace dependency, and substantive crate manifest.
- Moved Workspace snapshot conversion to `crates/minipi-ui-framework/src/snapshot.rs`.
- Moved the original eight snapshot tests to `crates/minipi-ui-framework/src/snapshot/tests.rs`, preserving their bodies and fixtures.
- Exported `dock_from_gpui` and `dock_to_gpui` from the framework facade.
- Replaced Workspace snapshot implementation with compatibility reexports.
- Added the Workspace framework dependency and removed its now-unused test-only backend aliases.
- Cargo.lock contains the new framework local record and Workspace dependency.

Read coverage includes the complete current continuation decision and updated directory guide. All previously verified complete reads were reused, including the 88,353-byte UI guideline, parent/child artifacts, research, quality/snapshot/shared guides, and assigned Workspace source/test bodies.

Actual verification:

| Command | Exit | Result |
|---|---:|---|
| `cargo check -p minipi-ui-framework -p minipi-workspace-ui --all-targets --offline -j1` | 0 | Initial offline resolution/check |
| `rustfmt --edition 2024 --config skip_children=true --check crates/minipi-ui-framework/src/lib.rs crates/minipi-ui-framework/src/snapshot.rs crates/minipi-ui-framework/src/snapshot/tests.rs crates/minipi-workspace-ui/src/lib.rs crates/minipi-workspace-ui/src/snapshot.rs` | 0 | Owned Rust files pass |
| `cargo clippy -p minipi-ui-framework -p minipi-workspace-ui --all-targets --all-features --locked --offline -j1 -- -D warnings` | 0 | Scoped strict lint passes |
| `cargo test -p minipi-ui-framework -p minipi-workspace-ui --all-targets --locked --offline -j1 -- --test-threads=1` | 0 | Framework 8 + Workspace 14 pass |

Full logs and corresponding exit files are under `/tmp/minipi-core-continuation-02-logs/`: `offline-refresh-check`, `fmt`, `clippy`, and `tests`. The unchanged 22-test pre-migration baseline was not rerun.

Original test mapping is now partially realized: all eight `snapshot::tests` moved to framework with their original names/assertions; the other 14 tests remain at Workspace and pass. No new tests were added. The beside-source snapshot test destination is permitted by the parent’s source-test rule, but the final public compatibility tests and fixtures remain outstanding.

Preservation checks found the staged binary patch hash unchanged at `2a7d2b593773e8ba726febf9be621c8ffe3985a433d31cc30aa68f1c4dbfd89c`. No files were staged. No Session, Terminal, Application, Files, or Settings files were edited.

A parsed lock comparison against `/tmp/minipi-core-continuation-02-logs/input-Cargo.lock` found identical external records. However, that temporary input copy already contained the framework local records, so it does **not** establish the exact local-record delta from the authoritative supplemental lock. That comparison still needs to use the parent-retained `8796ed…` input directly.

The delivered public API is currently limited to the two conversion functions. Existing consumers may continue importing the Workspace snapshot facade during their later migration. No consumer should infer that the generic hosting contract is ready.

Remaining work is substantial: migrate the sole retained registry/tree/close implementation, add scoped identity and extensible codecs/factories, implement default content/presentation adaptation and fenced close/restore results, preserve business adapters and terminal-slot policy above framework, add public new-kind/restore/lifecycle proofs, retire superseded sources after callers adopt, and run the complete scoped post-change gates and architecture checks. Consumer stages must remain pending.