# Workspace extraction execution plan

## Execution outcome

All five serial extraction batches and the independent A5-C structural/Rust
review passed. [Verification](./verification.md) records the source mapping,
retained assertions, dependency resolution, commands and raw receipt locations.
A5-N has no native runtime evidence; A5-G's full acceptance and archive gate
remain open. Live specs and task contexts have been refreshed. The user approved
the scoped Phase 3.4 work commit containing these records. Do not activate later
children.

## Current execution authorization

The user has requested starting this existing Cargo workspace task. Artifact review and the fresh A0 source/test baseline are complete; see [execution baseline](./research/execution-baseline.md). The earlier maintenance-only clarification below describes the planning revision. The current session proceeds with the preserved registry baseline and the serial compiling batches.

## Baseline clarification, 2026-10-06

Execution prerequisites began with registry GPUI Base 0.7.0 and the preserved Cargo inputs. Patch/vendor handling below describes conditional historical planning; it does not authorize recreating removed overrides. A0 captured the actual accepted registry baseline, existing test failures and source ownership before implementation review. At the 2026-10-06 maintenance revision, the checklist and commands were future gates and no migration or planned product tests had run. The execution outcome above records the subsequent delivery.

## Start gate (completed)

Read this child's PRD/design, parent source-map research and curated contexts. Refresh the source inventory and existing failures. Present the final first-child summary for approval; only then activate this child with `task.py start`. Do not start later children or the parent as a shortcut.

## Compiling batches

Use the parent's [ownership contract](../10-04-workspace-remote-refactor/research/parallel-work-map.md). I owns manifests/lock/public facade registrations; a migration worker owns its source and destination subtree and returns cross-owner import requests. The original A0-A5 labels remain, with explicit internal prerequisites replacing a blanket wait between every batch.

| ID | Depends on | Owner and write scope | Gate |
| --- | --- | --- | --- |
| A0-S | None | I: snapshot live source/index/untracked files, Cargo/lock/vendor and task inputs outside checkout | Snapshot equality, dependency resolution and source leases recorded; preserve all existing changes |
| A0-M | A0-S | Inventory worker: read-only source/resource graph; separate migration inventory report | Every source, fixture, locale, helper and target has an owner; include cfg/private/API/platform seams |
| A0-T | A0-S | Baseline verifier: isolated test target/data and separate baseline report | Test names/assertions, failures, Node/Pi prerequisites and native availability recorded without treating old failures as extraction regressions |
| A0-G | A0-M, A0-T | I: accept baseline and coordinate active Markdown/session/stream source owners | Accepted current source, resolution and test baseline; overlapping writers hand off migration paths |
| A1-R | A0-G | I: root/member manifests, Cargo.lock, move intact src to temporary desktop src; reattach root tests/examples | Virtual root/default desktop works; original library/bin and test discovery compile; edition/resolver/patch remain valid |
| A2-D | A1-R | I: domain tree -> minipi-domain; theme identities/helpers and persisted enum imports; temporary desktop facades | Pure domain compiles/tests; no Pi reverse dev edge; defaults/serde/version 3 intact; Pi-dependent integration assertions captured for A2-P |
| A2-P | A2-D | Pi worker: temporary desktop pi.rs/pi tree -> minipi-pi; Pi integration tests/JSON fixture and paired Node helpers | Pi/domain assertion coverage retained; normal/headless checks and installed_sdk_discovery_regressions pass; harness uses /src/offline-settings.test.mjs |
| A3-L | A2-D | i18n worker: temporary desktop i18n tree and root locales -> minipi-i18n; catalog tests | Embedded locale bytes/signatures and exact FTL registry/variable tests retained; GPUI-free dependency graph |
| A3-B | A2-P | Backend worker: temporary desktop files/sessions/workspaces/persistence/settings and pure app config/services -> minipi-backend; I integrates UI rename-test support/imports | Files/persistence cycle remains internal; no GPUI; normal/backend/UI deferred-rename builds preserve assertions; no new lifetime owner |
| A4-U | A3-L, A3-B | I: remaining temporary desktop UI/theme/app -> minipi-ui; desktop main; architecture/performance tests and native example | Exactly six member packages, one library/bin owner, preserved crate::ui visibility; architecture include allowlist and native relative path valid |
| A5-C | A4-U | Static verifier: read-only frozen source/target tree and separate evidence report | Recursive foo.rs layout, no omitted/duplicate sources, targets/resources/serialization/dependencies and full Cargo gates checked |
| A5-N | A4-U | Native verifier: read-only frozen binary, isolated data and exclusive native window/host; separate evidence | Launch/chrome/dock/dialog/editor/sessions/Markdown selection in required themes/widths; unavailable OS checks recorded |
| A5-G | A5-C, A5-N | I: exact duplicate cleanup if needed, live spec/command updates and final review | All AC-W1-AC-W7; rerun affected checks after cleanup, validate integrated input hashes, accept child before B0-A |

### Parallel and integration order

A0-M and A0-T may run together after the source snapshot. A1-R and A2-D are serial because they change shared roots and serialized identities. After A2-D, A2-P and A3-L have disjoint source trees and can run concurrently. A3-B may start once A2-P is integrated and checked; it need not wait for A3-L. A4-U consumes both accepted backend and i18n results. A5-C and A5-N can overlap on the same immutable source revision with separate test targets and exclusive native-host access.

I integrates ready Pi/i18n facade and manifest requests one at a time; workers never rewrite the same temporary desktop lib/app/import file. Keep files, persistence and workspace extraction under A3-B. A4-U owns the final cross-feature UI move and launch wiring; do not split SessionController/AppView/dock among simultaneous writers.

Each move converts its owned mod.rs entries to foo.rs before its gate. Match its test/resource inventory against A0. If A5-G makes a code cleanup, rerun affected A5-C/A5-N evidence against the new snapshot. On failure, restore exact work-package edits from the accepted live baseline while retaining concurrent changes; a failed A3-L blocks A4-U but does not undo an accepted A2-P/A3-B.

## Planned verification commands

```bash
cargo metadata --locked --offline --no-deps --format-version 1
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline -j1
cargo clippy --workspace --all-targets --all-features --locked --offline -j1 -- -D warnings
cargo test --workspace --all-targets --locked --offline -j1 -- --test-threads=1
cargo check -p minipi-domain -p minipi-pi -p minipi-backend -p minipi-i18n --all-targets --locked --offline -j1
cargo test -p minipi-domain -p minipi-pi -p minipi-backend -p minipi-i18n --all-targets --locked --offline -j1 -- --test-threads=1
cargo test -p minipi-pi --lib installed_sdk_discovery_regressions --locked --offline -j1 -- --test-threads=1
cargo test -p minipi-ui --lib ui::sessions::controller::tests::deferred --locked --offline -j1 -- --test-threads=1
node --test crates/minipi-pi/src/offline-settings.test.mjs
cargo tree -p minipi-domain -e normal,build,dev --locked --offline
cargo tree -p minipi-pi -e normal,build,dev --locked --offline
cargo tree -p minipi-backend -e normal,build,dev --locked --offline
cargo tree -p minipi-i18n -e normal,build,dev --locked --offline
cargo check -p minipi-desktop --example markdown-native-fixture --locked --offline -j1
cargo build --bin minipi-ui --locked --offline -j1
cargo run -p minipi-desktop --bin minipi-ui --locked
```

Check edition/resolver toolchain support before A1. Node/Pi fixtures use isolated data and the accepted executable prerequisites; missing Node is an environment failure, not a skipped assertion. The native fixture retains its source/width/theme environment inputs. Do not run against the user's live data.

Inspect the root patch and resolved GPUI Base source against A0's accepted manifest/lock/vendor snapshot. A preserved live path patch stays at the workspace root with its package excluded; an absent patch is not restored from history. Recheck this state before approval because concurrent tasks can alter dependency files during planning.

Compare pre/post test names and assertion coverage, fixture/catalog bytes, serialized metadata and dock round trips, and all selected headless dependency graphs. Use actual UI actions for native dialogs, file editor, pane/dock changes and close; record unavailable checks as unverified. The commands were planning gates when this task was created. The verification record identifies those now executed successfully; `cargo run` remains an unexecuted native gate.

## Finish gate

Run the independent full-scope Trellis check, update live source-backed specs and context paths, present a scoped commit plan, then archive only when child acceptance is complete. Preserve other active tasks and dirty changes throughout.
