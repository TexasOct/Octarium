# Six current NSH surface modules — bounded production integration

> 状态：**历史**交接。标题中的 current、旧测试暂停及路径只指交接当时；当前入口见 [current-status.md](../../current-status.md)。

## Authority and final scope

The user requested module-isolated concurrent surface completion in the current
NSH structure. Modern preview remains the highest visual authority; existing
identity, permission, original-request, resource and persistence contracts remain
behavioral authority. **Test work is paused.** No tests or test compatibility
repairs are part of this delivery, and no native/application/provider/daemon/
user-store acceptance run was performed.

Six owners used the same exact 1,901-file dirty-source baseline, not a clean HEAD
reconstruction. Initial Reading, Composer-controls and Subagents executors hit
the 30-minute orchestration limit after implementing their candidates. Each
failed process was observed terminal, its partial source/logs were preserved, and
one native same-owner recovery finished evidence/report packaging without source
changes. Those execution recoveries were not application success or source
acceptance. Four source reviews then required bounded repairs; the original
owners repaired them before fresh independent reviews.

Final accepted union: **24 production paths**. Settings' three files were already
integrated; the remaining 21 were applied with inspected existing-file hunks and
six exact new-file copies. All 24 matched accepted standalone source before the
only final adaptation: atomically removing the temporary App Layout clone/alias
and switching the Subagents wrapper directly to `layout.subagents_visible`.
Final 22 files retain accepted bytes; two match that exact adaptation. No shared
App/state/Connection/editor file was restored wholesale, and no old reference
renderer or duplicate business owner was introduced.

## What is actually connected

### Sessions and responsive layout

`ui/sessions/list.rs` now uses keyed reactive session rows rather than an initial
vector snapshot. Row identity includes full SessionKey, connection request,
service and opening incarnation; activation revalidates current workspace/source
presence and both composition guards before the existing selection entrance.
Labels, runtime status and selection respond to current facts.

`ui/shell/layout.rs` owns one retained auxiliary presentation choice. Compact and
Medium show one principal destination, with explicit Files/Subagents/Back access.
Expanded/Wide budget one principal and at most one optional auxiliary. Both
session and file composition keep their original editor visible; resize changes
presentation, not page/resource/focus ownership or native mount identity. The App
retains one call to each original pane. Actual narrow/short geometry, keyboard,
focus and native IME timing remain unverified.

### Reading

`ui/sessions/conversation.rs` and `message.rs` render live original RowId/SectionKey
rows, sections and nested children. Original Presentation/ActivityGroups still
own matching, grouping and order. Disclosure is source-owned and independent for
parent/child; the native composer remains outside transcript source replacement,
with its original raw Ui font argument.

Markdown fragments consume the supplied context. Images use the existing
PreparedImage/ImageRequest admission path, not a new decoder or arbitrary file/
URL reader. Follow-near-end, user pause and explicit Latest use public scroll
intent and current full-source checks. There is **no pixel-offset restoration**
or claim of anchor-, resize-, prepend- or font-stable reading restoration.

Source Copy has a separate `(SectionKey, raw source value)` action lifetime.
The callback captures immutable original bytes, revalidates current key/value,
and cannot borrow a newer streaming value. Equal raw reconstruction is
continuity, not Arc identity. Public clipboard APIs only schedule a void write;
feedback therefore says **unconfirmed**, never Copied or a success check.
Newly reachable rich reading and file preview paths do not install the built-in
void-write success animation. Actual clipboard receipt/error and native image/
scroll/accessibility behavior remain open.

### Composer permissions and status

`composer/{controls,permissions,queue}.rs` mount a bounded sibling shelf around
the retained native input; original proposal/font/event/Send/Stop blocks remain.
Permission controls use exact advertised options and explicit Cancel/Select with
no default approval or Enter override. Clicks revalidate current enabled request,
full target/source/request/service/generation/incarnation and both IME guards.

The read-only `ViewState::permission_source` requires actual native adoption and
Binding readiness. Immutable Proposal now includes optional observed row context
(generation/opening incarnation), distinct from Source/draft identity. Epoch-only
changes request a real fresh adoption through the existing host/readback chain;
no epoch check was removed and no adopted row is synthesized. Source, Bound
payload, edit FIFO, revocation and quarantine remain original owners.

One retained ordered submission sequence tracks local admission processing.
`Model.permission_submission` is **not approval or a backend result**. A covering
watermark plus current authoritative source may retire a local processing gate
even after the old target disappears; original Permissions retains original
receipts and unknown/no-replay custody. Immediate errors stay with their original
target/request/submission, not a new request or global-error inference. Recovery,
timeout and Stop presentation is status-only; no new queue mutation is provided.

### Subagents

`controller/session/child_inspection.rs` and `ui/subagents/details.rs` add explicit
Inspect/Refresh and bounded Task/Transcript/Output/Raw evidence to the shared
inventory. They use the existing Backend inspection factory and exact RuntimeLease,
retain the original handle off-session and tick it without requiring new events.
Reply matching uses original request ID plus complete target/epoch and current
service/runtime/opening/local-generation scope. Dispatch receipt is not history.

Pre-admission Busy may allow a later explicit attempt; poll Busy observes the
same handle; terminal Busy retains original blocked custody and grants no new
Refresh. The bounded-only consumer reads shared `cache.live`, so canonical
hydration cannot silently suppress readable messages without an actual canonical
renderer. Child-history error and typed loss counters are shown independently
from execution/inspection/field failures. Generation-scoped worker/UI feedback
prevents a stale duplicate refusal from hiding a newer original's status.

Saved task/output are retained evidence, not command grants. The current pane
is **not a full canonical child-conversation renderer**, and grants no steering,
start/stop, keepalive or runtime attachment. Request capacity and no-reply
custody remain bounded limitations, not an unlimited Refresh promise.

### File editor

`ui/editor.rs` adds Modern tabs/toolbars/status and retained Plain/Markdown/Code
read-only preview via `ui/editor/preview.rs`. All preview modes consume the same
local pending text as the original editor; there is no second editable buffer,
new disk read, URL authorization or draft store. The original input stays mounted,
composition prevents hiding it, and pending/EditAck/dispatch/save/conflict/
recreate/close ownership and independent File font inheritance remain intact.

Public code-document adapters do not install copy/check actions; safe Plain/ANSI
and inactive Markdown link behavior remains. Cmd-S, configured syntax resources/
highlighting, image/watch features and complete Editor/native parity are not
claimed. Input selection, undo, focus and scroll preservation still need native
acceptance despite retained source structure.

### Settings

Current font controls cover Unified, Ui, File and Terminal requested preferences,
per-target Apply/inherit/reset and fonts-only Reset. Existing neutral SettingsState
validation, optional-name inheritance, early explicit clear/reset merging and
same SaveFonts writer/coordinator remain authoritative. Invalid families do not
change preferences/submission or schedule writes; appearance/font durability
correlation remains independent.

Current Ui/File/native-composer accessors retain their actual reactive fan-out.
Terminal is explicitly not mounted and has no live-font acceptance. Font names
are user-entered, not an invented installed inventory; requested and effective
fallback copy does not prove the actual rendered face. Unsupported locale,
syntax/preset/material categories were not presented as working features.

## Source reviews and production checks

| Scope | Independent source ACCEPT |
| --- | --- |
| Sessions/Layout | `1637c871-b887-430f-be45-b529a49a8195` — isolated source, final visibility handoff required |
| Settings | `9a567160-fbea-4e43-997c-5ecb5925f839` |
| Reading R1 | `8e1e8d68-d086-4e6f-8d7f-7040761dd0c9` |
| File Editor R1 | `49a06f5a-8fb6-4f3c-b41e-9969336c85e6` |
| Composer-controls R1 | `d231c759-87d2-4458-bec7-975fe50389b0` |
| Subagents R1 | `7e06f6db-bc0e-4ee1-9cf9-7ecefb43422a` |
| Final combined source | `8152befe-9cef-44a4-9568-c6a629d4406d` — exact final24 plus two approved adaptation hunks |

The combined reviewer matched all current/candidate/accepted/final copies, four
patches and 325 evidence payloads. The parent subsequently verified final24
unchanged and passed only these current production checks:

```sh
cargo ck -p octarium-client --bin octarium-ui --locked --offline
cargo clippy -p octarium-client --lib --locked --offline -- -D warnings
rustfmt --edition 2024 --config skip_children=true --check <24 owned files>
```

Thirteen sampled changed production paths had clean active LSP probes. This is
not full-workspace or test-target diagnostic coverage. Library Clippy does not
prove every bin-private UI lint path; binary ck separately validates its compiled
signature chain. The known unused workspace dependency manifest warning remains.
No test/ckt/nextest/all-targets/all-features/workspace command was run. Automatic
advisories from older, superseded test runs were not treated as new user requests.

## Concurrent work and durable cleanup

Root manifest/lock, QUIC/local/transport and IPC work changed independently during
Settings and combined integration. Those bytes were preserved and classified,
not reverted, fixed or source-approved by this UI batch. Parent closure found
further path/bootstrap/schema-import changes outside the 24-file scope; storage
root continuity, socket/token agreement and schema compatibility are external
semantic gates, not approved by compiling this UI. Current production dependency
inputs were recaptured and the same authorized binary ck/library Clippy repeated;
both passed with zero input drift in either window and final24 unchanged. The
original Settings BLOCKED all-tree-fence receipt remains as history, alongside
later scoped qualification. A clean or globally unchanged workspace is not claimed.

The final read-only dependency scout reported accidentally seeing inline test
content while reading bounded production files. That was a constraint deviation,
not authorized test analysis or evidence; it was not used to diagnose, modify,
execute or repair tests. No test run or test acceptance is claimed. This caveat
supersedes any blanket statement that no test content was ever encountered.

Complete candidate sources, baseline, partial timeout captures, original REWORK
reports, fixes, all production logs and exact final inputs are archived under
the repository's Git common directory:

`octarium-cleanup-archives/nsh-surfaces-modules-20261110-164547/`

Payload/entry SHA-256 manifests and `cleanup-receipt.json` record verification
before removing the six completed module worktrees and wave temporary directory.
The incomplete terminal worktree remains retained. Cleanup must not revert
concurrent source/index changes. No stage/reset/stash/index repair, commit or push
was performed. Source acceptance and compilation do not establish real permission/
inspection outcomes, persistence barriers, native OS behavior or full product
readiness; these gates stay open while testing/native work is paused.
