Status: BLOCKED

The resumed run completed the required architectural/specification reads and established a passing Workspace baseline. **No product files were changed.** Implementation is paused on a verified lockfile-input discrepancy; the supervisor explicitly instructed me to preserve both inputs and withhold product, manifest, and lock mutations pending its recovery decision.

The execution contract records Cargo.lock SHA256:

`a9f647b2067a03549f1378c2c854fec69b2aad5934ce5fc26581feb171d7c90f`

The current file hashes to:

`8796ed8a1caa34682e66efd458b2660a09935d5936c90407bb9408d2bfcfa4fe`

Both baseline Cargo commands used `--locked --offline` and succeeded. I did not edit or refresh the lockfile. The cause and authoritative replacement baseline remain unresolved. The supervisor is investigating and has reserved the continuation decision.

Completed read coverage:

- Reused the five predecessor reads explicitly verified by the recovery decision: child `implement.jsonl`, PRD, design, execution plan, and execution contract.
- Read `research/core-continuation-01.md` completely.
- Read parent PRD, design, and implement completely; implement used ranges 1–260 and 261–329.
- Read both parent research files completely.
- Read the complete **88,353-byte** UI guideline. Coverage was 1–100, 101–200, a pi-lens-expanded read covering 158–262, 263–442, 443–622, and 623–752. These ranges cover the entire file without gaps.
- Read complete directory, snapshot, and quality specifications.
- Read complete cross-layer and code-reuse thinking guides.
- Read complete Workspace `registration.rs`, `dock.rs`, `dock/presentation.rs`, `dock/material.rs`, `registration/placeholder.rs`, `snapshot.rs`, and `snapshot/tests.rs`.
- Read root Cargo.toml and Workspace Cargo.toml.

The baseline commands and retained logs are:

| Command | Exit | Evidence |
|---|---:|---|
| `cargo check -p minipi-workspace-ui --all-targets --locked --offline -j1` | 0 | `/tmp/minipi-core-continuation-01-logs/baseline-check.log`, corresponding `.exit` |
| `cargo test -p minipi-workspace-ui --all-targets --locked --offline -j1 -- --test-threads=1` | 0 | `/tmp/minipi-core-continuation-01-logs/baseline-test.log`, corresponding `.exit` |

All **22 original tests passed**. Warnings included the unused root `minipi-subagents-ui` dependency and dependency future incompatibilities; no repairs were attempted.

Original test ownership mapping remains unchanged:

| Original owner | Count | Required destination/preservation |
|---|---:|---|
| `dock::tests` | 9 | Generic retained identity, insertion, close, unknown-slot and restore assertions move with the engine. Terminal-slot semantics and concrete creation-intent assertions remain at Workspace. Mixed tests require preserving both sets of assertions. |
| `navigation::tests` | 2 | Remain at Workspace unchanged. |
| `registration::placeholder::tests` | 1 | Framework placeholder owner; retain exact raw payload/focus assertions. |
| `registration::tests` | 2 | Framework registry/live restoration owner; retain actual pointer reorder and equal-unknown instance assertions. |
| `snapshot::tests` | 8 | Framework conversion/compatibility owner; retain fixtures and original assertions, with canonical backend validation in an appropriate test dependency boundary. |

This mapping is preliminary ownership analysis, **not a completed source migration receipt**. Exact executed test names are retained in the full baseline log.

Preservation evidence:

- Before baseline execution, no active Cargo/rustc process was observed. Two rust-analyzer processes and their helpers were left untouched.
- The staged binary patch hash was identical before and after baseline checks: `2a7d2b593773e8ba726febf9be621c8ffe3985a433d31cc30aa68f1c4dbfd89c`.
- The semantic staged tree observed with `git write-tree` was `c4262e54c3cd1cb1d72e979c35c2ccd96b9110ed`. This command did not stage files.
- No staging, reset, restore, stash, commit, push, merge, branch switch, or desktop automation occurred.
- No outside-grant Files/Settings changes were restored or attributed to this run.
- No output file was separately edited; this report uses the configured output binding.

There is no delivered public framework contract yet. The reviewed contract still requires scoped `PanelKind`/`PanelKey`, extensible codecs/factories, retained registrations, default content/presentation adaptation, exact-target close results, and atomic initial/late restoration over one retained engine. Workspace must keep legacy decoding and terminal-slot policy above that engine.

Remaining obligations are the substantive core migration, public fixtures/tests, external lock-record comparison after the authoritative baseline decision, retirement/caller-adoption verification, and serial framework/Workspace formatting, check, Clippy, and test gates. Consumer integration has not started; Session, Terminal, and Application files remain untouched. No scoped core criterion is accepted from the passing pre-migration baseline.