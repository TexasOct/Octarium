# Parent review of the initial direct host

This is a bounded parent source/evidence review, not the final independent core
review or C1 acceptance. Native run `6f8322ee-3b60-4d27-9acc-ccd93a35d6f7`
terminated normally and received checked runtime acceptance. No supervisor
requests remained. Its report calls the delivery BLOCKED while explicitly
reporting no external blocker; classify this as **partial implementation**.

## Verified increment

Read all five changed/new source and test bodies and the saved native report.
Compared the preceding source packet: only framework `dock.rs`, `lib.rs`,
`panel.rs`, `close.rs` and `tests/host_lifecycle.rs` changed. Other captured
registry/restore/snapshot/Workspace/manifest/lock inputs remain identical.
Retained command logs and exits confirm check/test/strict Clippy/owned formatting
all exited 0; tests are 9 unit + 3 registration + 1 lifecycle. No unchanged tests
were rerun by the parent.

Parent `lens_diagnostics(source=lsp, scope=paths, concurrency=1, waitMs=10000)`
checked those five files: clean=5, findings/unsupported/unavailable/failed/
inconclusive=0. This supplies the LSP coverage unavailable to the writer.

The current index entries and staged patch match the direct-input packet:
`7b31d364025087c75a9489a32ea49d14c2fb84e569eb311d8828c669a2395759`
and `1db406abfb647c6d057fdc179dfe7e6c4bf7b0e97931d25efb2b59f50f0e52ed`.
Preserved source, original report, native artifacts, immutable retained-session
prefix and exact command receipts under:
`/var/folders/z1/x_q902n155vc8_nypm6nw_sc0000gn/T/minipi-ui-host-c1-0ppnwvef/core-main-57kv26sy/direct-core-step`.

## Remaining findings from actual code

1. `PanelRegistration::from_panel` requires a Kit Panel. There is no standard
   Render/Focusable builder or `PanelPresentation` yet, so the simple-page
   public contract is not delivered.
2. Close only has direct method callers. No mounted title/menu control reaches
   the original host admission; no consumer-readable key accessor exists.
3. Unknown restored leaves have no `PanelRegistration` and cannot pass
   `request_close`. Equal unknown leaves still require separate exact targets.
4. `DockHost::open` rejects an unmounted retained registration. Remount must use
   the original retained view and leave drafts/local state intact.
5. Pending suppression is keyed by logical key. Removal/layout replacement must
   retire stale pending admission so a new live instance cannot be blocked by
   an old request; original request/host/view checks must remain authoritative.
6. The lifecycle test does not assert the actual mounted view disappears after
   acceptance. Add that assertion along with painted routing, focus/activation,
   refusal, cross-host and stale replacement/removal coverage.
7. Factories, correlated completion and injected Material actions remain absent.

## Execution refinement within the existing core grant

Continue the exact retained writer with one independently verifiable connected
slice: standard page + presentation + actual close controls and lifecycle fences.
The subsequent core slice completes registered factories/pending adoption; the
last completes Material action injection and integrated core review. These are
bounded internal C1 steps, not reduced final criteria or new product tasks.
D4 still forbids old Workspace host API compatibility facades. Consumers wait
for the complete reviewed core. No new approval or external unblock is needed.
