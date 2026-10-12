# Component foundation verification

The six foundations are implemented and registered. Existing production
consumers retain their original implementations until the separate migration
confirmation. Final evidence is retained in `verification-20261012/`.

## Delivered interfaces

| Foundation | Source relative to `crates/minipi-ui/src/ui/` | Ownership |
| --- | --- | --- |
| Pane header and tabs | `components/pane_tabs.rs` | Stock pane geometry and semantics; callers own state and activation |
| Icon action | `components/controls.rs` | Existing Kit Button with localized name; callers retain builders |
| Image tile | `sessions/panel/image_tile.rs` | Thumbnail/gallery geometry, fallback and original image identity |
| Setting trigger | `sessions/panel/setting_trigger.rs` | Retained focus, expanded state and one Confirm; callers own Cancel/menu policy |
| Extension binding | `sessions/panel/extension_binding.rs` | Independent request drafts and correlated cleanup; backend owns admission |
| Draft binding | `sessions/panel/draft_binding.rs` | Exact slot text and refusal/latest-input handling; domain owns images/payloads |

The two module roots add restricted declarations only. `compact_outline`
retains its original implementation. No dependencies, wire types or locales
were changed by the foundation stage.

## Final validation

All nine `continuation-final-r1` commands exited zero, from the primary checkout,
against one identical source inventory before and after every command. The
inventory SHA-256 maps and complete logs are retained with their actual receipts.

| Gate | Result |
| --- | --- |
| Read-only rustfmt of 14 task source files | PASS |
| `minipi-ui --all-targets` compilation | PASS |
| Components: pane tabs and icon action | 5 passed |
| Image tile | 5 passed |
| Setting trigger | 2 passed |
| Extension binding | 6 passed |
| Draft binding | 5 passed |
| UI architecture | 12 passed |
| Strict UI lib/tests Clippy, `-D warnings` | PASS |

There are 23 focused foundation tests and 12 architecture tests, for 35
distinct passes. Earlier successful reruns are not added to this count.
Cargo uses `+stable --locked --offline -j1`, and tests use
`--test-threads=1`. The dependency's existing `block v0.1.6` future-incompatibility
notice is retained in logs.

## Repair and historical results

The original component run completed with 3 passes and 2 failures. Its first
failure exposed an uninitialized fixture focus scope; the repaired harness
retains and paints a scope under stock Root before real Tab/Enter/Space input.
Pointer, disabled behavior and independent callback counters remain asserted.
The second failure expected styling selection in accessibility metadata;
the repaired test checks `Selectable::is_selected()` while retaining rendered
label and 24 px bounds. The continuation removed an unused test import.

The frozen pre-foundation baseline's working-dot `i32` identifier errors remain
failed history. Another task's `usize` repairs in `rows.rs` and
`panel/tests/transcript.rs` are preserved. Neither original failure is recast as
a successful result; copied receipts and logs live in `historical-failures/`.

The original review run `98f41cac-5274-4288-9be7-7360a4986774` was rejected for
missing no-staged-files acceptance evidence in an intentionally dirty checkout.
Its immutable changes-required report is preserved with SHA-256
`c23af963aae8e4934abdb88e6695fc5e359505ed0cfed436f5c53c9e0f2c11bf`
and the original failed native status. The prior session later resumed that
review and appended a follow-up verdict to its live report. That revision is
stored separately from both the immutable original and the continuation's final
independent review `300d1a6a-92c3-4778-ac0a-0f277ed815c1`.

## Preservation and remaining gates

Exact original staged entries and the cached binary patch matched at the earlier
review checkpoints. They later changed through concurrent staging, so final
equality with that original snapshot is not claimed. The native final review
delivery was rejected for this change; the source review remained PASS and all
passing source hashes remained current. The user explicitly authorized committing
after PASS without blocking on other concurrent modifications. The index is
nonempty and no old index was restored. Eleven existing production consumer
files remain byte-identical to the immutable working-source baseline. The
manifest records their hashes, the 14 task source hashes and outside-scope
working-indicator repairs.

Before that later authorization, this session performed no staging or commit.
The authorized task commit preserves other staged work. No dependency update,
production consumer migration, desktop launch or system clipboard action was
performed. Production
adoption/parity and native visual acceptance remain open. The user originally
requested implementation and module registration, then confirmation before
uniform replacement; this delivery preserves that gate.
