# Files / Git GUI adaptation — first slice

Status: first slice migrated into the current `main` working tree from
`feat/git-files-ui` (`/Users/texas/Workspace/octarium-ui-git-files-ui`, based on
`4dea515`). The source worktree is retained; remaining workflows are listed below.

## Layout

Current user correction supersedes the first layout: the right-hand top band is
Files / Git / Subagents. Its position, control tier, icon family, sizing and gaps
match current main. The original Files tree has no All/Changes selector, Git
footer or appended status columns/counts; file and ancestor-folder names gain
classic green (added/untracked/copied), yellow (modified/renamed/type changed), or
red (deleted/conflict) status colors. Each folder counts all unique descendant
files by their effective operation (worktree first, otherwise index), independent
of disclosure. The most frequent operation supplies its color; ties prefer red,
then yellow, then green. Conflict paths count as unmerged rather than overriding
a larger majority. File-type artwork is unchanged. Tooltips/accessibility retain
state identity, including folder changed-file counts, so color is not the only signal. Deleted paths remain in Git's status
list rather than fabricated in Files.

Git is a retained sibling view, with Status / Log / Branches modes. Status is the
virtualized Files-style tree, grouped by conflicts/unstaged/staged, with retained
directory disclosure, original file icons, colored filenames and per-file actions.
Directory rows only disclose; they never gain file-open or index-write authority.
Log is a real, bounded local read of the latest 100 commits reachable from the
captured HEAD;
no sample data or implicit fetch. Branches displays current/local/remote-tracking
refs. The fixed Commit entry is in Git only, explicitly disabled because no
Commit backend operation exists. It never reports synthetic success.

The subsequent Quiet refinement removes the redundant Git title. Status, Log,
Branches and Refresh share one top command row; context sits directly beneath.
History uses a compact count summary, primary subject, separate short-OID/author
metadata and the actual committer timestamp explicitly formatted in UTC. Full
subjects/authors/refs remain available through accessible labels and tooltips;
Copy writes the full OID/ref, never the shortened display. Branches sort local
before remote with the current local branch first. Local/remote-tracking metadata
shares the branch-name row rather than occupying a separate heading row; current
HEAD, short OID and upstream stay on the compact secondary row. Stable row IDs and
retained scroll handles survive mode changes. No synthetic graph/author avatars,
commit statistics or new backend operations are introduced by this styling pass.

A host-supplied retained context view sits beside the project/workspace title,
showing the real branch and main/linked-worktree short name. Detached and unborn
states retain explicit copy. Its popup exposes current path, branch refs,
worktree paths and remote names. Its neutral open trigger, compact section
headers, current-first short refs, worktree name/path hierarchy, full-ref/path
Copy and fixed refresh footer share standard controls and semantic tokens.
Long identities remain available in tooltips; unsupported non-UTF-8 path Copy
is disabled rather than using a lossy command value. More than 20 branches is
explicitly disclosed with the full-list destination. URLs remain hidden.
It is informational in this slice; no branch switching or worktree management
is disguised as navigation.

## Commit inspection

Log's “View commit changes…” opens a readonly page in the current workspace Dock
by default. The same full commit OID in the same Dock scope reuses its retained
page; at most eight commit pages per workspace host are admitted. A secondary
“Open in new window…” action preserves standalone inspection, with same-commit
reuse and at most four native windows per Git pane. Neither creates another
AppView or workspace.

The left tree groups the full commit's changed files by their actual repository
hierarchy (including file→directory collisions), using the original Files Atom
Material filename/folder icon resolver. Its half-rem ancestor indentation,
compact row typography and status lane match the Git drawer. The right pane
defaults to aligned Before/After source sides with original line numbers,
added/deleted backgrounds, blank alignment cells and one shared vertical viewport.
Two retained `ui-syntax` owners parse the complete original sources using the
published app registry and independent old/new filenames (including renames).
Visible rows project foreground-only syntax ranges without replacing diff
backgrounds; theme refresh recolors scopes without parsing. Selection and accepted
close release those owners. Horizontal wheel/buttons
move both sides together while line-number gutters remain fixed. Before/After
Copy writes the original source, never placeholders; original patch Copy and an
optional syntax-enhanced unified view remain available. Root/parent/first-parent
merge semantics and mode/object metadata stay explicit. File rows support pointer
selection and keyboard confirmation.

Separate typed manifest/patch jobs never trigger a normal Git observation. They
carry the captured service/workspace/repository, complete OID/parents and exact
manifest-file identity. Rapid selection cancels the old patch and keeps one
latest queued selection until original physical return; late results cannot
replace another file. Closing cancels pending reads and settles only the original
page/window request, not the main workspace or agents. Busy is an explicit read
error with Retry, not an automatic mutation retry. Each inspection retains only
the selected file's bounded source sides, raw patch and aligned projection.
Alignment and text-width preparation run off the foreground; Backend byte/file/
depth limits and the 100,000-row alignment limit bound retained tree/text memory.

Binary, oversized, unsupported encoding, submodule and metadata-only changes
remain selectable with explicit explanations. Commit additions/deletions use
null-file patch semantics and text/execute/symlink modes are preserved. Working
files, unsaved drafts, index and refs are never modified by these queries.

## Implemented boundaries

- `ui-files/src/git.rs` owns the optional retained inspector, request generation,
  exact WorkspaceKey/root binding, observation service/revision adoption, error
  and selection projection. `git/host.rs` supplies captured page registration and
  its identity-only codec; App owns scoped Dock placement, reuse and accepted
  original close routing. Saved commit identities restore as unavailable
  placeholders: a saved OID never reconstructs repository authority or restarts
  a Git read.
- `ui-files/src/git/port.rs` is the narrow injected blocking-job boundary;
  construction/cancellation are memory-only. `into_future` runs on the background
  executor and supports controlled completion without blocking a test executor.
- Desktop's `files/git.rs` lazily constructs the real GitController inside
  the job. Files/UI never depend on concrete Backend in production.
- At most one job is admitted per inspector. Refresh requests coalesce. Cancelling
  a read retains its completion owner until physical return, discards that
  result, then runs a fresh coalesced read on reactivation. No automatic mutation
  retry or rollback. Original write receipt and follow-up read remain distinct.
- Reads refresh on selection, Git becoming visible, explicit refresh and
  observed Saving→Clean editor transitions. There is no periodic Git watcher or
  focus-resume integration yet. Hidden/inactive resources do not start new work.
- Write handlers revalidate the current row and owner, refuse conflict/submodule/
  cross-scope mutations, and conservatively block writes while any workspace
  editor has unsaved work (including canonical/symlink aliases). No silent save
  or discard. Workspace capture/release refuses while a Git write is completing.
- Navigation and file-open authority still come from Files' canonical resolver.
  Display labels can be lossy/escaped; mutations retain original GitPath bytes.
  Unsupported editor filenames are not converted into fabricated file identities.
- Current operations are explicit per-file stage/unstage and file open. Clicking
  a change row selects it; opening is a labeled icon/keyboard confirm command.
- Locale changes update retained views. Remote URLs are not rendered in the title
  popup because they may contain credentials; names only are shown.

The prior bottom-band move was rejected during user observation and is reverted.
Main's top-band alignment and relative insets are restored, including FileText /
Bot icon choices and the same existing GitBranch drawing for the new peer.
Native drag space and resizing stay owned by Shell. Readonly commit Dock pages
do not change editor identity, drafts or original Files file-type artwork. A contrast regression
checks all three filename colors at >=4.5:1 on normal/sidebar/chrome/hover and both
possible Kit selected backgrounds, across all eight light/dark preset pairs.

## Remaining GUI work

1. Bulk selection and staged/unstaged bulk actions; file search in Changes.
2. Native-safe branch switch/create workflows with shared editor/session/terminal
   preflight. Do not assume Git refusal alone protects unsaved UI drafts.
3. Worktree CRUD forms and explicit Open as Workspace through validated project
   registration (different worktree roots are different ProjectIds today).
4. Remote URL inspector with credential masking/copy policy.
5. Persistent section/view preferences and richer automatic refresh invalidation.
6. Real Commit API, submit-message form, HEAD/index revalidation, uncertain-outcome
   handling; working-tree Diff and Graph still require their own Backend capabilities.
7. Native visual review for light/dark, narrow/large text, pointer/keyboard and
   titlebar drag. GPUI TestPlatform tests are not native/compositor acceptance.

## Validation entrypoints

```sh
cargo ck -p octarium-ui-files -p octarium-ui-shell -p octarium-ui-app -p octarium-desktop
cargo ckt -p octarium-ui-files
cargo nextest run -p octarium-ui-files --lib -E 'test(git::)'
cargo nextest run -p octarium-ui-shell --lib
cargo nextest run -p octarium-i18n --lib
cargo nextest run -p octarium-desktop --lib -E 'test(git::tests)'
```

The new controls exercise real pointer-open context, explicit file open,
per-file stage/unstage against a real temporary repository, dirty-write refusal,
foreign/stale observation rejection and held cancellation/reactivation. The
Desktop adapter has a real headless job test retaining write receipt and followup
identity. Existing full-suite failures are not waived by these scoped controls.

## Changes tree and inline branch verification (2026-11-04)

- Files and shared component nextest pass 118/118; UI/dependency architecture
  guards pass 27/27. Tree controls exercise real folder pointer/keyboard
  disclosure, retained selection/collapse, leaf open and per-file stage/unstage.
  Byte-keyed projection covers partial staging, unsupported filenames and
  file→directory collisions without granting directories mutation authority.
- Painted tree geometry covers 180/240/320 widths and 14/18 rem. Deep paths retain
  their full indentation when space permits; narrow panes shrink the indentation
  lane before the filename/status/action lanes. Branch controls cover inline
  metadata and full-ref Copy at 180/240/360 widths, both locales and appearances.
- Workspace all-targets check and all-features strict Clippy pass with
  `--locked --offline`. Changed-package format checks pass. Workspace formatting
  still reports differences in unrelated ACP/session work; those files were not
  reformatted as part of this UI change. Active LSP probes of eight changed Rust
  paths report no diagnostics.
- Full serial workspace tests stop at `octarium-acp`'s `backend_registration`
  integration target (11 passed, 2 failed, 1 ignored):
  `explicit_connection_discovers_settings_without_prompt_and_fences_each_real_mutation`
  reports a `Busy` thinking outcome at `crates/acp/tests/backend_registration.rs:538`;
  `history::first_input_does_not_replay_cached_models_into_session_discovered_settings`
  observes `Some("model-b")` instead of `Some("model-a")` at
  `crates/acp/tests/backend_registration/history.rs:307`. No tests were weakened,
  and no full-workspace pass or native visual acceptance is claimed.

## Main migration verification (2026-11-04)

The uncommitted Git UI work from `feat/git-files-ui` was merged into main's
current working tree without replacing its agent/session work. Desktop Git jobs
now live in `apps/octarium-desktop/src/files/git.rs`, attach through
`windows/native.rs`, and App callbacks use `app/host_files.rs` and
`app/host_close.rs`. Production modules use matching file names. The context
trigger keeps its original colors and Kit behavior through the shared
`octarium_component::controls::context_trigger` recipe; the paired diff listener
uses the current `on_scroll` API.

- Final focused nextest: Files/Shell/i18n/theme/component 172/172, Backend Git
  integration 31/31, App Git Dock bridge 1/1, Desktop Git jobs 1/1 and architecture
  guards 24/24 pass (229 checks in total). The final runs include the shared
  context-trigger extraction.
- Workspace format, all-targets check and all-features strict Clippy pass with
  `--locked --offline` for Cargo compilation. Dependencies still report the
  `block v0.1.6` / `nix v0.28.0` future-compatibility notices.
- Full serial workspace tests pass Backend 981/981 and Git integration 31/31,
  then stop at Desktop lib: 27 passed / 1 failed,
  `navigator_native_rename_preserves_new_session_tabs_before_and_after_snapshot_flush`
  (`apps/octarium-desktop/src/app/startup/navigation/tests.rs:114`). The failing
  assertion expects a newly captured session not to appear in the registry.
- Separate full App nextest: 121 passed / 1 failed,
  `production_agent_keys_keep_provider_run_node_namespaces_and_reject_foreign_owner`
  (`crates/ui-app/src/app/tests/selected_controls.rs:3091`), which expects
  `features.open_agent(&id, &foreign, window, cx).is_err()`.
- Both non-Git failures are recorded in
  [the existing ACP verification notes](../11-02-acp-composer-readiness/verification.md).
  Static call-path inspection finds no new Git operation on either failing
  path; a migration-before baseline was not run. No whole-workspace pass or
  native visual acceptance is claimed, and no test or architecture rule was
  weakened to hide a failure.

## Historical source-branch verification

The receipts below predate this main migration; they do not describe the current
working tree's test results.

- Dock/side-by-side and context refinement: focused serial tests Files 90/90,
  i18n 21/21 and App Dock bridge 1/1. They cover default/no-native-window open,
  retained tab reuse, accepted-close cancellation, optional native-window reuse,
  actual paired-row bounds and original source/patch Copy. Context controls cover
  current-first ordering, path/ref Copy, Escape, 480/720 widths, 14/18 rem,
  light/dark and en-US/zh-CN. Workspace fmt/check/strict Clippy pass. Backend Git
  integration remains 31/31. Full workspace tests again stop at the existing
  Desktop native-navigation failure after Backend 876/876, Git 31/31 and the
  following 24/24 target; separate App suite has three non-Git control failures.
  No whole-workspace pass is claimed. Release was rebuilt and the original
  isolated private store relaunched; popup/Diff native pixel acceptance remains
  separate from in-process geometry/interaction evidence.
- Workspace fmt/check/strict Clippy completed with exit 0. Dependencies retain
  the `block v0.1.6` / `nix v0.28.0` future-compatibility notices.
- Commit-window serial nextest: Files 87/87, Backend Git integration 31/31,
  i18n 21/21. New controls open the real secondary WindowHost through a painted
  log command, load nested committed files from Git, switch tree items, copy
  original patch source and close only the child window. A gated read proves
  cancellation/latest-file adoption waits for original completion. File→directory
  collisions, first-parent merges, root commits, binaries/limits, executable and
  symlink patch modes have explicit regression assertions. Workspace check,
  strict Clippy and fmt pass. Full workspace tests pass Backend 876/876, Git
  integration 31/31 and the following 24/24 target, then stop at the existing
  Desktop native navigation test (26/1); no whole-workspace pass is claimed.
- Earlier Quiet-refinement serial nextest: Files 85/85 (including ten Git controls),
  Shell 20/20, theme 17/17 (including filename contrast on all presets/surfaces),
  i18n 21/21, Backend Git integration 27/27, parser controls 2/2, focused App
  real Dock/top-band zoom alignment 1/1. The earlier Desktop Git job control 1/1
  remains a separate first-slice receipt. New presentation controls exercise all
  four commands sharing the top row, no redundant title row, full-ID/ref Copy,
  timestamp accuracy and contained metadata at 180/240 widths and larger text in
  both locales/appearances. A first failing long-subject test exposed natural-
  width virtual rows clipping Copy; explicit full-width/minimum constraints fix
  it without dropping the long text or click assertions.
- Files' initial full run failed its existing file-close control: the test
  clicked a hidden close button without first hovering the title. Restoring
  that real pointer path preserves both duplicate clicks and every original
  state/disk assertion; the final whole Files run passes. The earlier timeout
  in the new held-job control came from blocking the deterministic executor;
  it now uses an injected completion future and passes without blocking.
- Historical first-slice top→bottom tests passed but that design was subsequently
  rejected; they are not acceptance evidence for the corrected layout. The current
  top-band and three-peer tests must pass after restoring main's relationships.
- Prior full workspace run stopped at Backend host validation (874/1); retain it
  as historical failure, not the latest verdict. The corrected-layout full run
  passes Backend 876/876, Git integration 27/27 and the following Backend target
  24/24, then initially stopped at Desktop lib (26/1). The latest styling run
  again passes those Backend suites and stops at Desktop lib (25/2) in existing
  native navigation/owner diagnostic controls. Both failed receipts remain; it
  is still not a whole-workspace pass. Backend now includes the bounded
  machine-readable local-log addition.
- Full App tests after the layout update: 114 passed / 3 failed (`legacy_children_open_real_host_streams_and_keep_same_name_siblings`,
  `retirement_direct_pending_accepted_keeps_new_instance_after_late_receipt`,
  `retirement_direct_pending_cancelled_retries_exact_owner`).
- Full Desktop lib: 26 passed / 1 failed in the existing native navigation menu
  control; new Git job passes. Architecture target: 18 passed / 3 failed in
  existing composer constructor/codec/include guards, outside this branch's
  modified files. No ignored tests or weakened architecture rules were added.
- At the user's request, a native isolated Release instance was built and opened,
  then updated after the layout correction. HOME, Pi/session/UI/cache/log roots
  and demo Git repository are independent. A private copy of main's untracked
  Atom icon theme supplies identical file artwork; the old fallback console
  message predates the updated process. No screenshot/OS accessibility acceptance
  is claimed. Remaining workflows above are still incomplete.
