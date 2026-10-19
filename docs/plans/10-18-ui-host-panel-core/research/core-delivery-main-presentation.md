# Main delivery: standard page and mounted close lifecycle

Implemented and verified the bounded presentation/close slice. Full core and C1
remain open for registered factory completion, injected Material actions and
fresh independent review before direct consumer migration. The main session
continues as sole framework source/Cargo owner; no native writer is active.

## Implemented public path

- `PanelRegistration::new` accepts an existing Render/Focusable entity, scoped
  key, persisted identity leaf and `PanelPresentation`. Pages do not need Kit
  Panel/EventEmitter/PanelHandle implementations. Focus is read from the original
  entity dynamically; no draft or feature state is copied.
- Private `panel/handle.rs` adapts Kit behavior and presentation. Retained labels,
  title callbacks and activation/removal hooks live in `panel/presentation.rs`.
  Labels refresh without changing the registered wrapper or content entity.
- Actual mounted close buttons and direct requests share one `CloseProtocol`.
  Original opaque requests expose optional concrete key, unavailable status and
  captured leaf. Unknown equal-JSON slots carry distinct exact-view targets.
- Pending/cancel/refuse/accept, duplicate suppression, host/request/view fences,
  live removal and remount operate through the same registry/area. Accepted
  closure removes the actual mounted target. Pending correlations are pruned
  after removal/layout replacement. A dropped host cannot survive through a
  rendered button callback: that callback holds a weak protocol reference.
- Registry live preflight now reports whether a saved slot actually matched.
  New pages are registered without replacing peers' tab groups when there is no
  slot to replace. This fixes a real activation failure exposed by the painted
  test; late matching-slot replacement retains its existing atomic/live behavior.

## Tests and actual gates

Added four public Rust virtual-window tests in `tests/presentation_lifecycle.rs`:

1. A fixture implementing only Render/Focusable edits its draft through a real
   button; selection preserves draft/focus and true/false activation edges.
   Actual close clicks prove pending suppression, cancel, refusal, retry,
   refreshed labels and accepted mounted disappearance.
2. Remount preserves the original view/draft, routes a changed focus handle,
   rejects a caller replacement and stale old requests, and rejects another
   host even when its logical scope/key are deliberately equal. Reopening a
   closed key does not revive an accepted request.
3. Two equal unknown leaves stay distinct after movement/rebuild; actual close
   removes just the requested instance and preserves its peer/raw JSON. A known
   missing kind has its concrete key and explicit unavailable status.
4. Pointer events against an original painted button after dropping its host do
   not emit a request; the next frame removes the control. This uses public GPUI
   events because TestWindowExt::click repaints before looking up its target.

Final commands (all exit 0), with locked/offline serial Cargo:

```sh
cargo check -p minipi-ui-framework -p minipi-workspace-ui --all-targets --locked --offline -j1
cargo clippy -p minipi-ui-framework -p minipi-workspace-ui --all-targets --all-features --locked --offline -j1 -- -D warnings
cargo test -p minipi-ui-framework -p minipi-workspace-ui --all-targets --locked --offline -j1 -- --test-threads=1
```

Owned-file read-only formatting check also exited 0 using
`rustfmt --edition 2024 --config skip_children=true --check` on close, dock,
panel, both panel helpers, lib, registry, dock/restore and presentation test.
Tests: framework 9 unit + 1 original lifecycle + 4 painted lifecycle + 3 public
registration, and original Workspace 13 = **30 passed**. The original assertions
and 8 snapshot tests remain. Workspace tests still cover unmigrated original
hosting, not new production adoption. No unchanged baseline preparation ran.

The parent actively probed these nine changed paths with LSP: clean=9 and all
other outcomes/findings=0. This predates only test-fixture event corrections;
final CLI tests/Clippy/check cover those corrections. All original failed command
receipts remain: unsupported Button::test_support, the activation regression,
and the post-drop test lookup that repainted before clicking. Assertions were
preserved and the causes corrected; no failure receipt was rewritten.

## Preservation

Frozen source archive/hashes/modes, all command logs/exits and current index
entries/staged patch are at:
`/var/folders/z1/x_q902n155vc8_nypm6nw_sc0000gn/T/minipi-ui-host-c1-0ppnwvef/core-main-57kv26sy/presentation-main-verified`.
Original inputs/native report/run were preserved separately in
`presentation-main-input`. The accepted lock, staged patch and logical index
entries remain `40d8ac6f...`, `1db406ab...`, `7b31d364...` respectively, with
complete hashes in each manifest. Original Workspace registration remains
byte-exact (`7063e844...`). No excluded feature, Workspace source, manifests,
external dependencies or Git staging state were edited in this slice.

D4 remains authoritative: no legacy host API facade was added. These are
virtual-window proofs, not native Window/Desktop acceptance. Continue the
[registered restore contract](./core-restore-contract.md) next.
