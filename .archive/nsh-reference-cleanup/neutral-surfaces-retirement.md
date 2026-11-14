# Retired Files/Subagents recovery snapshot

The old App/session composition and Files/Subagents panel snapshots have been
removed after their behavior was adapted into the current NSH structure. This
record was moved from `apps/octarium-client/reference/nsh-neutral-surfaces/`
to the cleanup archive after that provenance-only directory was retired. It is
not a source restore point or a compiled module. Do not recreate the old flat
App/session tree from this inventory.

## Current owners

- `src/nsh/ui/app.rs` and `ui/sessions/conversation.rs`: current composition and
  reading/composer lifetime.
- `src/nsh/controller/files.rs` and `ui/files/panel.rs`: acquired RemoteFiles,
  shared tree/projection, exact scoped disclosure/refresh and file-open intents.
- `src/nsh/controller/session/subagents.rs`, `child_inspection.rs` and
  `ui/subagents/`: shared inventory, exact Inspect/Refresh and bounded evidence;
  not steering or a full canonical child-conversation renderer.

All paths above are relative to `apps/octarium-client/`. The original
[`neutral-surfaces-manifest.json`](neutral-surfaces-manifest.json) is the
byte-preserved original manifest and an immutable historical path/hash inventory. Its ten Rust paths
are no longer present here; it does not assert that current production files have
those old hashes. Historical control counts are not current test acceptance.

## Verified archive and removal

Before removing the ten obsolete Rust snapshots, all twelve original files
(including this folder's former README and manifest) were archived and verified
by per-entry SHA256 and payload SHA256 under the Git common directory:

`octarium-cleanup-archives/nsh-neutral-reference-retired-20261110-222212/`

`archive-verification.json` and `cleanup-receipt.json` record the exact source
bytes, checksums and removal list. Test copies were handled only as opaque file
bytes, without reading, diagnosing, running or repairing their contents.

The original review provenance and earlier cleanup evidence remain described in
[the Files/Subagents handoff](../../docs/plans/11-06-nsh-ui-migration/history/handoffs/files-subagents-handoff.md).
Current integration scope is in
[the Composer/Git handoff](../../docs/plans/11-06-nsh-ui-migration/history/handoffs/composer-git-current-handoff.md).
Those older archive locations are historical records, not a claim that every old
local artifact is still available. This new snapshot archive was verified before
removal.

Other reference owners remain because Terminal, Dock/restore, lifecycle,
canonical child history and other migration work is incomplete. Tests remain
paused; native UI, real backend outcomes and persistence gates remain open.
