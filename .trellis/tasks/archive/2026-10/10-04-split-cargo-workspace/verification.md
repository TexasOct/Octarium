# Workspace extraction verification

## Delivery and acceptance disposition

The six-package extraction and independent structural/Rust review are complete
on branch `refactor/cargo-workspace`. The task remains `in_progress`: the native
portion of AC-W1 and AC-W6 has no executed evidence. This record accompanies the
user-approved Phase 3.4 work commit. Do not archive this child or activate
later remote-refactor children from the structural pass alone.

| Criterion | Evidence | Disposition |
| --- | --- | --- |
| AC-W1 | Exactly six members, desktop default, sole `minipi-ui` binary and `minipi_ui` library; root binary build and all-target check passed | Structural/build portion passed; actual launch unverified |
| AC-W2 | Four headless normal/build/dev inventories exclude GPUI; selected compile and 270 tests passed | Passed |
| AC-W3 | All 234 inventoried inputs mapped, 27 former `mod.rs` roots converted, no original source copies or owned `mod.rs` left | Passed |
| AC-W4 | All 797 baseline test names and 4,737 normalized assertion expressions retained; final 799 Rust tests passed, including 517 UI and 12 architecture tests | Passed for preserved assertions and virtual-window behavior |
| AC-W5 | 30 Node discovery tests, installed discovery driver, 16 deferred compatibility tests and relocated native example compilation passed | Passed |
| AC-W6 | Actual native desktop launch, chrome, dock/dialog/editor/session interaction, OS accessibility, compositor output and system clipboard were not exercised | Explicitly unverified |
| AC-W7 | All 880 external lock records retained; original resource bytes/modes retained; accepted registry GPUI Base 0.7.0 preserved; no unrelated staged input identified | Passed |

The baseline was captured at `e2e296498106b1a0f21e89811aaafddc1f51002d`.
All final independent receipt exits below are zero. GPUI tests used TestPlatform
virtual windows and its clipboard; neither the root binary nor the native
example was launched.

## Package and target ownership

| Location | Owner |
| --- | --- |
| `apps/minipi-desktop` | Launch binary, ordinary initialization, `markdown-native-fixture` example |
| `crates/minipi-domain` | Session/workspace projections and identities, persisted appearance identities |
| `crates/minipi-pi` | Protocol, process supervision, history, SDK helpers and Pi fixtures |
| `crates/minipi-backend` | Files, retained sessions/runtime receipts, persistence, settings, workspaces and services |
| `crates/minipi-i18n` | Typed keys, formatting and unchanged embedded Fluent catalogs |
| `crates/minipi-ui` | GPUI app/UI/theme, architecture and UI behavior tests, performance/humanizer fixtures |

Root launch configuration is documented in `README.md`. The live ownership
contract is `.trellis/spec/backend/directory-structure.md`; other live specs now
use member paths. Historical task research and archived acceptance records keep
their original paths and evidence scope.

## Independently executed checks

| Command | Result | Receipt prefix |
| --- | --- | --- |
| `cargo fmt --all -- --check` | Passed | `full-check-fmt` |
| `cargo check --workspace --all-targets --locked --offline -j1` | Passed | `full-check-check` |
| `cargo clippy --workspace --all-targets --all-features --locked --offline -j1 -- -D warnings` | Passed | `full-check-clippy` |
| `cargo test --workspace --all-targets --locked --offline -j1 -- --test-threads=1` | 799 passed; zero failed/ignored | `full-check-tests` |
| `cargo check -p minipi-domain -p minipi-pi -p minipi-backend -p minipi-i18n --all-targets --locked --offline -j1` | Passed | `full-check-headless-check` |
| `cargo test -p minipi-domain -p minipi-pi -p minipi-backend -p minipi-i18n --all-targets --locked --offline -j1 -- --test-threads=1` | 270 passed | `full-check-headless-tests` |
| `cargo test -p minipi-ui --lib ui::sessions::controller::tests::deferred --locked --offline -j1 -- --test-threads=1` | 16 passed | `full-check-deferred` |
| `cargo test -p minipi-pi --lib installed_sdk_discovery_regressions --locked --offline -j1 -- --test-threads=1` | Regression driver passed | `full-check-discovery` |
| `node --test crates/minipi-pi/src/offline-settings.test.mjs` | 30 passed; zero failed/skipped | `full-check-node` |
| `cargo check -p minipi-desktop --example markdown-native-fixture --locked --offline -j1` | Compilation passed | `full-check-native` |
| `cargo build --bin minipi-ui --locked --offline -j1` | Root build passed | `full-check-root` |
| `cargo metadata --locked --offline --no-deps --format-version 1` | Six expected members/targets | `full-check-metadata` |
| `cargo metadata --locked --offline --filter-platform aarch64-apple-darwin --format-version 1` | Accepted registry resolution | `full-check-metadata-host` |

Individual `cargo tree -p PACKAGE -e normal,build,dev --locked --offline`
commands passed for domain, Pi, backend and i18n, with no GPUI matches. Their
prefixes are `full-check-tree-domain`, `full-check-tree-pi`,
`full-check-tree-backend` and `full-check-tree-i18n`.

Complete `.log` files, actual `.exit` receipts, baseline source archive and
inventory, migration audit and implementation-attempt evidence remain outside
the checkout at `/tmp/minipi-workspace-a0.6miKo6/`. The independent final report
is retained at
`/Users/texas/.pi/agent/sessions/--Users-texas-Workspace-minipi-ui--/subagent-artifacts/outputs/c81cdbdb-bd10-4a7b-abd6-a3a3a011a2d3/workspace/full-check.json`.
The associated `foundation.json`, `pi.json`, `i18n.json`, `backend.json` and
`ui-integration.json` retain the serial implementation deliveries.

Delivery fingerprints were unchanged across the independent checks. Parent
finish edits affect live specs and task records only; they do not change the
validated Cargo/source/resource inputs. Documentation whitespace and path
checks accompany those finish edits.

At commit preparation, `crates/minipi-pi/src/offline-settings.mjs` had a newer
working-tree edit than the approved preview. The work commit retains its verified
blob `d7a614e6b08018fcbff6bf8af2582739ad90fd40`; the newer edit is preserved
unstaged. Commit evidence applies to the approved source tree, not to that later
working-tree edit.

## Preserved test seams and exceptions

- Production `SessionRuntimeHost<F>` and `PendingIntent` remain concrete;
  backend `DeferredIntent` is prompt-only. UI test-only `PendingRename` retains
  version sequencing, coalescing, prompt-first flush, bounded contention retries,
  feedback and accepted-only delivery updates.
- The original controller logical-scroll assertion now belongs to backend
  `settled_runtime_release_retains_the_logical_scroll_anchor`. UI's idle release
  test keeps its event/runtime/draft assertions and verifies retained entity
  identity. Synthetic scroll state is not a public production contract.
- Pi-dependent domain assertions moved to Pi integration tests, avoiding a
  reverse domain dependency. Serialized appearance identities moved to domain;
  UI extension traits retain theme behavior and wire defaults.
- A baseline supervisor loop was rewritten as equivalent `while let` syntax
  for strict Clippy. Original failure logs remain available; focused tests and
  the final strict workspace Clippy gate passed afterward.
- An intermediate lockfile-generation attempt changed external resolution and
  was discarded. The accepted 880 external records were restored; only local
  package records changed. Initial lock/format/lint failures and a timed-out
  check are preserved and are not counted as passing evidence.

## Remaining finish gates

- [x] Serial implementation and independent full-scope review.
- [x] Live package/path/version/test-command contracts refreshed.
- [x] Explicit native evidence gap retained without weakening the PRD.
- [x] Required Phase 3.4 commit-plan confirmation; this record accompanies the local work commit.
- [ ] Native acceptance disposition for AC-W1/AC-W6.
- [ ] Archive and journal wrap-up after complete child acceptance.

The native evidence gap does not authorize launching desktop windows, changing
the system clipboard, claiming OS behavior from virtual snapshots, or starting
the next child. Keep the current task and parent acceptance open.
