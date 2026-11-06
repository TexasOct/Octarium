# Agent flow and attempt-stream integration verification

## Validated candidate

The agent-neutral flow refactor and `fix/subagent-attempt-stream` were combined
in an isolated worktree before applying the squash to `main`.

- Agent refactor checkpoint: `70da391e1d6f7f621eeab4a17fe4cab9bd774156`.
- Incoming branch commit: `b160edd114487905f3cd435af6702931347ed24a`.
- Reviewed candidate patch SHA-256: `746ab67909b20af4f969fe4175ea4dea0a284c5224c7341ce97ca4b28041fbb6`.
- Tested full-index patch SHA-256: `46d8d33f20c219c268cbfdd847efd426670379936360e1a655878d4a85c41d87`.
- Tested source-set SHA-256: `b72c6b999d0a7cdaccfd343aa0b31ade4c7a4271b8a92b6dc26bc3639ed9c73a`.

The two patch hashes use different Git diff output formats for the same staged
candidate. Before/after manifests covered all 1433 source paths, the index and
staged entries; validation did not change them. This verification document and
the linked plan status updates were added after the successful run and do not
change the tested implementation.

## Automated results

All commands ran in the isolated candidate with a shared Cargo target directory.
No failing test was filtered out; `--no-fail-fast` collects all target results.

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings
cargo test --workspace --all-targets --locked --offline --no-fail-fast -- --test-threads=1
cargo test --workspace --doc --locked --offline --no-fail-fast
```

| Gate | Result |
| --- | --- |
| Format | Passed |
| All-targets compile | Passed |
| Strict Clippy, all targets/features | Passed |
| Workspace tests, 58 libtest binaries | 2681 passed, 0 failed, 3 existing ignored |
| Three default `harness = false` native programs | Completed successfully; internal glyph checks are not counted as libtest cases |
| Doctests, 24 harnesses | 4 passed, 0 failed |
| Three Node observation/patch/startup suites | 39 passed, 0 failed |

The Node tests used the ordinary Desktop environment by removing only the
inherited `PI_SUBAGENT_CHILD` flag from their subprocess. That flag intentionally
disables stock extension registration inside subagents. Tests did not modify a
global plugin installation, its bytes/version, or global environment settings.

Runtime/Catalog/Profile and execution authority passed independent review.
Follow-up review closed strict child native-record validation and multi-block
Source/Copy findings. The tests include actual non-Pi Owner/scoped-runtime flow,
opaque resume and shared conflict/release/retry, exact A/B leaf isolation,
malformed active/abandoned ancestry and last-good recovery, and visible UI/Copy
through typed live-to-canonical handoff.

Earlier full runs exposed test scheduler configuration and uncontrolled fake
worker contention, plus the architecture guard's generated-data boundary. These
were repaired without weakening production Busy behavior, original request/token
identity, or the rejection of implementation includes. Their original failing
receipts were retained; the successful final run includes those tests.

## Evidence and limits

Local detailed reports and logs reside under `/tmp/octarium-agent-refactor/`:
`attempt-stream-workspace-validation-v2.md`, `attempt-final-v2-*.log`,
`attempt-stream-copy-final-review.md`, and `attempt-stream-review-final-node.log`.
The hashes and results above persist the acceptance summary when local artifacts
are no longer available.

Three pre-existing source-bound native observation tests remain ignored. No live
model/provider or native compositor/IME workflow was exercised. Starting a fresh
Pi runtime is required to load the updated in-memory observer; existing captures
without attempt boundaries keep the documented legacy fallback. These limits do
not imply that a Codex, Claude Code, or ACP adapter was implemented.
