Current scoped source-review verdict: PASS after parent repairs. Both prior P1 findings are resolved. No unresolved in-scope blocking finding remains in the six foundations, their tests or parent registration. This acceptance and repair review used read-only source and evidence checks; the parent executed the Cargo and formatting gates.

## Repair review

The current controls Harness retains a FocusHandle at line 19 and tracks it on the stable `fixture-focus` div at lines 32 and 33. After painting, the enabled fixture focuses this scope at line 84, then sends actual Tab, checks button focus and sends Enter at lines 97 through 99. Space follows at line 103. Independent counters still require one pointer callback and two keyboard callbacks. The disabled fixture establishes the same initial focus at line 133, sends Tab/Enter/Space and requires zero callbacks. This resolves the first P1. Both tests pass in `foundation-components-r2.log`.

The configured Button now checks `button.is_selected()` at line 157. The rendered fixture still independently checks the localized name and 24 px width and height. This matches pinned Kit's distinction between selected styling and accessibility metadata and resolves the second P1. The override test passes in the completed component rerun.

I re-read both changed files in full. The let-chain formatting in `extension_binding.rs` preserves the reviewed state contract; its six tests pass. The remaining twelve in-scope hashes match the original review exactly. The original REWORK report and failed orchestration run/session remain under `/tmp/minipi-ui-component-foundations-20261012/retention/failed-review-98f41cac`. The historical findings below and the failed component receipt keep their original outcome.

## Historical findings, now resolved

1. P1, `crates/minipi-ui/src/ui/components/controls/tests.rs:83`: the enabled-control test fails its focus assertion after the pointer click and Tab, so it never reaches the Enter and Space callback assertions. The completed `foundation-components.log` records `Some(false)` versus `Some(true)` here. The fixture paints stock Root but does not establish an initial focused scope before sending Tab. Pinned Base Root binds Tab in its `Root` key context, and the component Button deliberately prevents mouse-down focus. The failure establishes that this fixture has not proved the advertised keyboard contract; it does not establish a defect in `icon_action`. Minimal recommendation: establish a retained, focused fixture scope under Root, then send actual Tab and verify the button's focus before Enter and Space. Keep the pointer assertion and both keyboard callback counters. Rerun the focused component gate against the repaired source.

2. P1, `crates/minipi-ui/src/ui/components/controls/tests.rs:146`: the override fixture expects `ElementSnapshot::selected()` to report the styling selection. The completed component gate records `None` versus `Some(true)`. Pinned `gpui-component-0.7.0/src/button/button.rs:490` explicitly separates `Selectable::selected` styling from accessibility metadata; Button renders selection styling without `aria_selected`. Minimal recommendation: assert `Selectable::is_selected()` on the configured Button to prove that the returned builder preserves caller selection, and retain the independent rendered label and 24 px bounds assertions. Do not change the helper's production semantics or add accessibility selection merely to satisfy this assertion.

The parent repaired these findings. This reviewer made no repository source changes.

## Source and contract review

I read the task PRD, design, implementation plan, every `check.jsonl` entry, and the requested humanizer skill in embedded mode. I read the complete applicable UI guideline sections from disk, including ownership, shared components, pane appearance, Session presentation, callback/Root rules, testing and preservation. Pinned Kit/Base/component source supplied the Button, Tab/Tabs, observation and keyboard-helper semantics used above. Workspace inheritance supplies Kit 0.7.0; the package-documentation direct-dependency warning is not a dependency finding.

Shared controls and pane tabs remain independent of Session, workspace and shell controllers. `icon_action` returns the existing Kit Button with caller-owned identity, disabled state, size and callback builders. `compact_outline` retains its original body. Pane helpers return stock Tab/Tabs and a composable header, preserving caller ownership of selected state, visible positions/count, activation, scrolling and Dock policy. Geometry assertions use independent 40/32/4 px expectations. Pinned Base explicitly leaves keyboard navigation out of Tab/Tabs; these foundations preserve that existing behavior and do not establish a complete desktop tab-navigation contract.

The four Session foundations remain private children of `panel.rs`. Image tiles retain the original `Arc<Image>` for decoding and viewer delivery, borrow callback arguments, and preserve thumbnail Cover versus gallery Contain modes and their distinct dimensions. The tests include actual pointer delivery with `Arc::ptr_eq`, inert behavior without a callback, and GPUI's corrupt-image fallback with a bounded wait. Gallery allocation and captions remain caller-owned. Setting triggers retain caller focus and expanded state, consume Confirm once, and leave stock pointer/popover behavior and Cancel policy with callers. Its tests paint handlers before typed action dispatch and exercise the stock pointer trigger and caller focus restoration.

Extension binding borrows the pending domain request, keeps Input and Editor drafts independent, leaves live widgets alone for unchanged identity, ignores foreign accepted results, preserves refused answers and prevents completed widgets from being archived on a direct request switch. `answer_eligible` is local identity correlation. Existing backend `answer_extension` separately validates lease, request version/generation, lifecycle admission, answer method and service deadline; the new binding does not bypass or duplicate that authority. The tests cover A/B/A switching, exact whitespace, empty drafts, same identity, absence/expiry, refusal, stale completion and direct accepted-request replacement.

Draft binding borrows `ConversationDrafts`, writes only text through the existing domain setter and leaves images intact. It saves pending edits before a slot switch, lets pending same-slot input win over a late update, consumes the refusal guard for one resource notification and matches slot plus exact editor text before returning a clear. The documented caller obligation to use `replace_if_matches` for text and images preserves domain payload authority. Tests cover slot independence, image allocation retention, late changes, runtime slot transitions, refusal and whitespace-sensitive acceptance.

Only documented `dead_code` allowances appear in the six foundation implementations. They are scoped to staged functions/types/impls or the dedicated image-tile module. I found no fake production consumers, new dependency declarations, broad visibility exports or suppression of other warning classes.

## Preservation and verification

Against the immutable dirty-source baseline, `components.rs` adds only the pane module declaration, `panel.rs` adds only four private module declarations, and controls adds imports, the helper and its test declaration. The original production composer, extensions, settings, information/sections, attachments, image viewer, transcript, FilesSurface, workspace subagents, shell layout and workspace navigator remain byte-identical to that baseline. The external usize fixes in `rows.rs` and the original transcript tests are outside this delivery and are not findings or rollback recommendations.

Read-only Git comparison with `GIT_OPTIONAL_LOCKS=0` confirmed that current stage entries and the complete cached binary patch match `preservation/index.entries.nul` and `preservation/staged.patch`. The inherited index contains 237 staged paths, so `noStagedFiles` is false. `preserveStagedIndex:true` is launch policy and is not a report field. No index restoration or staging operation was performed.

I read the actual parent receipts and logs without running Cargo or rustfmt. `combined-gates-r2.progress.json` records all eight gates completed and `finished:true`:

| Gate | Recorded result |
| --- | --- |
| `combined-ui-check-r4` | Exit 0; all-target UI check |
| `foundation-components-r2` | Exit 0; 5 passed, 0 failed |
| `foundation-image-tile-r2` | Exit 0; 5 passed, 0 failed |
| `foundation-setting-trigger-r2` | Exit 0; 2 passed, 0 failed |
| `foundation-extension-binding-r2` | Exit 0; 6 passed, 0 failed |
| `foundation-draft-binding-r2` | Exit 0; 5 passed, 0 failed |
| `foundation-ui-architecture-r2` | Exit 0; 12 passed, 0 failed |
| `foundation-ui-clippy-r2` | Exit 0; strict UI library/tests Clippy |
| `foundation-format` | Exit 0; read-only format check of all 14 files |

The six test gates record 35 distinct passing cases, with no failed or ignored cases. Every receipt has `changedInputs: []`, and each receipt's before/after maps matches all 14 current source hashes. These bounded input maps do not establish an exact compile graph. Cargo logs retain the inherited `block v0.1.6` future-incompatibility notice. The original component receipt still records exit 101, 3 passed and 2 failed; the initial frozen baseline's working-dot i32 compilation failure remains separate.

Production migration and native visual acceptance remain pending. This review establishes scoped source acceptance and verifies the parent's virtual/state test evidence. No desktop window or system clipboard operation was performed.

## Source hashes

SHA-256 values below are current at repair-review close. Twelve match the prior review. The two changed files were fully re-read: controls fixtures and extension-binding formatting. All 14 were checked again at the end and matched the completed gate input maps. Paths are relative to `crates/minipi-ui/src/ui/`.

```text
components.rs                              16c09ff546fe4e1ae12108553ef6e10f9e7fde3b68f60d255ca89e0a49962323
components/controls.rs                     8ecc06cf1680507dd40492655fae70088114c8b70f3e1dd1c606e03060c20d6f
components/controls/tests.rs               dbca46e00644c0b7aa28eedb0945ebca3bb43edcec9eb6d97a505d384dd2c524
components/pane_tabs.rs                    90a2b321b7b666c009265827a6fa1bbfa411410fc9e388a12afc4a18eae02b5e
components/pane_tabs/tests.rs              af10cdb3299cb7dfef65ea32a3c465616511c0cb4d4d959553bfea218b6a0194
sessions/panel.rs                          a11db22c9052a3886f5f1a593e9c7d336b16eaaa801c4f9984e10e0e887e14ff
sessions/panel/image_tile.rs               b83749aff6c1a660f03d1864684d06ab20420841f1c6c2b98f888e586810dba4
sessions/panel/image_tile/tests.rs         ee07efc9a102f1aa6a862b8c2c92e1e9ef3b173e5c1e6563817aa4dcd5e599ee
sessions/panel/setting_trigger.rs          f5e5de1687479239ed8b53cf851bbafb691f57e508f8566723b3db4cd9f9bb97
sessions/panel/setting_trigger/tests.rs    75e85ef3945e9683cad861d15cba78a2470bffc5980af6a9675529f86c3c7f40
sessions/panel/extension_binding.rs        34ca5b01e9cf2c66f512d40c07c13691c223da09f427c3c89ddccead99e30c61
sessions/panel/extension_binding/tests.rs  c1108453ce06b59fd89214d7a2c000ebd210be551945570ecefc753338d61567
sessions/panel/draft_binding.rs            64a01ac70383c8bb13f39d1b14ec8996e74379d4775bc15aea542e8c76f1c494
sessions/panel/draft_binding/tests.rs      25b30f993288c1e6637bc686a7052b5d154d38fa27c51316824a619a62f650a8
```

No unresolved in-scope blocker remains. Future production adoption must retain the reviewed caller contracts and receive its own migration and native acceptance evidence.
