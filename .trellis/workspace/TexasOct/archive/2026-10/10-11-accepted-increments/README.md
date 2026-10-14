# Workspace archive: accepted increments and registration repair

Recorded on 2026-10-12 (local date) at the user's request. This record closes the workspace
journal segment. Backend extraction remains in progress; remote implementation
remains planned. No task was created or marked completed by this operation.

## Completed work recorded here

The opening producer refusal repair landed in signed commit
`776ae127c80d134ac6c8a0503468be22a57d8925` on
`refactor/backend-capabilities`. Its independent source candidate passed 438
Backend cases and 20 API cases, plus strict Clippy and staged whitespace. The
commit contains two source files and two acceptance documents. Read the
[scoped acceptance record](../../../../../tasks/10-04-extract-backend-capabilities/research/verified-opening-producer-refusal.md)
for the tested candidate, preservation evidence and remaining findings.

Runtime dependency composition and asynchronous startup forwarding have a
separate accepted execution of 1,114 cases. The settled-idle repair has a
separate 478-case execution. Those historical input sets remain separate from
the opening candidate and the registration repair below.

The new-project registration repair reproduced `client-state encoding failed:
MissingWorkspace` through the real UI save path and `Client(InvalidOrder)`
after a backend registry addition. UI registration now persists backend
definitions and adopts their identities before saving client layouts. Client
navigation shares the preference/snapshot writer, and registry writes reread
durable session membership under the shared process write lock.

The registration repair passed 468 Backend cases and 126 UI application cases,
strict Clippy, scoped formatting and whitespace checks, and the release build.
Its controls cover the first project, adding a project beside an existing
selection, a second workset, restored dock tabs and retained session ownership.
These source changes remain uncommitted in the mixed working tree. No native
window was launched for verification, and the running application was not
closed. The release binary needs a deliberate application restart.

Working UI files continued changing during bookkeeping. The
[first preservation check](preservation-first.json) retained two source
differences; the [broader follow-up](preservation-follow-up.json) retained three
additional source differences. Both checks remain failed records. The final
bookkeeping check is scoped to task/runtime records, the journal rollover,
original evidence and Git inputs. Source observations preserve before/current
hashes and copies without assigning an actor or granting product acceptance.

[The scoped bookkeeping verification](preservation-scoped.json) passed with
5,237 protected Trellis files unchanged, all 43 evidence copies intact, and
Git HEAD, branch, raw index and staged patch preserved. All six active
[task context validations](task-validation.json) exited zero; their existing
context-size warnings remain in the retained output. These checks add no
product acceptance for the five observed UI source changes.

## Original evidence

[manifest.json](manifest.json) records each of the 43 copied files, its original
path, byte count, full mode and SHA-256. The
[workspace-registration directory](workspace-registration/) retains the
original red and green receipts, stdout/stderr, launch records and runner
scripts. Compilation failures and failed reproduction attempts remain failed;
later passing runs do not replace them. The final verification includes the
release binary hash and the unchanged pre-existing Git index and staged patch.

The safety snapshot is outside the repository:
`/Users/texas/Workspace/.minipi-ui-recovery/workspace-archive-20261011-ebzE3g`.
It protects the original journal/index, task and runtime-session records, dirty
working files and Git inputs before this archive operation. Source evidence was
copied from `/tmp/minipi-missing-workspace-bijWSn` without modifying it.

## Task disposition

Eight existing task directories remain under `.trellis/tasks/archive/2026-10/`:

- `09-21-handle-pi-information-stream-events`
- `09-26-project-workspace-rename-delete`
- `09-27-polish-m3-session-stream`
- `10-04-fix-pi-sdk-discovery`
- `10-04-session-open-behavior`
- `10-04-split-cargo-workspace`
- `10-04-ui-dock-boundary`
- `10-04-markdown-rendering-goal`

Their original closure notes remain authoritative. Administrative completion
does not remove retained REWORK or native acceptance gaps.

Six task directories remain active with their metadata unchanged:

| Task | Status |
| --- | --- |
| `10-04-extract-backend-capabilities` | `in_progress` |
| `10-04-workspace-remote-refactor` | `planning` |
| `10-04-define-remote-protocol` | `planning` |
| `10-04-implement-remote-tcp-host` | `planning` |
| `10-04-add-quic-recovery` | `planning` |
| `10-04-ssh-host-bootstrap` | `planning` |

Backend extraction still needs periodic expiry, physical worker joining,
typed owning/controller/composer/close/switch integration, and the remaining
UI/native/SDK/provider/remote acceptance. The historical mixed-input findings
remain open. Recording this workspace segment supplies no whole-task PASS.

## Workspace continuation

`journal-1.md` is sealed after recording this segment. `journal-2.md` becomes
the active journal through a manual rollover requested by the user, before the
automatic 2,000-line limit. The workspace directory and current task pointer
remain available for ongoing work. No archive hooks, source commits, staging,
branch changes or pushes are part of this bookkeeping operation.
