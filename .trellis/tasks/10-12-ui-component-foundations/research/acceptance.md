# Foundation acceptance

Implementation and module registration are accepted. Production consumers have
not adopted the new helpers. Unified replacement requires the user's confirmation;
native appearance and OS accessibility remain separate acceptance work.

## Interfaces and registration

| Foundation | Source relative to `crates/minipi-ui/src/ui/` | Contract |
| --- | --- | --- |
| Pane tabs and header | `components/pane_tabs.rs` | Stock Tab/Tabs and caller-composed header; caller owns state and activation |
| Icon action | `components/controls.rs` | Localized compact ghost Button with caller builder overrides |
| Image tile | `sessions/panel/image_tile.rs` | Cached original image, explicit presentation, caller-owned viewer callback |
| Setting trigger | `sessions/panel/setting_trigger.rs` | Retained caller focus, expanded semantics and consumed Confirm |
| Extension binding | `sessions/panel/extension_binding.rs` | Independent request-scoped Input/Editor drafts and matched cleanup |
| Draft binding | `sessions/panel/draft_binding.rs` | Exact text and slot synchronization with caller-owned payload authority |

`components.rs` registers the shared pane module. `sessions/panel.rs` registers
four private Session modules. `compact_outline` and existing feature renderers,
state fields and callbacks are preserved by this delivery. No dependency upgrade
or production migration was performed.

## Verification

Evidence root: `/tmp/minipi-ui-component-foundations-20261012/validation/`.
Each named gate has its original `.receipt.json` and complete `.log`.

| Receipt label | Result |
| --- | --- |
| `combined-ui-check-r4` | All-target UI check, exit 0 |
| `foundation-components-r2` | 5 passed |
| `foundation-image-tile-r2` | 5 passed |
| `foundation-setting-trigger-r2` | 2 passed |
| `foundation-extension-binding-r2` | 6 passed |
| `foundation-draft-binding-r2` | 5 passed |
| `foundation-ui-architecture-r2` | 12 passed |
| `foundation-ui-clippy-r2` | Strict UI lib/tests Clippy, exit 0 |
| `foundation-format` | Read-only format check of 14 files, exit 0 |

The tests establish 23 focused cases plus 12 architecture cases, counted once.
All nine receipts have `changedInputs: []`. Active LSP probing of the same 14
files reported clean coverage for all 14, with zero diagnostics and no unavailable
or inconclusive paths. The inventories establish their recorded scope, not an
exact compile graph. Cargo retains the dependency's `block v0.1.6` future
incompatibility notice.

## Independent review

Implementation workflow: `02bd746a-29d3-49a6-9788-08dede5d338e`, six completed
isolated writers. Parent alone imported leased files and changed module roots.

The original reviewer `98f41cac-5274-4288-9be7-7360a4986774` returned REWORK for
two icon-action fixture assertions. Its delivery was rejected by the default
empty-index evidence policy. Its original report, run and session remain under
`/tmp/minipi-ui-component-foundations-20261012/retention/failed-review-98f41cac`.

Parent established a retained focused fixture scope for actual Tab/Enter/Space
and checked caller-selected styling through `Selectable::is_selected()`.
The same retained reviewer resumed as `75619541-026d-4867-819e-86613fb79af0` with
checked `preserveStagedIndex:true`, re-read the repaired source, and returned
scoped PASS with no unresolved in-scope blocking findings. Native status records
completed checked acceptance. The mapped report still uses its predecessor's
output directory; its current producing run is the resumed ID above.

Report: `/Users/texas/.pi/agent/sessions/--Users-texas-Workspace-minipi-ui--/subagent-artifacts/outputs/98f41cac-5274-4288-9be7-7360a4986774/review/foundations.md`.

## Preservation and cutoff

At independent review close, original staged entries and the cached binary patch
matched `preservation/index.entries.nul` and `preservation/staged.patch`. The
inherited staging was nonempty, so `noStagedFiles=false` remains truthful.

A later parent closure check observed 42 added index paths and 28 changed staged
entries, with no removed paths. No actor attribution is established. All current
recorded source inputs still match `combined-ui-check-r4`, and HEAD remains
`776ae127c80d134ac6c8a0503468be22a57d8925`. The current index, entries and cached
patch were retained under `preservation/closure-observed-index/`; no old index
was restored. Source acceptance remains applicable; the review-time staging
comparison does not claim that the later index is identical.

The task stays unarchived. This delivery does not authorize staging, commits or
unified replacement. The later unverified `continuation-final-r1` documentation
reference has been corrected to the actual receipts listed above.

## Historical failures and remaining work

Retain the frozen baseline's two working-dot i32 compiler errors, initial helper
import/compiler failures, and original component result of 3 passed/2 failed
under their original receipts. Current live usize fixes were preserved. Later
passing results do not relabel those failures.

On user confirmation, adopt these interfaces in the real callers and verify the
affected production interactions, then perform separately authorized native
acceptance. Remove staged dead-code allowances as production consumers migrate.
