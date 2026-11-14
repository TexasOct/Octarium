# Concurrent NSH integration: input, navigation and fonts

> 状态：**历史**交接。标题中的 current、旧测试暂停及路径只指交接当时；当前入口见 [current-status.md](../../current-status.md)。

## Scope and current production owners

Three isolated owners worked from one exact 1,890-file dirty-source snapshot,
not a HEAD-only checkout. The user authorized concurrent nonconflicting work,
with Modern preview as highest visual authority, current structure preserved,
and **all test work paused**. No former reference directory or GPUI renderer
was restored. Neighboring file-editor ownership and external staged work remain.

### Retained session input

`ui/sessions/conversation.rs` now mounts `composer/panel.rs` and one registered
app-local `composer/native/host.rs` NSTextView. Its proposal is a complete immutable
transaction: source session/slot/binding/restoration, connection authority request,
request fields and predecessor snapshot. Actual native readback, not a scheduled
reactive value, produces correlated adoption. Binding validates source, authority,
text, editability and UTF-16 selection before the existing Bound path.

Existing local edit FIFO, original EditAck/Bound admission, frozen explicit Send
and exact Stop lease remain with their original owners. Enter remains newline;
unsafe completion scaffolding is deliberately not enabled. Attachment import and
full composer parity are separate work, not implied by mounting an input.

The first source review required repairs. A stale-rejected revocation now rebuilds
from confirmed adopted custody/latest actual snapshot even when no transaction is
in flight. Post-setter readback mismatch terminally quarantines the mount before
callbacks resume: disable writes, clear pending work, preserve confirmed custody,
refuse further edits/Bound and prevent automatic retry loops. Normal pre-setter
stale rejection remains recoverable and reports old-source edits first. The
Modern input/buttons have bounded measured height, shared reading width and
independently scrolling status with fixed actions outside it. Native notification
ordering, IME, focus and short-window behavior were not executed or accepted.

### Shared navigation

`ui/shell/navigation.rs` and `navigation/binding.rs` directly consume the existing
neutral `NavigationModel`. It owns ordered hydration, disclosure, selected-parent
reveal and pruning; the adapter does not clone that policy or acquire resources.
Current keyed callbacks capture full service/request/target identities, never
labels or virtual positions as authority.

The first candidate incorrectly required workspace observation authority before
first selection. The repair adds only immutable `Model.registry_service` and
`registry_request` facts from actual validated control bootstrap, distinct from
`Model.service` (workspace observation authority). Connect publishes those facts
before initial selection; opening withdraws request admission, successful
acquisition restores validated authority, failure clears it. Old A callbacks
cannot override an already admitted B request. Same-Backend disclosure remains
retained while missing/mixed/ambiguous rows stay visible but nonactionable.
Both file and session IME guards are rechecked before existing selection dispatch.

NSH 0.4 stock Button has no direct expanded prop. The accepted bounded fallback
keeps stock controls, reactive Expand/Collapse labels/glyphs and a nonfocusable
parent state, without duplicate action roles or selected-as-expanded semantics.
Actual OS accessibility announcements are still an open native acceptance gate.

### Unified fonts and appearance preservation

The existing SettingsPanel now includes `settings/fonts.rs`: explicit unified
family entry, Apply, System default, sample and truthful platform-fallback copy.
There is no fabricated installed-font enumeration. Original neutral SettingsState
and FontPreferences validation/late-override merging remain authoritative.

Typed SaveFonts goes through the **same** Preferences worker/store/coordinator's
`schedule_fonts`. Appearance and font submission/revision/pending/error feedback
stay independent; queue admission is not durability, stale success cannot confirm
a newer unsaved choice, failed admitted payloads retry by explicit Flush, refused
current choices resubmit explicitly. Other fonts, syntax and snapshots survive.

App root resolves Ui; the retained file-editor subtree independently resolves
File. The editor's only permitted source change exposes `+ Styled` on its existing
return type; body, arguments, owner and native input remain byte-identical.
The combined integration additionally threads a raw resolved Ui
`Memo<Option<String>>` from the same settings feedback through App/conversation/
panel into the host's existing `fontFamily` string/null prop. No CSS fallback list
parsing, new state authority or source/proposal change is involved. Marked input
defers font replacement through existing pending_family logic. Actual rendered
face, glyph fallback, native redraw and terminal font fan-out are not validated.

## Source acceptance and integration evidence

- Fonts source ACCEPT: `6b1f4cb2-bc8a-464e-b331-279d65f90f49`, seven files.
- Composer R1 source ACCEPT: `92f27250-f3c3-42e4-92ab-01d168025e36`, eight files,
  after two P1 adoption/revocation repairs and bounded Modern layout repair.
- Navigation R1 source ACCEPT: `fc8b5991-a24c-4f38-9aa9-58d012f62e9b`, four files,
  after initial registry authority and queued request fence repairs.
- Combined source ACCEPT: `38510321-0c86-4eb1-8c16-7a0e57d9db62`. It independently
  matched 77 artifacts and 1,894 current files; original dirty baseline to final
  source has exactly nineteen declared production changes.

Accepted standalone bytes were verified before combination. The only subsequent
source adaptations are the four-file raw family presentation seam and explicitly
authorized state.rs indentation; nonwhitespace state bytes were proven equal.
No whole existing editor/model/controller file was restored or overwritten.
Intermediate source/format failures and both original REWORK reports are retained,
not hidden by final success. The review tool-attention notice came from mistaken
manifest/patch-label assumptions in read-only checks, not a source mutation or
runtime/permission failure; corrected checks succeeded without changing inputs.

## Validation boundary

Final actual-main production commands pass:

```sh
cargo ck -p octarium-client --bin octarium-ui --locked --offline
cargo clippy -p octarium-client --lib --locked --offline -- -D warnings
rustfmt --edition 2024 --check --config skip_children=true <owned production files>
```

The unused workspace dependency manifest warning is external and remains. Library
Clippy is not claimed to lint all bin-private UI; binary ck independently covers
its production signature chain. No ckt, test, nextest, all-targets, all-features or
workspace validation was run. Tests, preexisting scaffold compatibility and
runtime/native acceptance remain **UNVERIFIED**, not implicitly green.

An active parent probe confirmed twelve paths clean and reported five native-host
Selection/EventKind type mismatches. Actual host imports refer to its explicit
local protocol types; LSP definition instead resolved unrelated registry core types
while fresh production ck/Clippy passed. These analyzer findings are retained as a
diagnostic discrepancy, not hidden by dummy fields, source-ignore comments or a
claim of complete LSP cleanliness. Full native appearance/IME/focus/selection/AX,
small-window geometry, font face/fallback and real provider/daemon workflows need
separate authorization/evidence. Existing Drop finalization remains best-effort,
not a pre-close persistence barrier.

## Durable archive and cleanup

Evidence and complete source snapshots are archived under the repository's Git
common directory:

`octarium-cleanup-archives/nsh-parallel-current-20261110-140125/`

Its SHA-256 payload/entry manifests and `cleanup-receipt.json` record verification
before removing completed composer/navigation/fonts worktrees and their temporary
wave directory. The incomplete terminal worktree remains retained separately.
External staged work is not claimed absent: Fonts integration observed external
index changes and recorded metadata; the combined run preserved its before/after
index, with 820 external staged paths. No reset/stash/stage/index repair, commit
or push was performed by this integration. Cleanup must never reverse concurrent
user/agent source or index changes.
