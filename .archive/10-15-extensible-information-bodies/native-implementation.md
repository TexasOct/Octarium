# Native implementation — first verified slice

Status: **archived on user request, not whole-plan acceptance**. See [archive disposition](archive-note.md) for the complete delivered-slice map and retained open work. The original first-slice checkpoint below was **in progress**. The user authorized native work with “开始实现” after approving the Quiet preview and its real grouping rules. Earlier document-only restrictions are superseded for this task. Original PRD AC1–AC9 remain open until their complete scope is verified.

## Subsequent native style refinement

The user-reported screenshot differences are addressed in [native-style-refinement.md](research/native-style-refinement.md): leading small content-width Input/Source entries, no empty multi-text heading/separator, one format/reading/Copy lane, correct native pointer-to-keyboard focus and Wrap pressed semantics. Latest scoped/native tests and independent workspace build blockers are recorded there; the full-workspace PASS rows below belong to the earlier checked slice, not the current concurrently changing tree.

## Subsequent committed-entry adaptation

After [session statistics](research/entry-appended-statistics.md), the user authorized
bounded native adaptation. The [entry adaptation record](research/entry-appended-adaptation.md)
documents live entry decoding, neutral context metadata, cursor-safe reconciliation,
source/display identity and native Copy evidence. It supersedes only the corresponding
open transport/null-context items below; broader custom semantic/control, producer and
whole-plan acceptance remain open. Its validation applies to the later working tree,
not the earlier receipts on this page.

## Subsequent Thinking and standalone compact delivery

The later [compact / Thinking implementation record](research/compaction-visual-design.md)
documents neutral Thinking headers, removal of the redundant second Thinking
label, typed manual RPC, the bounded panel-local pending intent and a standalone
compact Stream item. This explicitly supersedes earlier compact action-chain
membership, not the remaining groups' summary/count/default-collapse policy.
Its native/package and workspace check receipts are later than those below;
none close the whole-plan ACs or OS/selected-producer acceptance.
General command/skill queue work remains a [design with open scope](research/queued-command-skill-design.md).

## Delivered in this slice

### Source-owned payload correspondence

- `domain::session::message::PayloadCoverage` records adapter-proved normalization, opaque additional values and full-source ownership. Unknown full envelopes reuse `NormalizedMessage.raw`; no second whole-envelope copy is stored by the proof. Additional values share an immutable `Arc` slice.
- `octarium-pi/src/protocol/coverage.rs` owns Pi content/envelope correspondence and remaining-field decomposition. Both live message normalization and saved/history normalization use it. The adapter clones unrepresented fields only, not a whole content map just to delete its text/image data.
- The production UI no longer decodes `role/type/content/summary/details` to determine envelope ownership. It consumes neutral proof. Visible ordinary user/assistant records with unsupported content stay inspectable through an adapter-declared full-envelope fallback; hidden records stay hidden.
- Nine source-codec tests moved from UI to Pi, with live/saved and unknown controls added. Neutral UI fixtures deliberately use a different source envelope. No real non-Pi driver is claimed.
- Source-only/metadata-only records keep their previous hidden-row policy. This slice does not automatically make every `additional` value a new transcript operation.

### Native result reading

- Settled operations render Output before secondary complete Input. Input starts collapsed when Output exists; active operations retain their input scope. Original section indexes/keys and strict call/result pairing are unchanged.
- Adapter-proved additional tool metadata is available under a closed **Source data · JSON value** disclosure. It is opaque inspection, not diff/diagnostic semantics. Unknown full-source fallback displays the envelope once and does not repeat secondary metadata.
- Ordered multiple output blocks keep their sources and per-payload Copy. Source inspection does not claim Output provenance or increase operation counts. Direct bash output source location no longer points to its secondary input.
- Generic JSON formatting preserves member order, duplicate keys, numeric and string lexemes. Complete original argument buffers are retained instead of being silently replaced by serialized values. Partial/invalid/unsupported-number parsing falls back to original text.
- Native Original/Formatted, Wrap and secondary Input/Source disclosure preferences retain state with the prepared payload's UI-only document slot. A mounted-key bridge adopts those preferences across source revisions; closing/reopening an outer group does not reset them. Independent mounted code leaves keep independent horizontal handles. Native UI checks exercise actual remount and revision, not just one-frame toggling. Code/JSON/terminal text preserves lines by default, with a tested horizontal scroll range; wrapping changes only reading geometry. Source Copy buttons remain original; full keyboard selection in the readable JSON view copies the complete original source. A partial selection copies the visible selected fragment, not an invented source offset.
- `ui-text::TextDocument::render_code` and Markdown now share one readonly leaf and the existing accepted `ui-syntax` registry. Direct JSON/incomplete JSON and identified source-read code receive syntax foreground without fabricated Markdown fences. Unknown/pending/failed syntax remains literal/readable. No grammar/theme dependency or second registry was added. Terminal contents are not interpreted as executable ANSI or shell syntax.
- Local Original/Wrap/Input/Source changes explicitly remeasure their child and outer group via a presentation-only event. A native UI test proves the retained child height increases after input/source expansion.

### Existing groups, larger reading space

Group membership, prose/hidden boundaries, factual summary/count, leading tool state, default outer collapse and command authority remain with the existing native owners. No preview algorithm was transplanted into the domain.

Group maximum is now `min(616px, 70% of window height)`; detail maximum is `min(504px, 60% of window height)`. Short groups remain natural height. Main and child hosts provide retained reading geometry; cap changes replace renderer inputs and invalidate nested/outer measurements. Height-only resize, independent nested scroll, disclosure and canonical identity are exercised by native virtual-window tests. These current fixed ceiling values follow the approved preview; full application zoom remains a separate concern.

## Scope and coexistence

Work began on dirty HEAD `9b7a7e4502f324aada999b0d51e69a00f43a1947` with substantial existing UI, memory, image and logging work. Those changes were not reset/stashed. Existing modules were edited locally at their current facades; formatting was scoped with `skip_children=true`, not a whole-tree rewrite. The final Git diff includes other work and must not be attributed wholesale to this slice. No commit/staging was performed.

No SDK/provider call, actual desktop window or Pi history rewrite was needed. The local managed **Pi 1.4.0** package's published `session-manager.d.ts` was inspected as a pinned schema reference. Application-selected/cached runtime is still unknown; this is not an installed-app producer acceptance claim. Root/environment selection remains a later S0 gate for broader entry/custom adapters.

## Verification

Complete local logs are outside the repository under `/tmp/octarium-information-native-20261026/`. Counts apply to the checked working tree, not future changes or native OS behavior.

| Gate | Result / log |
| --- | --- |
| Initial core baseline | domain 41; Pi 144 passed / 3 ignored (`baseline-core.log`) |
| Initial message baseline | 44 passed before source-codec test relocation (`baseline-ui-message.log`) |
| Pi coverage seam | 11 tests passed, including relocated codec and new live/saved/unknown controls (`coverage-final.log`) |
| Core/text/message/i18n all targets | domain 41; i18n 19; Pi 154 / 3 ignored plus projection integration 28; ui-message 41; ui-text 153 (`batch-packages.log`; later i18n/message reruns below) |
| Latest message and localization | i18n 19, ui-message 41 (`final-message-i18n.log`); subsequent UI height callback has its own gates below |
| Native complete Sessions, final retained-state candidate | **524 passed / 28 ignored**, zero failures (`verified-sessions.log`) |
| Native child consumers, final candidate | **82 unit + 1 external stream + 4 canonical parity** passed (`verified-child.log`) |
| Native UI resize/disclosure control | larger group/detail, height-only resize and independent scroll covered in Sessions groups tests; source/input expansion increases actual retained child height and secondary disclosure survives outer close/reopen (`retain-disclosure.log`, `verified-sessions.log`) |
| Shared/direct highlighter | ui-text 153 includes direct JSON/Rust light/dark, exact full-source keyboard Copy, unknown fallback and existing Markdown/selection/scroll tests (`batch-packages.log`) |
| Horizontal/wrap/source controls | actual wheel range, wrapped height, original source/full keyboard Copy and source-revision preferences passed (`view-retained.log`, `verified-message.log`) |
| UI architecture | 17 passed (`architecture.log`) |
| Workspace compilation | `cargo check --workspace --all-targets --locked --offline -j1` passed (`checked-workspace.log`); later retained-state code was recompiled by full-workspace Clippy |
| Clippy, final candidate | **workspace**, all targets/features, `-D warnings` passed (`verified-workspace-clippy.log`) |
| Formatting, final candidate | `cargo fmt --all -- --check` and `git diff --check` passed (`verified-format.log`) |
| Active changed-path diagnostics | 20 production paths confirmed clean, zero errors; tests/package compilation remain separate evidence |

Commands use locked/offline Cargo, one job and one test thread. Test relocation changes per-package counts; it does not represent lost coverage. Current dependencies emit future-incompatibility notices for `block`/`nix`; these are not presented as this slice's fixes.

### Failures investigated rather than suppressed

- Full transcript initially exposed old IDs, Input-visibility expectations and work-clock positional assumptions. IDs now address the actual document root, secondary Input is explicitly opened in tests, and semantic content-row assertions exclude only the independent source-less timer footer. Group/Copy assertions remain intact.
- The Markdown dual-code Copy fixture dragged code-card padding. The failure reproduced at the previous 320/240 limits. Correcting endpoints to actual rem-based code insets preserved exact dual-source, scroll and mutation assertions. Production selection was not replaced by a test shortcut.
- A background custom message preserves a Settled/Idle parent under current domain/backend routing. Its test now verifies that state **and** retained visible custom content rather than incorrectly expecting Assistant Streaming.
- New horizontal access first failed the real range test; unwrapped direct text now owns intrinsic width. The test dispatches actual wheel input and proves the text shifted; it does not merely check `overflow_x_scroll` was called.
- A temporary stale `ui-app/search` missing-module cascade was checked against an existing concurrent module and successful `octarium-ui-app --all-targets` compilation. It was marked stale rather than overwritten; a declaration comment triggered the edit-path refresh. No search behavior was implemented here.
- A final remount test caught window-keyed reading preferences being lost when the group unmounted. Preferences now live with the prepared payload, with a mount bridge for revisions. Actual close/reopen and later source revision tests both pass.
- A local command initially timed out during the combined test batch; no completion was inferred. The complete Sessions run was restarted serially with an adequate limit and its zero exit retained.

## Still open — do not mark the plan complete

1. Remaining source-protocol interpretation: typed outcome/usage/title/echo facts, unknown delta/marker/comparison eligibility, tool summaries/purpose/terminal fields, live partial decoding and execution schema extraction. `Content::read_output` still identifies aliases; moving those semantics is next, not already done by adding language hints.
2. Full semantic adapter registration and genuine locality/negative architecture controls; historical 11-entry/custom and recent notice matrices. Live appended-entry transport and explicit-null context metadata now have the bounded adaptation above; non-null context replacement semantics, actual app-selected producer compatibility and full extension coverage remain open.
3. Validated diff/patch, structured diagnostics/locations, retrieval/reference/artifact schemas and eligible resource-opening routes. This slice offers opaque Source inspection, not schema-derived views.
4. Recent task/receipt/notification identity and coverage linking, no-similarity deduplication, real supervisor reply capabilities. No new control commands were invented.
5. Complete source inspection for custom/ordinary non-tool metadata under reviewed visibility policy. Metadata-only remains hidden as before.
6. End-to-end async formatting budgets, source-range projection for partial selections of transformed JSON, very large-document incremental preparation and measured memory/performance. Syntax cache reuses existing stale-reply cancellation, but that is not whole-body performance acceptance.
7. Full workspace **test** completion, native OS clipboard/accessibility/IME/compositor/zoom review, selected app runtime/installed producer execution and independent final acceptance. Full-workspace compilation, Clippy and formatting have passed for this candidate. Virtual-window evidence is not OS acceptance.

Next coherent slice: migrate the remaining tool-purpose/summary/terminal/partial-output facts into source adapters while preserving strict operation identity; then add validated structured changes/diagnostics using this neutral coverage and result-body foundation. Do not begin a separate conversation store or emulate other Agent protocols with Pi-shaped JSON.
