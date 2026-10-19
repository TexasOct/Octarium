# Applicable context for UI feature owners

Parent-issued scope for the existing UI-only 17-package wave. The accumulated
task `implement.jsonl` also contains historical evidence and earlier backend
implementation proposals. Keep it unchanged; do not claim its entire contents
were read. This scope assigns applicable complete reads before further feature
code. Original B1–B4 behavior and all relevant contracts remain binding.

## Common complete reads

- `.trellis/spec/backend/index.md`
- `.trellis/spec/backend/directory-structure.md`
- `.trellis/spec/backend/quality-guidelines.md`
- `.trellis/spec/backend/ui-module-guidelines.md`
- `.trellis/spec/guides/index.md`
- `.trellis/spec/guides/cross-layer-thinking-guide.md`
- Task `prd.md`, `research/b5-fine-grained-ui-plan.md`,
  `research/b5-complete-crate-decomposition-plan.md`, and
  `research/b5-ui-only-crate-lanes.md`.
- Wave `OWNER-CONTRACT.md`, owned public facades and production entry points.
  Read complete affected source/test bodies before each cohesive move or edit;
  whole-package historical source/test reading is not an up-front prerequisite.

Use live primary documentation, since lane task/spec copies predate refinements.
Read actual bodies through EOF, with offset continuation when truncated. Reuse
verified unchanged complete reads; metadata/length/preview scans do not count.
Do not confuse a per-response reasoning budget with measured context capacity.
Checkpoint actual completed ranges across native continuations if needed.
Track source coverage per affected module group. Do not replace a requested
body read with an inventory, or claim whole-package coverage from scoped reads.
Unchanged accepted controllers and unrelated test modules need not all be read
before an independent renderer/feature move. Expand reads whenever a changed
call/data/lifetime path reaches another module.

## Boundary-specific reads

Resolve the following files through `.trellis/spec/backend/` unless the path
explicitly names task research. Read complete applicable bodies before changing
their integration, plus original source/test bodies before each cohesive move.

| Owner | Additional applicable contracts |
| --- | --- |
| App, Desktop | Full `research/b5-app-ui-context-scope.md` scope. |
| Sessions | `pi-rpc-gui-contract.md`, `session-settings-contract.md`, `saved-opening-history-contract.md`, `first-prompt-delivery-contract.md`, `queue-control-contract.md`, `extension-reply-contract.md`, `markdown-rendering-contract.md`; task `research/transcript-read-contract.md` and `research/editor-text-observation-contract.md` for those retained integrations. |
| Text | `markdown-rendering-contract.md`; task `research/transcript-read-contract.md`, plus original mounted consumer assertions involved in the paired handoff. |
| Files | `syntax-resource-binding-contract.md`, `client-preference-persistence-contract.md`; complete original Files editor/resource/controller/IO/draft/surface bodies and the existing canonical Backend public FileResource, draft and IO contracts being delegated. |
| Settings | `syntax-resource-binding-contract.md`, `client-preference-persistence-contract.md`, `i18n-key-contract.md`; original dialog/appearance/locale/fonts/syntax implementation and affected tests. |
| Syntax, Shared | `syntax-resource-binding-contract.md` and original registry/parsing/service/adapter bodies and controls. |
| Terminal | `pi-rpc-gui-contract.md`, `workspace-switch-contract.md`; original retained PTY/panel/registry/retirement implementation and tests. |
| Subagents | `pi-rpc-gui-contract.md`, `queue-control-contract.md`; original inspection/steering/browser/surface/placement source and tests, actual Sessions inspection facade. |
| Workspace | `workspace-dock-snapshot-contract.md`, `workspace-switch-contract.md`; original navigation/registration/scoped close and late restoration source and tests. |
| Shell | `gpui-window-chrome.md`, `i18n-key-contract.md`; original shell layout/chrome/notices and behavioral controls. |

If another boundary becomes involved, read its indexed normative contract before
editing that integration. Feature owners must preserve and delegate canonical
policy, not reproduce it. Historical evidence packets and unrelated predecessor
proposals remain parent-wide preservation/review material. Missing separate
remote-task references are recorded, outside this UI-only slice and must not be
fabricated. No behavior or test is waived by narrowing up-front history reading.

Deliver exact source/test/assertion mapping and honest scope: complete applicable
reads, implemented source, actual executed tests, and open composition/native
gates are separate claims. Preserve original sources until receiver acceptance.
Parent owns root files, snapshots, integration and global acceptance.
