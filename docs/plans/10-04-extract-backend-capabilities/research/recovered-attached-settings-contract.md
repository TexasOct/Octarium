# Attached-settings recovery and next backend brief

The attached-settings increment passed independent read-only review on
`refactor/backend-capabilities`, HEAD `472d33565dea78274d2b98a61bf62c74c76a27cd`.
Only this increment is accepted. Full B2-L/L3, B3, B4 and task acceptance remain open.
The live executable contract is in
[session settings](../../../spec/backend/session-settings-contract.md#verified-local-backend-attached-settings-projection).

## Delivered source and evidence

Source reads confirmed five delivered paths: `crates/minipi-backend/src/backend.rs`,
`backend/session.rs`, private `backend/session_projection.rs`, `backend/tests.rs`
and `sessions/service.rs` under that same `src/`. Runtime host pending receipts
remain the sole accepted-command correlation owner. `set_settings_context` and
`history_pending` are the two approved `pub(crate)` service helpers; neither
creates a receipt. Host/settings resource source was preserved.

Independent logs at `/tmp/mpi-check/settings-independent-75296/` contain actual
terminal `.exit` files and complete `.log` files:

| Check | Executed result |
| --- | --- |
| Backend lib `backend::tests` | exit 0; 34 passed, 0 failed, 0 ignored, 223 filtered |
| Backend lib `sessions::` | exit 0; 64 passed, 0 failed, 0 ignored, 193 filtered |
| Backend lib/tests strict Clippy | exit 0 |
| Five delivered paths rustfmt, edition 2024, skip_children | exit 0 |
| Five delivered paths diff whitespace | exit 0 |

Cargo ran directly and serially with `--locked --offline -j1`, test threads 1,
`CARGO_TARGET_DIR=/tmp/mpi-check/target`, and TMPDIR/TMP/TEMP set to
`/tmp/mpi-check/settings-independent-75296/tmp`. This documentation run did not
rerun Cargo. The 98 executed tests do not include the whole UI suite.

Independent `before.json` and `after.json` contain the same 291 input hashes;
both inventory files have SHA-256
`1f34808ab35b2ec844421bb4938bc99b57dfa5cf4034270dea38de6ab61f1662`.
`test-preservation.json` verifies all 29 original backend bodies against the
supplied composed baseline; its SHA-256 is
`708b7eb5bbf70b9a03f6b38ed949f46b1f156ce0fc90d66d9e32cc0dff8817a0`.
The checker reports a final unchanged recheck. The implementation's separate
`/tmp/mpi-check/typed-settings-recovered/frozen-before-hashes.json` and
`frozen-after-hashes.json` cover 142 stable inputs. Keep both scopes distinct.
This documentation pass also compared all 291 independent captured inputs with
the live checkout: zero differences. Delivered source SHA-256 values are:

| Path under `crates/minipi-backend/src/` | SHA-256 |
| --- | --- |
| `backend.rs` | `1911cf576f345ffb15d6ea9250fa77de9f4f6b1f53d00ef61e5d5de4834edaea` |
| `backend/session.rs` | `70fc5a14a87af61963ffd1acf4a193adc181c24b2d7fc46e8b2cde5215daa014` |
| `backend/session_projection.rs` | `29d03febde966ddbe372e8d0dbde6ff2359fbcc6752d584cd69b1ebb95ee2384` |
| `backend/tests.rs` | `11275cab32563475ee3d7ae40986029d8aeced47e913b872007bb53a5887c8a5` |
| `sessions/service.rs` | `25d7990fee052c1d202aaa3e4bba3d5d2acb0176e2da6eae8db4687678428f85` |

The implementation report and independent acceptance report are respectively
`recovered-typed-settings-projection.md` and
`check-recovered-typed-settings-projection.json` in
`/Users/texas/.pi/agent/sessions/--Users-texas-Workspace-minipi-ui--/subagent-artifacts/outputs/75296ce1-bd63-4bba-a2d5-ab7bde18758a/backend-capabilities/`.
The earlier implementation report's pending-independent-review statement is
superseded by that later PASS receipt, within the attached-settings scope.

## Preserved failures and remaining limits

The composed baseline remains
`/Users/texas/Workspace/.minipi-ui-recovery/continue-backend-e5sgnuun/typed-session-start-qhiey3nr/`.
The interruption snapshot remains
`/Users/texas/Workspace/.minipi-ui-recovery/continue-backend-e5sgnuun/settings-stream-interruption-ltl38jh9/`.
Its `original-evidence/backend-controls-final-attempt.log` retains exit 101:
29 passed, 4 failed, 0 ignored. The original runtime evidence under
`/tmp/mpi-check/typed-settings-projection` was preserved there. The recovered
writer's `backend-1.log`/`.exit` retain a separate 32/1 exit 101; intermediate
compile/format failures were retained too. HTTP/2 interruption and the missing
original report remain provenance, not passing evidence.

Original UI 521/18 and workspace fmt exit 1 remain unresolved. Deterministic
queued-runtime checks establish neither actual Pi/provider execution nor installed
SDK, native window or popup pointer/focus behavior. Accepted preference work and
concurrent UI changes remain protected. No preference contract was replayed.

## Next smallest source-backed increment: dormant local selection

This proposal and its source observations are historical. The delivered dormant
selection increment passed independent recheck after a preserved REWORK. See
[the current acceptance and saved-opening brief](./verified-dormant-selection-and-next-opening.md)
for the next lease; the paragraphs below do not direct a repeat implementation.

Proposed exclusive source lease, to be assigned by the integration owner before
implementation: `crates/minipi-backend/src/backend/session.rs` and
`crates/minipi-backend/src/backend/tests.rs` only. Reuse existing private helpers;
retain `foo.rs` roots and narrow facades. This proposal grants no Rust edits in
the current documentation lease. Any additional path requires explicit lease
expansion before editing.

Why this boundary: `settings` currently sends Model/Thinking through
`apply_setter_command`, whose `ensure_runtime` can start a dormant session.
`refresh_settings_catalog` stores SDK facts but does not derive a local selection.
The existing `SessionSettings::sync_local_levels`, `startup_selection` and
`OfflineSettings::selection` already supply the neutral helpers. The dormant
branches in UI `controller/settings.rs` and adoption in `controller/opening.rs`
are read-only behavioral references; they remain outside the write lease.

Implement dormant Model/Thinking as local choices validated by exact model
identity, SDK capabilities, known supported levels and matching levels_model.
Refresh/Retry must derive defaults using the existing SDK selection policy while
preserving explicit choices. Preserve per-session single-flight checks, lifecycle
eligibility and attached acknowledgement-before-read behavior. Publish local
selection and typed failures through the production command/query/event path,
with no runtime confirmation or lease and no Pi start/setter for dormant choices.

Add focused queued-runtime controls for independent tabs, exact selected values,
unsupported model/level rejection, Refresh/Retry preserving explicit choice,
no runtime start/issued setter, query/event agreement and attached regression.
Preserve original identities and behavior assertions, allowing honest harness
migration where attached controls need an explicitly attached fixture. In
particular, retain the Starting, attached admission and Busy assertions in
`rename_and_settings_setters_require_a_live_generation`; distinguish attached
setter delivery from the new dormant-local-choice controls. Keep the new
attached controls intact. Do not
claim saved-opening, late async load tokens or first-prompt completion from these
tests. Future checks use the same direct serial Cargo policy and fresh full
logs/exits with compiled-input hashes before/after; no whole UI run in this lease.

Saved opening/history-query parity follows separately: current `dormant_summary`
sets `session_file: None`, `retain_session` does not hydrate history, and
`session_history` ignores its `_since` argument. Address path/title/source bytes,
ancestry, append cursor and independent load/catalog tokens before first-prompt
parity. The present `deferred_receipt` uses a generation-zero lease fallback;
deferred intent must become distinct from an actual attached RuntimeLease in its
own reviewed boundary. Exact release follows before production UI migration:
`release_session` and attached close return Released at scheduling, StopWork
sends clear and abort without waiting for acknowledgement, and workspace commit
removes preparation needed by progress queries. These are open source-backed
gaps, not defects closed by attached-settings acceptance.
