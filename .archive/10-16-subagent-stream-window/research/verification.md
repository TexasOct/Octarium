# Verification

## Implemented behavior

- The lower inspector is task-only, with a visible “打开对话” / “Open conversation” button for exact observed Agent leaves.
- Existing Agent Dock identity, reuse, restore and close routes are unchanged. The Agent body now renders a direct conversation with the existing Sessions Markdown implementation and its own steer draft.
- Structured message display and Copy prefer the same returned message source. Literal transcripts and task/output-only historical evidence remain explicit fallbacks.
- Correlated polling preserves the previous transcript while awaiting a replacement reply. A retained draft observer updates Send eligibility without waiting for a polling cycle.

## Passing checks

All Cargo invocations use `--locked --offline`; test invocations use `--test-threads=1`.

| Command / coverage | Result | Log |
| --- | --- | --- |
| `cargo check -p octarium-workspace-ui --lib` | PASS; includes Sessions library | `validation/check-final.log` |
| `cargo clippy -p octarium-workspace-ui --lib -- -D warnings` | PASS after final source edits | `validation/clippy-final.log` |
| `cargo clippy -p octarium-sessions-ui --test subagent_stream -- -D warnings` | PASS | `validation/test-clippy.log` |
| `cargo test -p octarium-sessions-ui --test retained_sessions --test subagent_stream` | 3 passed: two new Stream tests and one existing public composition/lifetime test | `validation/public-tests-final.log` |
| `cargo test -p octarium-i18n --lib` | 17 passed | `validation/i18n.log` |
| Explicit 12-file `rustfmt --check --edition 2024 --config skip_children=true` | PASS | `validation/fmt.log` |
| Scoped tracked `git diff --check` | PASS | `validation/whitespace.log` |
| Active LSP probe of new renderer/test and workspace surface/control | Four paths clean | Session tool receipt |

The public Stream tests paint production Markdown under stock Root and use
pointer selection plus Cmd+A/C to verify complete source, not mock Copy handlers.
They also check tool attribution, task/output fallback and history-to-message
refresh. The existing composition test checks retained resource/panel ownership,
exact drafts and zero runtime starts. These checks do not establish actual
desktop rendering or live child delivery.

## Blocked and retained failures

`cargo test -p octarium-workspace-ui --lib subagents` could not compile the extracted
workspace library test target: 397 errors, including unresolved legacy
`crate::ui::sessions::controller` / `resource` paths, private panel fields and
old Rc/RefCell assumptions after migration to SessionsHandle. Full original
compiler output is retained in `validation/tests.log`. The inspector and actual
Open conversation button tests were updated in that target, but are **not
reported as passing**. Dock close/steer regression execution remains blocked by
that target's migration; its production paths were preserved and source-reviewed.

Initial writer failures are retained separately: unsupported MessagesSquare icon
in `validation/check.log`, and a test selector lifetime error in
`validation/stream-tests.log`. Both were fixed before the final passing gates.
The dependency future-incompatibility notices for `block 0.1.6` and `nix 0.28.0`
remain visible. Logs also retain observed Cargo build-lock waits.

No producer installation, child launch, user desktop/clipboard action, commit,
push or task archive was performed. Task acceptance stays open for the blocked
workspace unit-test target and actual native/producer integration.
