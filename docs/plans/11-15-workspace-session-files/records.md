# Planning and execution record

[Plan](README.md) · [Design](design.md) · [Gates](implement.md)

## 2026-11-15 — Planning only

### Confirmed decisions

- User requested file-tree toolbar/context actions, session-tab management and
  workspace naming/state/grouping/host metadata, and asked to start planning.
- Q1 was replaced: project registration creates no workspace; a client draft
  composer selects project and agent, and creates workspace/session only on Send.
- Q2–Q8 were accepted: deterministic first-text naming; errors dominate while
  concurrent work remains visible; exposed Files controls; resource Copy/Paste;
  move-existing-tab Split; shared rename dialog; host metadata preparation only.
- Q9–Q19 were accepted: durable per-window draft; retain partial provisioning;
  capability-qualified Terminal first input; all-member activity; two grouping
  modes; one-shot 32-visible-character base title; file create/open targeting;
  no-overwrite copy; safe-close-before-rename; persistent session names/aliases;
  equivalent non-right-click command paths and single-line Files overflow.

### Investigation performed

Read project/design/UI/workspace/session contracts and owner documentation;
read-only workers traced creation, persistence, session/terminal evidence,
menus, file authority and related active plans. Source, not historical migration
claims, determined the baseline. In particular, Add project currently creates
an empty workspace through the client flow even though daemon registration does
not require one; this linkage must be removed.

Repository inspection found substantial pre-existing tracked/untracked work,
including client NSH, composer, terminal, theme, protocol and active-plan files.
It is not owned by this task. No business source, Cargo manifest, lockfile or
existing runtime behavior was changed by this planning work.

### Artifacts and verification scope

Added this plan directory and one active-plan index entry.

Executed documentation checks:

- Four new Markdown files: 36 local links and 58 referenced source/path entries
  resolve; final newlines, trailing whitespace and control-character checks pass
  (Python check, exit 0).
- Active-plan index: `git diff --check -- docs/plans/README.md` exits 0.
- Scoped status shows the modified plan index and new plan directory. Existing
  unrelated working-tree changes remain outside this delivery.

No Cargo build, unit/integration/provider test or native UI acceptance is claimed:
this delivery is a proposal, not an implemented feature. Every stage G0–G6 is
still open in implement.md.

### Multi-subagent scheduling requested

Added B0–B6 concurrent batches to implement.md and linked the schedule from the
plan entrypoint. The plan separates contract freeze, independent service paths,
feature surfaces, single-writer integration, fresh review/validation and repairs.
It reserves shared schema/facade ownership, limits implementation fanout to three
isolated writers, and requires an authorized reproducible baseline before writable
worktrees because the current checkout contains unrelated changes.

Scheduling-update validation: four Markdown files, 37 local links, one in-plan
fragment link and 58 source/path references pass; final newline, whitespace and
control-character checks pass (Python, exit 0). The active-plan index whitespace
check also exits 0.

No subagent was launched and no business implementation was started by this
scheduling update. Implementation and native acceptance gates remain open.
