# Composer and read-only Git — current NSH integration

> 状态：**历史**交接。标题中的 current、旧测试暂停及路径只指交接当时；当前入口见 [current-status.md](../../current-status.md)。

## Delivered scope

Four module-isolated candidates were integrated into the current NSH structure:
Agent/Model/Thinking controls, advertised-agent slash completion, an existing-image
attachment tray, and read-only Git. The same 1,925-file dirty-source snapshot was
used for dispatch; this was not a clean-HEAD restoration. One main integrator
combined 124 inspected hunks in 19 existing production files and copied six
verified-absent new files. The accepted union is **25 production paths**.

Modern remains the highest visual authority. Existing business controllers,
Backend grants, original request handles, identity, permission, persistence and
resource-lifetime contracts remain authoritative. No reference renderer, second
Backend, parser, policy, importer or Git mutation authority was introduced.
Existing native input, observed_context, permission_source, readback/FIFO/Bound,
fonts, reading, file editor, Subagents and one-auxiliary layout owners remain.

### Agent, Model and Thinking

The current controls consume exact advertised actions rather than rebuilding
commands from labels. Agent selection uses the original atomic create-session /
project-default operation and never changes the source session's agent. Result
focus requires the exact original receipt and destination, current Conversation
page, still-valid navigation serial, actual adoption and both IME guards. Focus
queue backpressure preserves the result; navigation away/back cannot reclaim it.

Model/Thinking controls preserve original Pending/Uncertain/no-replay custody.
RuntimeAttached success and unlock use the same full service/session/nonzero
runtime-generation classifier. A legitimate new generation need not equal the
old one; Applied revision zero remains legal. Advertised aria/group/tooltip data
is consumed in order, with selected radio semantics and Thinking descriptions
shown only on hover. Native focus, hover and accessibility remain unverified.

### Advertised-agent slash completion

The existing retained native host now enables completion only for an actionable
current policy. Discovery and versioned catalog retain separate authority: valid
current inventory is usable during original Pending/Refused/Uncertain outcomes,
without hiding that status or replaying the original. Unknown, known-empty,
no-match and stale inventories are not collapsed into one state.

Only advertised agent commands appear. Application slash commands and `@` file
completion are absent. Replacement validates the captured collapsed UTF16 scalar
boundary and source/snapshot, preserves prefix/suffix and computes the real caret.
Up/Down, Escape and explicit Tab/Return acceptance do not Send. Matching native
readback, pinned LocalEdit FIFO, exact EditAck/model and Bound still gate success;
menu acceptance is not proof that an edit applied. IME, pending adoption,
quarantine and unrecognized selectors preserve native fallback.

Selected rows expose selected accessibility state. Public viewport/content/row
references measure the actual row instead of assuming a fixed height; asynchronous
results recheck current source/snapshot/catalog/menu/selected policy before scroll.
Actual key-repeat, painted reveal, IME and accessibility behavior remain open.

### Existing-image tray, not import

The mounted tray consumes original attachment metadata and occurrence IDs. Equal
images remain separate occurrences; each remove action captures exact Proposal,
connection request, session/slot/binding/restoration and occurrence, then rechecks
membership, editability, actual adoption and both IME guards through the existing
worker. Immediate admission errors do not impersonate persistence completion.
Names/MIME/encoded-string byte counts are metadata, not decoded image sizes.

With attachments the composer floor is 114pt (`3×32 + 4×4 + 2×1`); without images
it remains 80pt. Existing 144/184pt caps, bounded menu/tray/controls/status regions,
one native host and original Send/Stop remain. This is a source budget, not native
geometry acceptance. Import/paste/drop/picker, thumbnails and a full viewer are
not delivered; there is no reusable client byte→PromptImage importer policy to
silently substitute. Renderer or transport limits are not an importer contract.

### Read-only Git

`controller/git.rs` retains the acquired RemoteGit on a bounded reader;
`ui/git.rs` renders status/history and immutable commit/file diffs within the
existing single auxiliary pane. Only Observe, CommitChanges and CommitDiff are
admitted. No stage/unstage/commit, checkout, branch/worktree or network action was
added. This UI compilation does not establish real repository/backend outcomes.

History/file row identity uses immutable typed scope and semantic target, not a
per-read generation. At callback activation it revalidates current scope,
repository/commit/file, availability and both IME guards, then captures one
current-generation immutable intent. Queued intents/results retain their original
generation and stale ones are rejected. There is no public physical-press-time
token claim; native event timing remains open.

## Source and production acceptance

| Gate | Independent result |
| --- | --- |
| Selectors R1 | `a6888a8f-4356-4f79-a7c3-e3009cc61d54` — scoped source and standalone production delivery ACCEPT |
| Attachments R1 | `62009c87-dd57-4e9e-bfc6-3e227f0babdf` — source, resource evidence and standalone production delivery ACCEPT |
| Git R1 | `a0f7541c-bc63-4e38-b5a3-0a95b7d15de2` — scoped source and standalone production delivery ACCEPT |
| Completion R2 | `37fa0513-59b9-4e6b-84d6-773d53114214` — explicit source binding and standalone production delivery ACCEPT |
| Combined source | `e1f86b7a-34f7-4e1a-ac10-cc34ce51c4de` — exact 25 paths / 124 hunk lineage SOURCE_ONLY ACCEPT |
| Final current input | `3cc90019-22b1-41ca-8002-eb55a011c738` — Modern-naming source combination and current production delivery ACCEPT |

The accepted pre-naming full 25-path patch is 122,366 bytes, SHA256
`f331b8af19c95a64e6ae9cd8177be0e3a8c97cb0c68f2f495f9f749fec6fa813`.
Concurrent external work then renamed styling APIs. Exact byte comparison proves
eight files changed only RexStyled→ModernStyled, `.rex_`→`.modern_` and the
corresponding explanatory text; the other 17 stayed identical. That adaptation
was explicitly bound, not silently restored or accepted as old bytes. Its patch
SHA256 is `5672ff509bf4a6f4bd31e56c2f510ee2d55ba2f44e313167037f6af5dd71792a`.
The current style trait's corresponding signatures and bodies were reviewed;
external theme values, transport/daemon/storage semantics were not thereby approved.

Final current-input executor `19a44c21-58a9-4451-acbe-78d744c7b3a2` ran once each,
strictly serially, with collected exits and unchanged source/input windows:

```sh
cargo ck -p octarium-client --bin octarium-ui --locked --offline
cargo clippy -p octarium-client --lib --locked --offline -- -D warnings
rustfmt --edition 2024 --check --config skip_children=true <25 owned production paths>
```

All three exited zero. The final review independently checked 25 sources, seven
dependencies, 3,764 captured build-input paths, 4,039 opaque paths and 47 complete
critical input copies. Library Clippy does not cover every bin-private lint path;
the separate binary check validates its compiled signature chain. No new test,
ckt/nextest, all-targets/workspace check or active LSP was used for these gates.
Tests remain **PAUSED**; historical control counts are not current test acceptance.

## Preserved failures and concurrent work

Completion's original R1 menu binding became stale after a single-expression
closure normalization. The difference included brace removal, not just whitespace;
actor/timing remain unknown. The original owner explicitly rebound current bytes,
preserving old manifests/patches and SOURCE_DRIFT_BLOCKED. A later exact format
check failed on two expressions; their bounded normalization, new binding and
successful R2 checks did not relabel the old failure as success.

Unexpected all-target Cargo processes blocked main validation. Exact PID/birth /
argv/cwd/PPID and lock evidence was preserved; the user separately authorized
bounded SIGTERM of the identified two analyzers and eleven checks. Original PIDs
were confirmed exited/absent; no blanket process kill, shared-cache cleanup or
lock-file deletion accompanied that later grant. Idle analyzers alone were not
treated as lock contention. Automatic test advisories did not grant test work.

An initial packaging assertion failed because the index changed between preflight
and source freeze; exact diagnosis retained that failure and proved the check
windows/source copies were stable. Later index changes were preserved, not
repaired. Existing staged work is substantial: no empty-index or globally
unchanged-index claim is made, and no stage/commit/push was performed.

The earlier validated client manifest `6015…` bytes could not be recovered from
known captures; no exact old-version semantic equivalence was fabricated. Current
manifest `468bc4bb743d665413a3ae7be655734e09bc515db56bda6081427b6c69ec0ae4`
was captured in full and independently checked. Parsed TOML equality to the
original dispatch manifest is narrower than equality to the missing old version.
The new current-input checks close the current gate on their own; old windows,
missing-byte qualification and failed/skipped/timeout receipts remain historical.

## Durable evidence and remaining gates

Archive destination under the repository's Git common directory:

`octarium-cleanup-archives/nsh-composer-git-current-20261110-214418/`

The archive contains complete non-generated four-lane source, baseline, original
and rejected versions, R1/rebind/R2 repairs, source copies, patches, process/
resource records, all validation receipts/logs, final current inputs and review
reports. Entry and payload SHA256 verification must complete before removing only
the four completed worktrees and temporary wave root. `archive-verification.json`
and `cleanup-receipt.json` are the authority for actual archive/cleanup status;
this location is not by itself proof of successful deletion. Main/external source,
index/staged work and incomplete Terminal candidates must remain untouched.

Native OS/IME/focus/selection/AX/painted scrolling, actual fonts, short-window
geometry, real provider/Backend/Git outcomes and persistence remain **OPEN**.
Terminal remains unmounted; its partial candidate is retained. Attachment import,
application slash/`@` completion, remaining lifecycle/settings/Dock/restore,
full canonical child history, reading-anchor restoration, configured syntax,
Cmd-S, image/watch and close-durability work are not completed by this wave.
Source acceptance, production compilation, tests, native acceptance and backend
outcomes remain separate gates; this is not full parity or release approval.
