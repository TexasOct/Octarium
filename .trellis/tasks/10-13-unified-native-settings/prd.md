# Unified native settings dialog

## Goal

Implement the approved Material 3 settings dialog in native GPUI with unified appearance, syntax highlighting and locale pages; refine selector arrows and spacing.

## Requirements

- Replace the separate appearance, syntax-resource and locale rail controls with one unified settings dialog.
- Match the approved Material 3 HTML design, including the enlarged appearance and code samples.
- Provide Appearance, Code highlighting and Language pages with immediate application and existing durable preference persistence.
- Keep all existing appearance modes/presets, independent light/dark highlighting choices and System/Chinese/English locale choices.
- Resource import/reload must use the existing real validated resource pipeline and preserve open editor state.
- Selectors must have a restrained chevron, balanced horizontal padding, reserved marker space, readable labels and theme-consistent popup rows. Refine the HTML selector to show the intended geometry.
- Retain a settings entry when the navigator is collapsed. Support keyboard opening, dismissal and focus restoration.
- Reset only the current page; use existing save-error feedback rather than reporting a durable save before completion.
- Preserve unrelated staged and unstaged work. Do not upgrade dependencies or redesign backend persistence.

## Current-branch presentation refinement

The user supplied native screenshots and authorized direct implementation in the current branch:

- Improve the selected category's icon/text readability with a matched Material container/foreground pair.
- Extract a common selector presentation for the actual syntax and language controls, using existing theme surfaces, borders, hover feedback and fixed label/chevron geometry.
- Remove the bottom-left immediate-application note while retaining scoped Reset and Done.

This increment changes presentation in `ui/settings/dialog.rs`, `locale.rs`, their module root and the new settings-private `selector.rs`. Selection/menu lifetimes, resource operations and persistence remain with existing owners. The existing theme contrast matrix also covers the accent container pair used by selected categories. Implementation stays in the current branch as requested; no isolated implementation worktree, staging or commit is needed for this increment.

The refinement passes 18 focused tests, changed-path formatting, all-target check and strict Clippy on stable current inputs. [Presentation verification](evidence/style-refinement/verification.md) records this increment separately from earlier integration failures and the original task's remaining compositor acceptance.

## Acceptance Criteria

- [ ] The actual native settings trigger opens one dialog containing all three pages.
- [ ] Appearance changes and system appearance updates affect the open dialog and workspace immediately.
- [ ] Light/dark highlighting choices and actual resource import/reload retain editor text, undo, selection and scroll.
- [ ] Locale changes update retained settings content immediately and persist through existing client preferences.
- [ ] Selector labels, chevrons and popup selection markers do not crowd at supported native widths.
- [ ] Keyboard navigation, Escape/Done/backdrop dismissal and reopening leave no stale dialog state.
- [ ] Focused production-control GPUI tests, i18n coverage, formatting, UI checks and relevant regression checks pass.
- [x] HTML selector geometry is corrected and its preview checks pass.
- [ ] Independent review and native screenshot inspection are recorded with their actual coverage.

## Verification status

The reviewed native implementation is integrated. The source-bound integrated batch passed 37 test cases and all-target compilation; the normal desktop executable built successfully. Core settings path formatting also passed. See [integrated verification](evidence/integrated/verification.md) for commands, source scope and original failures.

Acceptance remains open: later parallel Agent-tab changes block current regression compilation; strict Clippy and five retained files' formatting are not green; native launches painted only a noninteractive first frame and did not produce settings-dialog screenshots. Painted GPUI production-control tests cover admitted settings changes and retained editor state, but do not satisfy the remaining compositor checks. No whole-task completion or repository-wide pass is claimed.

## Authorization

The user approved the HTML design and explicitly requested native implementation on 2026-10-13: “开始进行真实实现…选择器…箭头和右边距不美观，请开始”.
