# Borrowed transcript read boundary

TranscriptRead borrows timeline and StreamingMessage from the actual domain
projection and sources/stream/active/retained/completed from existing provenance.
Backend TranscriptRevision and domain TranscriptSnapshot already share
StreamEpoch, CompletionHandoff and BlockIdentity. No new DTO or authority is
needed. Snapshot and legacy constructors must borrow the same field types.

Presentation refreshes and update_read consume this copyable borrowed input.
Existing source matching, sparse indexes, completion handoff, pairing and
incremental cache behavior remain unchanged. Original tests retain a test-only
legacy wrapper. Exactly two production callers move to the resource reader.

Public Backend tests use isolated channel-controlled fake operations through
WorkerSpawner::threaded(), with finite deadlines and unwind-safe release.
Semantic public completion does not prove internally detached worker physical
join/retirement; those remain UNVERIFIED under the parent's visibility exception.
Production Root controls establish legacy read-route compatibility, not typed
Backend opening activation.

The unchanged panel baseline rerun failed:252 passed,4 failed,0 ignored,
330 filtered. Its four named settings element failures remain governed by the
external scope's exact before/after comparison. Full panel/UI/task acceptance
and independent review remain open. Evidence is retained outside the checkout
under snapshot-completeness-start-qGhu22/transcript-read/writer.

## Diagnostic and painted-tab stage

The current external approved scope authorizes temporary observation in two
Markdown paths, append-only typed_read.rs and one cfg(test) AppView forwarding
constructor in app.rs. Production construction and visibility remain unchanged.
The constructor supplies explicit isolated AppServices to the retained dock
renderer owner; WorkspaceDock::new/area avoid private skin access.

The single Copy attempt preserves original input and assertions. Callback entry,
immediate target write, any selection write and current stage geometry separate
possible boundaries without inferring a repair. Instrumentation is removed by
owned hunks before tab gates and compared with actual entry bytes/modes.
Real painted tab input must reconcile retained active state and mounted layout
under a finite bound. Check identities, keys, source Copy, focus containment,
disclosure and wheel-established paused logical anchor without direct activation
or assigned offsets. Keep all four existing controls byte-identical.

Prior full panel255/5 remains FAILED and reader review remains REWORK. Historical
UI-module drift is retained separately; current Copy placement, missing layout
module and absent with_table_cell differ from its retained prose. This stage
implements none of those contracts. Fresh diagnostic/tab writer evidence closes
no broader gate; detached internal physical join remains UNVERIFIED.

## Independent committed reader acceptance

Workflow `f1ba529b-0e35-40bf-a74a-393b79ee3470`, checker
`06f529a0-97f6-45d7-9535-325b916a5340`, produced the actual four-field report
`/Users/texas/.pi/agent/sessions/--Users-texas-Workspace-minipi-ui--/subagent-artifacts/outputs/f1ba529b-0e35-40bf-a74a-393b79ee3470/backend-capabilities/check-committed-transcript-reader.json`.
Its SHA256 is `39b4cfc6f309f37717f9a948eb6a2154c491af0270396238cffb2ed7ffd42bfe`;
verdict is PASS, findings[], with acceptance:none. The parent parsed the actual
report and checked native/mapped producing identity and material consistency.
This record accepts current read compatibility only and leaves task ACs open.

The primary evidence root is
`/Users/texas/Workspace/.minipi-ui-recovery/continue-backend-e5sgnuun/snapshot-completeness-start-8rvxQq/transcript-read-current-review/committed-check`.
`entry.json`, `gate-receipts.json`, `finite-exit.json` and
`delivery-preservation.json` retain commands, environment, cwd, PID/birth probes,
deadlines, completed logs, exits, test names and preservation. The accepted packet
at sibling `accepted-transcript-read` contains628 files/49280368 bytes,
528 tested repository copies and failures[]. Its retention record verifies all
45245 original entry records/44728 distinct sources, zero owned-copy/current-input
drift and permanent primary dependency-copy references. It contains no second
self-contained dependency duplicate and establishes no exact compile graph.

### Actual gates and hashes

All five Cargo gates executed once, directly and serially with `--locked --offline -j1`.
Tests used `--test-threads=1`. `CARGO_TARGET_DIR=/tmp/mpi-check/target` and
`TMPDIR`, `TMP`, `TEMP` used
`/tmp/mpi-check/snapshot-appearance-themePreset-activeWorkspace-navigator/transcript-read-current-review-tmp`.
There were no exclusions, semantic retries, timeouts or input drift.

| Log | Command after `cargo` | Exit and distinct tests | SHA256 |
| --- | --- | --- | --- |
| panel.log | `test -p minipi-ui --lib ui::sessions::panel:: --locked --offline -j1 -- --test-threads=1` | 0;309 passed/0 failed/0 ignored | `081243cc49fbee6e251037287397e6e3eed50f697626dd1935e20ce6e11235ff` |
| controller.log | `test -p minipi-ui --lib ui::sessions::controller:: --locked --offline -j1 -- --test-threads=1` | 0;119 passed/0 failed/0 ignored | `3d4943c1c8998226448e8d098c386a3dd739c07156fc547163280109af9ebf2c` |
| architecture.log | `test -p minipi-ui --test ui_architecture --locked --offline -j1 -- --test-threads=1` | 0;12 passed/0 failed/0 ignored | `4a5e57030ab80bc28a784ae791cddadcb722cd7fcd39c1254b18aaa50f6df421` |
| ui-check.log | `check -p minipi-ui --all-targets --locked --offline -j1` | 0 | `d881b14693dcd5b8654c0dbd87153a183b7677c6f9fc4b1749cedd455d53d848` |
| strict-clippy.log | `clippy -p minipi-ui --lib --tests --locked --offline -j1 -- -D warnings` | 0 | `596e1bf62f7798c8321a4a02b59a3cecdfeaa687fa74db790d2ceffc40a225b9` |

The440 tests are unique with no overlap. The full panel includes all five
typed_read controls and genuine uninstrumented Copy fallback. The gates compile
virtual-window/fake-runtime fixtures; they establish no native, installed-SDK,
provider or network execution. Cargo's future-incompatibility warning for
block v0.1.6 remains a dependency warning at that scope.

Fresh ten-path `rustfmt --check` with `skip_children=true`, tracked whitespace and
empty-cached whitespace exit0. The two reader-file no-index whitespace commands
retain raw1 with empty diagnostic logs; their separate trailing-space/newline
validator passes. These limited checks establish neither whole-workspace formatting
nor a reason to replay Cargo or the formatter in this documentation stage.

### Executed boundary and assertion ownership

Follow the seven-section
[UI reader contract](../../../spec/backend/ui-module-guidelines.md#accepted-borrowed-transcript-reader)
for actual signatures, borrowed provenance, cache/identity policy, pure-view versus
Backend validation, cases and assertion points. `from_snapshot` borrows genuine
public Backend observations in tests. Both production `update_read` callers use
`resource.transcript_read()` from retained legacy resources. Snapshot compatibility
does not establish typed owning resource/controller/opening/settings activation.

The fifth control paints stock Root and production WorkspaceDock with actual tab
pointer input, isolated AppServices and bounded active/mounted reconciliation.
It retains panel/resource/composer/scroller entities, rows/keys, timeline source,
disclosure, focus containment and wheel-created paused logical anchor/navigation.
Root's tab mouse-down clears selection. The test asserts empty selection after
away and return, then exact virtual source Copy after actual reselection. The sole
cfg(test) AppView constructor forwards isolated services to `with_services` before
startup work. Internally detached fixture physical join/retirement stays UNVERIFIED.

### Original preservation and separate historical failures

`all-original-tests.json` compares actual pre-reader writer bytes with reader
delivery:79 original test files are identical and panel/tests.rs keeps its entire
original body as an exact prefix. `original-preservation.json` reconstructs
Presentation exactly by reversing only the borrowed-input adaptation, proves the
complete original four typed_read bodies are an exact prefix, verifies the sole
AppView forwarding seam and confirms owned Copy instrumentation is absent.
Seven current concurrent test deltas remain outside reader acceptance:
app/tests.rs, app/tests/session_opening.rs, app/tests/workspace.rs,
panel/markdown/tests.rs, panel/tests.rs, panel/tests/opening.rs and panel/tests/retry.rs
under `crates/minipi-ui/src/ui/` (panel paths are under sessions/).

Current diagnostic fixtures rename assertions and retire old footer assertions;
two historical names are absent. Current green tests therefore do not rerun every
original failing test unchanged or close the separate settings/layout contract.
No four-failure exception was used for the current green panel.

Original reader REWORK retains its original inputs. Diagnostic and incomplete
current-review deliveries remain completed/BLOCKED with their own receipts.
Panel252/4,256/4,255/5, UI521/18 and workspacefmt1 retain failed historical scopes.
Private instrumented Copy1/0 proves only its observed write; historical Copy
causation is unresolved. Current green Copy establishes current behavior without
demonstrating a historical repair. Earlier accepted observer559/editor511/host420/
capacity436 retain separate inputs/counts and add nothing to440.

The45245 entry records include517 relative/absolute aliases, yielding44728 distinct
files/1281979583 distinct bytes. Coverage contains39 bodies. Initial relative
lookup null and two uncaptured reused-hash conditions remain retained; later exact
reread corrections use frozen inputs. Initial coverage-supplemental
allReusedBodiesUnchanged=false remains false; later coverage-final allComplete=true
resolves reads separately. Copied-sleep/null-exit, birth-parser and historical5-vs4
validator failures remain tooling failures. The parent's failed full-POSIX-versus-
Git-mode comparison and separate passing normalized-Git/exact-disk-mode correction
remain distinct. Missing evidence implies no actor attribution or pi-lens deferral.

### Documentation baseline and remaining gates

Current baseline is HEAD `9b1f70b88fdaddb653b6356a3318198740feecfc`, direct parent
`472d33565dea78274d2b98a61bf62c74c76a27cd`, branch `refactor/backend-capabilities`,
with empty staging/noStagedFiles=true. Index SHA256 values are:

| Representation | SHA256 |
| --- | --- |
| Text entries | `0978c47c760c8d79651fee00f9ed65fd00227f785e235e3e7278ea5565193fc6` |
| NUL entries | `ecf1161edd45940786d0a8a6202c6c41fffd3654bc98fb9577902f37dbb49d7d` |
| Raw index | `57415380a943364b1e68a398de31107c46ee6551a9e199e7da75d308698eee38` |
| Empty cached patch | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |

Old89 staged paths/noStagedFiles=false remain historical. Documentation captures
and validation belong under sibling `transcript-read-acceptance-docs`, use Node/
read-only Git and preserve original prefixes, modes, source/dependencies and index.
An initial documentation validator compared parsed test-name objects with strings
and failed before any repository edit. The corrected comparison checks each name
and result against the actual log; the failed tooling receipt remains separate.

Full typed owning controller/resource/composer/close/switch, B2-L3/B3/B4/B5,
concurrent layout/theme/Markdown, native/SDK/provider/remote and whole-task gates
remain open. This documentation lease closes no task status/AC and grants no
automatic implementation, commit or archive stage.

### Documentation-stage raw-index exception

The original final documentation validator failed raw-index equality after entry.
Original raw SHA256 `57415380a943364b1e68a398de31107c46ee6551a9e199e7da75d308698eee38`
became `085a2362208a55c0fb2f8fbee082a3210118cb44c79c19c32c24cfcbdb0ce3ad`.
That failure stays failed. The supervisor expressly approved a conditional
stat-cache/checksum exception after a separate read-only proof against the genuine
primary `entry-index`; entry was never recaptured or replaced and index was never
restored. No actor is attributed.

`transcript-read-acceptance-docs/index-proof.json` proves identical index version2,
499 entries, path bytes, modes/OIDs/stages, all flags/extended flags, padding and
TREE extension signature/payload. Both SHA1 index checksums verify. Only the
quality-guidelines.md entry's ctime/mtime seconds/nanoseconds and resulting index
checksum differ; its remaining stat fields also match. Original and observed raw
bytes are retained as `original-entry-index` and `observed-final-index`.

HEAD/parent/branch, text/NUL/cached hashes remain exactly equal, staging stays empty
and noStagedFiles=true. Raw-index equality is false. A separate amended validation
checks all eight allowed append-only deltas/prefixes, normalized source/dependency
bytes/disk modes, manifests/added links/anchors/whitespace, actual report/five gate
log hashes and440 test names, plus unsupported preserveStagedIndex rejection.
`original-policy-final.log`/receipt retain the failed policy check;
`validation-amended.json` and `amended-final.log`/receipt retain the conditional
follow-up. Parent acceptance of this documentation stage remains separate from
the unchanged historical independent reader PASS.
