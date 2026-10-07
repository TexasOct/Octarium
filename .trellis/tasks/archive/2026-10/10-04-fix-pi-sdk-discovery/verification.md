# SDK discovery verification

## Baseline

The original embedded helper failed with the actual managed Pi launcher on PATH and all SDK overrides removed. Its stderr exactly matched the screenshot: `Pi SDK is unavailable; set MINIPI_PI_SDK_PATH to its installed package directory`.

An explicit SDK package directory allowed the original helper to return 46 available models and 1537 capability rows. The SDK API itself was usable; automatic package discovery was the failure.

`cargo fmt --check` passed before the repair.

## Installed Pi 1.0.2 smoke

The repaired helper was evaluated using an absolute Node executable and the actual installed SDK. `MINIPI_PI_SDK_PATH` and `PI_PACKAGE_DIR` were removed for every scenario.

| Scenario | Result |
| --- | --- |
| Managed launcher on PATH | Exit 0; 46 models, 1537 capability rows |
| No Pi executable on PATH; default home installation | Exit 0; 46 models, 1537 capability rows |
| `MINIPI_PI_PATH` selects the managed executable | Exit 0; 46 models, 1537 capability rows |
| `PI_MANAGED_INSTALL_ROOT` identifies the installation | Exit 0; 46 models, 1537 capability rows |

Catalog output was validated for the display-safe field types expected by Rust. The helper keeps its network-denial guard and uses memory-backed stores. Contents, sizes, and modification times of `settings.json`, `auth.json`, `trust.json`, `models.json`, and `models-store.json` were unchanged. No file contents or credentials were printed.

Aggregate smoke evidence and the tested helper hash are saved in `/tmp/minipi-pi-sdk-discovery-live-smoke.json`.

## Regression evidence

The final full-helper fixture suite passed 30 tests. Running that same suite against the original helper in a temporary copy produced 22 passes and 8 failures. Fixtures use temporary home/workspace directories, an absolute Node executable, and isolated child environments. They assert the selected SDK identity, no launcher execution, unchanged session bytes, and unchanged fixture contents and modification times.

Independent review preserved workspace npm resolution ahead of the default home fallback and added coexistence coverage. The Rust Node test bridge drains both output streams concurrently, retains up to 1 MiB per stream, and enforces a 30-second child deadline. A separate failure-diagnostic stress test wrote 3 MiB to each stream and exited unsuccessfully; the bridge reported failure in 0.82 seconds, retained both diagnostic markers, and reported `timed out: false`.

The initial focused Rust offline run passed 3 tests, including the Node suite entrypoint. The final Node suite also passed when run from `/tmp` using its absolute path, confirming source-relative helper loading.

## Final checks

All Cargo gates ran serially with `TMPDIR=/tmp`.

| Command | Result | Log |
| --- | --- | --- |
| `node --test src/pi/offline-settings.test.mjs` | 30 passed | `/tmp/minipi-check-node.log` |
| Original resolver with the final fixture suite | 22 passed; 8 expected failures | `/tmp/minipi-check-baseline-node.log` |
| `cargo fmt --check` | Exit 0 | `/tmp/minipi-check-fmt.log` |
| `cargo check --locked --all-targets` | Exit 0 | `/tmp/minipi-check-check.log` |
| `cargo test --locked` | 613 unit and 12 architecture tests passed | `/tmp/minipi-check-test.log` |
| `cargo clippy --locked --all-targets -- -D warnings` | Exit 0 | `/tmp/minipi-check-clippy.log` |
| `cargo build --locked` | Exit 0 | `/tmp/minipi-check-build.log` |

An earlier full run failed a workspace-dialog assertion at `src/ui/app/tests/workspace.rs:392`. A temporary source baseline passed 612 unit and 12 architecture tests, and the final repaired-source rebuild passed all 625 Rust tests. This is intermittent evidence; it does not establish that the failure was pre-existing. No unrelated code was changed to make the final run pass.

The parent independently checked the recorded test/build output and source hashes. The three repaired source/test files were identical before and after final validation. The real SDK smoke was repeated after the resolver priority refinement; its helper hash matches the final source. The rebuilt `target/debug/minipi-ui` contains the exact current embedded helper bytes.

| Final source | SHA-256 |
| --- | --- |
| `src/pi/offline-settings.mjs` | `c38db991addf5d27b2f65853264c9f3a3748c3728ad55522d0015d1f9117a5e3` |
| `src/pi/offline-settings.test.mjs` | `bda9f0f4b92db11b68470fe5f7535653b82f8393ac662dd740d3de5be6013c87` |
| `src/pi/offline.rs` | `48b8400cf7f66cf47e13c62d74bde46f14e4b78c6187e8e2365766810d6438a9` |

## Delivery boundary

Only the embedded SDK resolver, its fixture suite, and the Rust test bridge change product/test code. The project contract and task artifacts record the new discovery rules. Existing unrelated staged and unstaged changes are outside this repair.

This task verifies SDK loading and automated consumers. Native visual interaction is not part of its acceptance criteria; no native screenshot pass is claimed.

Git submission and task archival remain pending. The existing SDK helper, Rust boundary, and contract document were already staged as additions before this session and do not exist in HEAD. Committing those files would also commit their pre-existing contents, so the repair has been left in the working tree without changing the normal index or including unrelated staged work.
