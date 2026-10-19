# UI owner cleanup and Sessions responsibility repair

## Scope and outcome

Completed the eleven dedicated owner audits and serialized cleanup stages in the
current project, then repaired references in the parent session. The subsequent
user correction required inspecting ordinary-named foreign implementations in
Sessions as well as `original_*` files. This report covers that additional repair.
Production Desktop assembly remains deferred under the existing user direction.
AC-B5 and the task remain in progress.

The first owner pass deleted 20 of the 41 actual `original_*` files present at its
entry. The remaining 21 are Files (10), Settings (9), and Terminal (2), with
unmatched behavior/assertions described in the saved owner reports. Absence of
an `original_*` filename is not a complete ownership audit.

## First owner pass

| Owner | Actual cleanup |
| --- | --- |
| Shared UI | Moved components to `src/components`, removed outer UI wrappers, inlined the panel codec implementation into `panel.rs`. |
| Sessions | Moved controller/handle/panel/resource and test support directly below `src`; removed outer UI wrappers and 13 replaced ordinary-named implementation/test files. |
| Files | Deleted five replaced originals; preserved ten mixed or unmatched originals. |
| Settings | Deleted the original wrapper and replaced font-state tests; preserved nine mixed or unmatched originals. |
| Terminal | Deleted three replaced panel/input/paint originals; preserved two coordination/integration originals. |
| Subagents | Deleted seven replaced originals. |
| Syntax | Deleted three replaced originals after full-body comparisons. |
| Text, Shell, Workspace, App | Audited; their surviving modules were substantive and no additional cleanup was justified in this pass. |

Parent repairs included three Sessions humanizer fixture paths after flattening,
the Subagents browser's missing `InteractiveElement` import, and the shared
architecture scanner's actual package paths. The scanner now checks the App UI
facade's typed `AppView`/`RootStartupResources` boundary, not the retired monolithic
`ui.rs` facade. This does not establish native launcher wiring.

## Additional Sessions ownership repair

Deleted 24 unmounted Text copies after complete-body comparisons with the active
Text owner. The saved [owner comparison report](./ui-crate-cleanup-receipts/reports/clean-minipi-sessions-ui.e6f9bfb2.md)
identifies every difference and the test adaptations.

| Former Sessions location under `src/panel` | Actual owner |
| --- | --- |
| `markdown/{chunk_layout,updates,references,text_layout,html_literals,table_graphemes,mapped_view,file_targets}.rs` | Text `src/markdown` equivalents |
| `markdown/references/flow.rs` | Text `src/markdown/references/flow.rs` |
| Four Markdown private test files | Text's mounted Markdown suites |
| `retained_text.rs` and six implementation/private-test children | Text's retained text implementation and mounted suites |
| `tests/{viewport_text,retained_text,markdown_retention,markdown_chunk_layout}.rs` | Text `src/controls` equivalents |

Removed the additional four-line `panel/markdown.rs` forwarding module. Sessions
now imports the canonical Text module directly. Session payload classification,
prepared document identity and live SessionPanel geometry/Copy assertions remain
Sessions responsibilities. The empty historical renderer directories are gone.

Moved the complete child-inspection renderer from
`minipi-sessions-ui/src/panel/observed_stream.rs` to
`minipi-subagents-ui/src/stream.rs`, and its complete two-test integration suite
from Sessions to Subagents. The renderer consumes Subagents inspection messages,
tool attribution and fallback fields, and directly uses Text for Markdown.
Its public entry is now `minipi_subagents_ui::render_subagent_stream`; the
Subagents consumer and test import use that owner. No old Sessions compatibility
export remains. Rendering logic and original assertions were preserved.

Removed Sessions' direct `markdown` and `serde` dependencies. Moved `anyhow`, used
only by test fixtures, to dev-dependencies. Added Subagents' direct Text dependency
for its renderer. Sessions still owns composer attachments and timeline image
presentation, so image/base64 remain. Backend/Pi remain test-only. The normal
dependency tree is archived in the receipts.

Kept legitimate session Stream projection, composer, queue, model/thinking,
extension bindings, immutable observations and typed service request adapters.
The undeclared `src/status.rs` chip helper has no proven equivalent and is retained
as unique historical source; it is not presented as executed coverage or a new
Shared consumer. No unique Text implementation/assertion was identified among
the 24 deleted copies. This is not an assertion that all historical session
fixtures or the full application acceptance are resolved.

## Verification

All Cargo operations used the current project, offline dependencies and `-j1`.
After the local dependency update, verification returned to `--locked`.

- `cargo check --workspace --exclude minipi-desktop --all-targets --all-features --locked --offline -j1`: exit 0, all 16 non-Desktop packages.
- Matching workspace Clippy with `-- -D warnings`: exit 0.
- Text: 126 passed, 0 failed, 0 ignored.
- Subagents: 18 unit tests and 2 migrated integration tests passed.
- Sessions: 73 selected unit tests and 3 retained-session integration tests passed.
  Selected units cover resource observation (4), typed client (9), content (14),
  Stream projection (34), retained commands (8), Markdown rendering (2), and the
  long Skill reflow/traversal controls (2).
- Shared architecture: all 14 passed. Ownership guards also reject reintroducing
  Sessions' private Text engines and Subagents renderer.
- Active LSP probe of ten changed Rust paths: no errors/warnings; nine clean
  paths and one path with two expected platform-inactive-code hints.

The earlier first-pass nine-feature library run had 138 passing tests. It is a
separate source state and overlaps the final Subagents suite; do not sum the two.
The full 450-case Sessions unit suite was not rerun or accepted by these selected
gates. GPUI virtual-window checks do not establish OS GUI or physical shutdown
acceptance. The prior full-workspace failure at Desktop's retired
`minipi_workspace_ui::app::open_app` call remains a deferred assembly issue.

The 17-member workspace and Desktop sole default remain unchanged. All 903 full
external lock records match the observed parent baseline. Only local dependency
records were synchronized. HEAD, branch and the observed parent raw Git index
were preserved; no staging, commit, push, worktree, or task completion occurred.

## Durable evidence

- [Verification snapshot and artifact hashes](./ui-crate-cleanup-receipts/verification.json)
- [Owner reports](./ui-crate-cleanup-receipts/reports/clean-minipi-sessions-ui.md) and the follow-up report linked above; all twelve reports are archived alongside these files.
- [Final package check](./ui-crate-cleanup-receipts/logs/minipi-ui-sessions-ownership-check.log)
- [Final strict Clippy](./ui-crate-cleanup-receipts/logs/minipi-ui-sessions-ownership-clippy.log)
- [Text/Subagents native test output](./ui-crate-cleanup-receipts/logs/minipi-ui-sessions-ownership-rendering-tests.log)
- [Architecture test output](./ui-crate-cleanup-receipts/logs/minipi-ui-sessions-ownership-architecture.log)

The verification snapshot records canonical target hashes after the checks. It
does not claim a preflight sealed-source harness. Historical relocation maps and
failure receipts remain historical evidence and were not used to recreate files
absent from the actual cleanup entry.
