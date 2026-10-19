# C1 continuation — feature adapters and admission review

Status: partial C1 delivery; application adoption and C1 acceptance remain open.

## Source ownership

- Added Session and Terminal `src/host.rs`, narrow facade exports and framework
  dependencies. Each feature owns its persisted kind/key codec and retained
  panel registration. Existing Session/Terminal panels, resources and lifecycle
  implementations stay in place. No Workspace compatibility facade was added.
- Session retains `MiniPiSessionPanel` with `kind/sessionId`; Terminal retains
  `MiniPiTerminalPanel` with `kind/id`. Domain encoding/validation remains the
  source of wire syntax. Dynamic titles and original focus/activation callbacks
  continue through `from_panel_with_presentation` with only the close label set.
- Added adapter tests beside each feature. Existing assertions were not moved
  or removed. These tests use real feature entities through the public framework
  host; they do not establish production application adoption or runtime cleanup.

## Independent core review and fixes

A fresh read-only review found two admission/retention gaps before application
adoption. Both were fixed within the existing framework owner:

1. `open`/`open_at` could replace a registered unavailable leaf while its exact
   close request was pending. Admission now checks the current live target
   before mutation. A painted-close regression covers refusal during pending
   close, preserved layout and registry, and admission after cancel/accept.
2. A registration omitted from a restored layout remained retained without an
   owner-accessible retirement path. Added `retire_detached`, restricted to the
   exact retained registration absent from the live layout. It refuses mounted,
   stale and replacement registrations and never performs resource cleanup.
   Regression coverage verifies collection while the host itself remains alive.

The child design and parent risk contract were updated before the new retirement
API was implemented. Independent design review passed; subsequent source review
found no blockers in the scoped changes. Its lifetime-test limitation was fixed
by retaining the host through the weak-entity collection assertion.

## Verification

Commands ran serially with offline Cargo and `-j1` (locked after updating local
feature dependency edges). Raw logs are under `/tmp/minipi-host-*`:

| Check | Result | Log |
| --- | --- | --- |
| C1 five-package `check --all-targets --locked --offline -j1` | PASS before the subsequent core fix; later strict Clippy compiled the final core | `/tmp/minipi-host-adoption-check.log` |
| C1 five-package `clippy --all-targets --all-features --locked --offline -j1 -- -D warnings` | PASS | `/tmp/minipi-host-adoption-clippy.log` |
| Framework all targets | 28 passed | `/tmp/minipi-host-adoption-remaining.log` |
| Terminal all targets | 16 passed | same remaining log |
| Workspace all targets | 13 passed | same remaining log |
| Application all targets | 8 passed, before Cargo reached the failing Sessions suite | `/tmp/minipi-host-adoption-all-tests.log` |
| Sessions adapter tests | 2 passed | `/tmp/minipi-host-adoption-session-focused.log` |
| Framework Rustdoc | 1 passed | `/tmp/minipi-host-adoption-doc.log` |
| Changed Rust paths formatting | PASS | `/tmp/minipi-host-adoption-scoped-fmt.log` |
| Workspace formatting | FAIL: also reports unrelated Backend, Pi, Syntax and Text formatting; own facade formatting subsequently corrected | `/tmp/minipi-host-adoption-fmt.log` |
| Active LSP probe, six changed implementation/test paths | Inconclusive: all six timed out, no confirmed clean files | session tool receipt |

The full five-package test command failed in Sessions: **343 passed, 69 failed,
40 ignored**. Cargo stopped there; the remaining packages were then tested
separately. Many failures report `the startup settings reads settled` at
`controller/tests.rs:254` or `the session owns a live generation` at `:306`.
The same symptoms predate this work in B5's retained controller baseline (see
`../../10-04-extract-backend-capabilities/research/b5-warning-cleanup-module-split.md`
and `b5-continued-testing.md`). The historical failure inventory differs;
this is not an exact current-source baseline comparison or a green Sessions
suite. No original failing assertions were weakened.

Source snapshots/hashes and copied raw logs were retained outside the repository
at `/tmp/minipi-host-review-8kh5qbbr`. The initial attempted recovery packet used
the context tool's temporary working directory and was removed by that tool;
it is not usable baseline evidence. No Git writes were performed. No claim of
byte-identical initial index preservation is made.

## Remaining C1 work

- Migrate `SelectedFeatures::dock`, App creation and late discovery, and Terminal
  mounting directly to `DockHost`; bind acquisition factories to the original
  resources and retain original `RestoreRequest` values through completion.
- Route painted close requests to original Session/Terminal owners and resolve
  the exact framework request only after the corresponding owner outcome.
- Preserve terminal settlement guards, Session drafts and selected-group
  behavior in application integration tests. Preflight live insertion targets
  before admitting resources.
- Verify actual Desktop composition. Its bootstrap currently references
  `minipi_workspace_ui::app::open_app`, but Workspace exports no `app`; no real
  Desktop `SelectedBinding` implementation was found during inspection.
  App fixture success does not establish a working native entry point.
- Complete C1 source-bound acceptance before C2. C2 Window, C3 remaining pages
  and original-host retirement, and C4 integrated/native acceptance stay open.
