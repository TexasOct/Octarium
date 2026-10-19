# Public Panel/Dock core: Material assembly and owner callbacks

Status: implemented and locally verified, ready for fresh independent core
review. This is not C1 acceptance: Session/Terminal have not directly adopted the
framework, the original Workspace engine still serves unmigrated callers, and
Window/native Desktop/C2–C4 acceptance remains open. D4 remains authoritative;
no waiting-page host/registry/close compatibility facade was added.

## Implemented scope

- Ordinary `DockHost::new` owns Material `DockArea` construction and uses shared
  dock-state versioning; `from_area` remains the explicit advanced seam.
- Substantive `dock/skin.rs` supplies Material tab/content/split/drop/zoom
  assembly. `DockActions` injects optional primary/menu callbacks and localized
  labels. The owner receives the original tab-group `NodeId`; framework has no
  concrete Session/Terminal creation intent or feature/App dependency.
- `has_target` is a UI liveness preflight before the caller's resource admission.
  `open_at` inserts a genuinely new page into that original live group. Duplicate
  opens select the retained original location. Foreign/retired targets refuse
  insertion without changing registry/layout. Actual saved-slot adoption retains
  its existing position. New insertions select/focus their retained content.
- Title close and Material menu close share exact private `CloseControl` values
  and the original opaque request protocol. Stock Kit unconditional close stays
  disabled by the private presented panel's `closable(false)` contract.
- Underlying panel and optional presentation lifecycle callbacks use the actual
  Window effect boundary, after Area mutation leases. A small last-active signal
  guard sends final inactive on last-tab removal and avoids duplicate inactive
  notification. It does not own feature jobs, canonical state or cleanup.
- Shared neutral payload validation precedes injected codecs even when a caller
  supplies a lax leaf validator. Future `id` limits remain enforced, while valid
  legacy File identities longer than 512 bytes still round-trip.
- `docs/adding-a-page.md` is included in crate Rustdoc. Its compiled example uses
  an interactive retained `Render + Focusable` counter, scoped registration,
  optional restore factory and original-owner clean view-only close policy.
- `tests/architecture.rs` guards direct production declarations; the separate
  Cargo metadata receipt checks resolved direct names and the actual lock.
  Final retired-owner/headless/integrated architecture checks remain later gates.

## Meaningful public proofs

`material_actions_and_lifecycle_call_original_owner_outside_leases` mounts the
normal Material host with an ordinary page, clicks the injected primary action
and real popup menu item, refreshes localized labels, cancels close via the menu,
then accepts through the painted title close button. The owner immediately
resolves both original requests through its own entity. Title/active/removal
callbacks also read/update that same entity; final inactive and one removal are
observed. The tested page implements no Kit Panel/EventEmitter subclass.

`targeted_open_uses_original_group_and_refuses_foreign_or_retired_targets`
constructs two actual groups, inserts/focuses a new page in the requested second
group, preserves duplicate location, and rejects another host's or a rebuilt
group's retired target with unchanged layout/map.

The existing exact unknown-peer, stale/remount/dropped-host close, registered
factory, original-request completion, measured geometry, canonical validation,
resource-result retention and original snapshot assertions remain passing.

## Verification and preserved failures

Logs: `/tmp/minipi-core-main-material-logs/`. Final owned-file formatting,
combined framework/Workspace all-target check, strict all-target/all-feature
Clippy and combined tests all exit 0. Tests: **39** total (**26 framework + 13
original Workspace**); separate Rustdoc compilation: **1** passed. Commands use
locked/offline Cargo and serial `-j1`; no broader C1 consumer result is claimed.

Cargo metadata exits 0 and resolves exactly GPUI Kit, shared UI, neutral domain
and serde_json as production dependencies. Backend test support is dev-only.
The production Kit requirement is inherited `^0.7.0`; the unchanged lock contains
Kit **0.7.0**. An initial evidence-helper assertion incorrectly required an exact
manifest range. `metadata-proof-02.json` corrects that assertion using the actual
lock; no manifest/package was changed to satisfy the helper.

Active LSP coverage is 11 affected Rust paths. Initial import-order probing
reported one missing new `dock/skin.rs` module on `dock.rs`, while the skin itself
was clean and compiler gates passed. Explicitly probing skin before dock then
reported clean=2. The other 9 unique paths remain clean from the initial probe;
latest per-path coverage is clean for all 11. No source change hid that finding.

Original failed receipts remain: initial skin constructor mutability mismatch;
last-tab missing inactive assertion; test-only incorrect Placement import; and
the first split fixture's duplicate panel key. The fixture was corrected to use
Kit's move-to-split operation rather than inserting the same registered panel
twice; full duplicate validation and original assertions were not weakened.

Frozen source/logs/index/patch:
`/var/folders/z1/x_q902n155vc8_nypm6nw_sc0000gn/T/minipi-ui-host-c1-0ppnwvef/core-main-57kv26sy/material-main-verified-02/`.
The initial `material-main-verified/` freeze attempt is retained as incomplete.
It found 26 incoming staged-path changes versus the prior sealed index (18 new
entries). Attribution is unknown; the main session ran no staging/reset command.
The changed staged content matches current worktree bytes for 25 paths; the
parent implementation plan additionally has its two later test-tree lines.
No incoming index entry was undone. New logical index/staged-patch hashes are
`59c4bd9b5f8f0723648ca7893df8af278eb4dc269b646522ff19cc861a8fe73a` /
`2c10cf34dd37422eefc022343f78b139306197873b37aae255c4bb2f98fd8ea1`.
The original index/patch and incoming snapshots are retained separately. This
receipt does not claim that the index was unchanged since the prior slice.
Parent source/Cargo ownership remains exclusive. No source writer is delegated;
fresh checking is read-only against this frozen core before direct consumers.
