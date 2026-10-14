# Implementation plan

1. Preserve live HEAD/index and source before-images. Prepare the isolated native
   candidate from the current working tree, including ignored Trellis context.
2. Read all task/spec artifacts and installed pinned Kit Dialog/Select APIs.
3. Implement the unified native settings shell and retain live page/selector state.
   Reuse actual setters, persistence, resource validation and existing UI tokens.
4. Migrate the three production entry points and add typed i18n copy in both catalogs.
5. Exercise real painted controls, page navigation, native selectors, live theme/
   locale updates, scoped reset, dismissal/reopening and collapsed-rail reachability.
6. Run serial focused UI settings/appearance/locale/chrome/client-preference tests,
   i18n contract tests, architecture tests, changed-source rustfmt checks, UI all-target
   check and strict UI Clippy. Preserve original failures and exact command receipts.
7. Independently review the candidate against its copied baseline and accepted
   design. Route any concrete findings to the sole native writer.
8. Verify baseline/live fingerprints before integration; apply only the candidate's
   actual delta, preserving existing staging. Probe changed native files and run
   appropriate integrated gates. Build and inspect native light/dark settings
   screenshots with selector/detail coverage when the harness supports it.
9. Update relevant executable UI contracts and task evidence. Leave broader task
   gates honestly open if any runtime/native requirement lacks evidence.

The parent also refines the HTML selector chevron/right inset and re-runs the
existing settings/contrast browser checks independently of native mutation work.

## Lane board

| Lane | Owner/cwd | Authority | Gate | Handoff |
| --- | --- | --- | --- | --- |
| Native settings UI | sole trellis-implement writer; /Users/texas/Workspace/.minipi-ui-recovery/settings-dialog-20261013 | native settings, necessary AppView/sidebar/chrome integration, typed i18n and focused tests; no commits/delegation | focused GPUI/i18n/check/Clippy and independent review | candidate delta, receipts, changed files and source hashes |
| HTML selectors | parent; /Users/texas/Workspace/minipi-ui | .trellis/previews HTML/CSS and browser receipts | existing browser geometry/contrast checks | updated preview |
| Integration | parent, after native writer/review stop | only reviewed native delta; preserve concurrent live work | live fingerprint comparison and relevant integrated gates | current-source delivery |
