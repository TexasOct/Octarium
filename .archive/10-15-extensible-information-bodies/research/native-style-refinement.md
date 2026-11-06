# Native payload command refinement

Scope: user-reported native/Quiet-preview differences after the first implementation slice. The supplied screenshot showed centered, oversized Full input/Source disclosures, an empty heading and full-width separator before the second text output, and per-payload Copy controls visually detached from their contents. This changes native presentation only; the Quiet preview, group policy, source adapters and session command authority are not redesigned.

## Changes

- **Leading secondary disclosures:** Full input and Source data use a leading row at the same payload-column inset. The native Base Button is content-width, bounded by the available width, with explicit left justification, a small chevron/text gap and the existing `LABEL_SMALL` tier (11/16 at current native scale). Labels truncate within their recoverable accessible name instead of stretching a centered button across the result. Hover, active and keyboard focus-visible have explicit theme-driven treatments. No decorated card, primary commitment or new status is introduced.
- **No empty repeated headings:** the first result block retains the section name. Later ordinary text blocks keep their own Copy target within a reserved trailing slot, not a blank heading row. The heading's decorative bottom border is removed. Actual group-child hairlines remain unchanged. Even an empty text block reserves a reachable 24px Copy target, without manufacturing another operation or title.
- **One command lane:** payload format, Original/Formatted, Wrap and Copy share one heading. `ReadingControls` is the common owner used by the section toolbar and standalone technical requests; an external-toolbar flag prevents a duplicate command row in `PayloadView`. This applies to direct technical information as well as labelled tool sections. Label and action lanes wrap when necessary; wide layouts remain a compact 24px row, while narrow/expanded-text layouts keep all commands reachable without overlap.
- **Reliable native keyboard behavior:** the installed themed Kit Button cancels pointer focus acquisition. In this context that left focus on the previously opened tool header, so Space could collapse the tool rather than operate Wrap. Reading commands now use the same project-owned Base Button constructor as disclosure/Copy, with explicit quiet styling and natural click focus. Wrap exposes `aria_toggled` as well as a persistent selected surface; Tab, Space and Enter exercise the actual control, not a test-forced focus proxy.
- **Accurate scope labels:** Source inspection Copy says “Copy JSON value” / “复制 JSON 值”. Multi-block Copy labels identify section, ordinal and count through typed localization. Copy closures still use each block's exact original source, never a formatted view or concatenated sibling data.
- **Consistent formats and inherited colors:** a mixed section no longer labels all payloads as the format of its only structured block. Each structured payload can identify its own format, including the first block. `PayloadView` no longer overrides its caller's text color, preserving failed-output presentation. No additional semantic decoding or color palette is added.

## Owners

- `crates/ui-message/src/information/sections.rs`: section toolbar, Copy ownership and leading disclosure geometry.
- `crates/ui-message/src/content/view/controls.rs`: shared native reading-command lane and keyboard/pressed behavior.
- `crates/ui-message/src/content/view.rs` / `content.rs`: external-toolbar composition, unchanged source/reading state and enhancement paths.
- `crates/i18n/src/message.rs`, locale catalogs and catalog test fixtures: typed Copy scope wording.
- `crates/ui-sessions/src/panel/tests/transcript/payloads/style.rs`: native integration controls, declared by the existing payload test module.

Reading preferences, mounted-key adoption and `RemeasureInformation` remain owned by the existing prepared-content/transcript paths. The refactor does not create a second original/wrap state, merge content blocks, broaden visible custom defaults or change group count/summary. Original Copy, independent scroll and outer close/reopen behavior are retained by the existing regression suites.

## Verification and limits

Local receipts are under `/tmp/octarium-information-style-20261027/`; they apply to their actual checked working tree. No native OS window, model/provider or Pi session mutation was performed.

| Check | Evidence |
| --- | --- |
| New native style controls | Three tests passed in `retry-style.log`, including final Tab→Enter assertions |
| Leading disclosure/multiblock | Chinese/English × light/dark × 1200/470/360 pane widths: leading inset, content width, compact height, label origin, no empty subsequent headings, independent and empty-block Copy, native expanded state and Space/Enter |
| Technical toolbar | Chinese/English × 14/20 rem base × 1200/470/360 pane widths: one toolbar, bounded dimensions, command order/no overlap, Wrap checked state, keyboard focus/activation, exact Copy; no second leaf toolbar |
| Mixed outputs | JSON/text/image/text order, local format label, no empty headings on following blocks and independent text Copy |
| Message/localization | `final-leafs.log`: 41 message tests and 19 localization tests passed |
| Full Sessions | `final-sessions.log`: **528 passed, 28 ignored**, zero failures; this working tree also contains concurrent tests, so count growth is not attributed entirely to this task |
| Child consumers | `final-child.log`: **82 + 1 + 4** passed |
| Architecture | `final-architecture.log`: **19** passed |
| Changed-file diagnostics | Active probe confirmed all nine requested production/test paths clean, no errors |
| Scoped formatting | Explicit changed-path rustfmt check and scoped `git diff --check` passed |

The integration tests inspect actual native bounds and run real pointer/key handlers in virtual windows. They do **not** prove compositor appearance or exact focus-ring color/paint: focus-visible styling is present in production, but current snapshots expose focus/checked/expanded, not every rendered color. No fresh OS screenshot is claimed. A human native-window visual pass remains needed, particularly for custom fonts and display scaling beyond the tested rem values.

### Concurrent build changes — not reported as green

During final validation a separate logging/search integration was actively changing dependencies and event shapes. Earlier temporary failures included `Logger` Debug, missing `octarium_logging` wiring and event-reference type changes; these were not repaired or reverted by this style task. After those changes became compilable, the full native suites above were rerun and passed.

The delivery recheck (`delivery-workspace-check.log`) now passes full-workspace all-target compilation. Full-workspace Clippy is still blocked by the concurrent Pi instrumentation argument count (`delivery-workspace-clippy.log`). Earlier final-check attempts recorded these independent issues:

- `workspace-check-final.log`: Backend service tests construct `RoutedExecutionEvent::Released` without newly added `code/observation` fields.
- `workspace-clippy-final.log`: Pi `instrumentation.rs::trace` exceeds Clippy's argument limit.
- `scoped-final.log`: even scoped message Clippy reached a `collapsible_if` in concurrently added `ui-text/src/instrumentation.rs`.
- `workspace-format-final.log`: formatting drift in concurrent logging/runtime integration files; the style task's explicit file check passed separately.

Do not reuse the preceding slice's full-workspace PASS as acceptance of the current dirty tree. Compilation has been refreshed successfully; workspace-wide Clippy/format checks still need to be rerun after those independent edits settle. No stage-wide AC or native OS acceptance is closed by this refinement.
