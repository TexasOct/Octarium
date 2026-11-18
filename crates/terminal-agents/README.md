# Terminal agents

Concrete, passive adapters for managed local terminal agents. Desktop wraps
`PreparedAgent` behind Backend's neutral `PreparedTerminalAgent` trait, supplying
native executable/argv/environment and decoded observations. Backend owns the
observer and retains the prepared adapter's private per-run Unix socket and
temporary configuration until physical PTY cleanup finishes, including after
observer failure or view-handle drop. Adapters never read terminal screen text.

`lib.rs` exposes the small `PreparedAgent` facade; `adapter.rs` owns the shared
trait/context, and each product has its own module. Only OpenCode and Pi need
JavaScript; their ESM assets are grouped by product outside the Rust source tree:

```text
src/
├── adapter.rs
├── adapter/{claude_code,codex,opencode,pi}.rs
├── adapter/codex/name{.rs,/read_only.rs} # Private native title lookup
├── hooks.rs
├── inbox.rs                   # Nonblocking, bounded Unix frame ingress
├── shell.rs                   # Invocation-scoped ordinary-shell integration
├── codec.rs
├── names.rs                   # Bounded, read-only native display metadata
└── restore.rs                 # Workspace-bound opaque resume locators/preflight
assets/
├── opencode/plugin.mjs         # Server registration, no second event stream
├── opencode/tui.mjs            # Selected TUI session and native state
└── pi/{extension,markdown-links}.mjs # Public Pi events and display-only file links
```

Callers choose an agent and a launch target; they do not depend on CLI flags or
native event names:

```rust
PreparedAgent::prepare_in(kind, &helper, &workspace_root)?; // fresh managed tab
PreparedAgent::restore(&saved_restore, &helper, &workspace_root)?; // exact saved tab
```

`prepare_in` publishes adapter-owned, opaque locators through the neutral
`ResumeLocator` observation. Callers retain them without parsing native IDs,
paths or CLI flags. Domain's versioned `TerminalAgentRestore` persists the agent
intent even before a locator is available; the terminal Dock leaf carries this
record. Desktop's factory uses `restore` for a saved managed leaf, never a shell,
`Last`, a display name or a replayed prompt.

The older `prepare` and `prepare_resume(Last | Session(...))` entrypoints remain
available for explicit caller-selected launches. They do not provide the durable
workspace-bound restore contract. Below-floor/unknown versions can still launch
through those entrypoints without observation; durable `restore` refuses them.

## Executable and storage authority

Executable discovery uses only an absolute `OCTARIUM_CLAUDE_BIN`,
`OCTARIUM_CODEX_BIN`, `OCTARIUM_OPENCODE_BIN` or `OCTARIUM_PI_BIN` override, or the
absolute entries of the launch process's `PATH`, in order. Candidates must be
regular executable files. An invalid override is an error, not permission to
run another installation. There are no inferred home-relative, Homebrew or
system-directory fallbacks. A graphical app may inherit a different `PATH` from
an interactive shell; configure the executable or launch environment explicitly
rather than running a login shell or guessing an installation location.

Executable installation and native session storage are independent. Octarium does
not infer a storage home from the executable, `$HOME`, or local-machine layout.
Claude and Pi supply native transcript/session-file paths; OpenCode uses its
native session API. Codex's optional private display-name readers require exact
absolute `OCTARIUM_CODEX_SESSION_INDEX` and/or `OCTARIUM_CODEX_STATE_DB` file paths.
Each may be omitted independently. These paths are captured once per observer
and included in restore-context validation; readers do not reread ambient
storage variables on each poll. Neither `CODEX_HOME` nor `CODEX_SQLITE_HOME`
alone proves the effective metadata files, because native config/profile or a
wrapper can redirect storage. Without explicit metadata paths, Codex still
launches and reports native work/session identity, but its private index/database
name sources are unavailable. The CLI remains responsible for its own native
storage defaults; Octarium does not override them to make observation work.

## Exact restart/resume

A restore checks its record version, product, canonical workspace/executable,
storage environment and recorded physical storage roots. Changed or missing
values fail closed. Claude/Codex/Pi validate the saved regular transcript and
native identity before launch. OpenCode checks the existing session through its
public `session.get` API, then its TUI plugin synchronizes and navigates to that
existing route. Durable OpenCode restore never passes `--session`, which can
create a missing session. Missing targets, unknown records and launch failures
preserve the managed tab/record; they never silently start another session.

The first observed loaded identity must match the requested one before the
observer publishes a replacement locator. Pi additionally checks its loaded ID
at startup and vetoes input/tool calls on mismatch; failure asks the PTY owner to
shut down. These are layered checks, not an atomic native open: Pi's public
extension API cannot universally prevent another extension from initiating work
in the filesystem-check/launch race. Config/profile-only storage selection and
wrapper-local environment that Octarium cannot resolve remain outside the captured
authority; no stronger cross-profile guarantee is claimed for those setups.

Storage paths/native identities are private locator contents, not activity or
name evidence. Only the storage-variable allowlist is captured; credentials,
prompts and arbitrary environment/configuration are not persisted. Managed
metadata capture is acknowledged on owner admission and retried when refused;
normal application close refreshes only managed leaves again before PTY shutdown.
This is not a synchronous disk acknowledgement before launching a new process.
Legacy plain-terminal leaves still restore fresh shells, without retroactively
guessing an agent or native target.

## Ordinary-shell dynamic loading

The daemon prepares `ShellIntegration` for each ordinary PTY. Private wrappers
for `pi`, `claude`, `codex` and `opencode` resolve the executable at invocation
time, using that shell's current cwd, environment and PATH (including relative
entries). Zsh uses a private startup overlay; Bash imports forwarding functions
then execs a real login shell. User startup/configuration files are never edited.
Other shells use a best-effort PATH prefix which startup scripts can replace.

Bare interactive invocations and known continue/resume forms load the same
native adapters as managed tabs. Unknown flags, machine modes, subcommands,
explicit configuration overrides and unsupported versions pass through without
injection. Absolute executable calls, overriding aliases/functions, `sudo` and
replacement PATHs can bypass loading; the read-only foreground observer remains
the fallback. These cases never claim native readiness or session names.

Each accepted foreground invocation gets a private authenticated endpoint,
codec and service generation, retained by the daemon while its authenticated
PID/start identity survives. Background jobs continue draining their own
observations without replaying them into a new generation when resumed. If a
launcher forks and exits, unwitnessed descendants fall back to process-only
identity; numeric process-group existence cannot inherit the old endpoint. There are at most eight
native jobs per shell, sixteen pending hook connections per job, an 8192-byte
hook limit and an absolute 250 ms incomplete-frame deadline; ingress never
blocks the PTY worker. Capacity/setup/version failures leave the CLI usable with
process-only coverage. Native session metadata does not convert the ordinary
shell leaf into a durable managed-agent restore record.

## Pi terminal Markdown links

For managed Pi and wrapped interactive `pi` invocations, Octarium opts the child
process into OSC 8 (unless the launch environment sets `PI_HYPERLINKS=0`). On Pi
versions with the public Markdown transformer, completed assistant messages
render inline Markdown file links as absolute local `file://` destinations.
Relative links use the Pi session’s reported cwd, not the terminal project
root. Without a reported cwd, relative links are left alone. The original
message, link label and title are unchanged. Web links, code, reference
definitions and image destinations are not rewritten. Source-location
suffixes identify the file but do not position the editor cursor.

Click a rendered file link to open an editor tab in the terminal’s window
using the daemon’s permissions, including outside the project. Older Pi
builds without this hook still load the observer and can use absolute paths
and absolute OSC 8 file URIs. Restart an already-running Pi to load new
adapter assets. The [bundled Markdown parser](assets/pi/vendor/README.md)
requires no runtime npm dependencies.

## Startup budget

Executable version discovery has a 15-second budget, allowing cold CLI wrappers
and SDK launchers to answer `--version`. It runs off the UI thread. Expiry still
kills and reaps the version-query process before returning the startup error;
this does not widen hook communication or PTY shutdown deadlines.

## Required public APIs

There is **no version ceiling or minor-line equality gate**. These floors follow
the newest API in each adapter's configured observation set, not the version of
the locally installed executable. Later stable versions are accepted; that is
not a claim that every later release has been tested.

| Agent | Minimum | Required API evidence |
| --- | --- | --- |
| Claude Code | 2.1.89 | `PermissionDenied` was added in 2.1.89; the configuration also uses `StopFailure` (2.1.78). See the [official changelog](https://github.com/anthropics/claude-code/blob/main/CHANGELOG.md). |
| Codex | 0.150.0 | [`Interrupt` was added in 0.150.0](https://github.com/openai/codex/releases/tag/rust-v0.150.0); that tag's hook config supports the other configured events. |
| OpenCode | 2.0.0 | The combined server/TUI plugin and selected-session Data API exist in the [2.0.0 TUI contract](https://github.com/anomalyco/opencode/blob/v2.0.0/packages/plugin/src/tui/context.ts). The 1.x plugin API is different. |
| Pi | 0.84.4 | The installed official changelog records `ctx.isIdle` in 0.31.0, `agent_settled` in 0.80.4 and `ui_prompt_start`/`ui_prompt_end` in 0.84.4. All are used. |

## State evidence and limits

A socket connection or successful process start does not prove idle. Native
state initializes `Ready` without inventing a completed turn:

- **Claude Code:** `SessionStart` sources `startup`, `resume` and `clear`
  initialize idle; `compact`/`fork` do not. Native `Notification.idle_prompt`
  can later confirm idle, but is delayed. `Stop` can be blocked by other hooks,
  so it only withdraws the work claim, not marks `Ready`.
- **Codex:** the same initial-session sources initialize idle. User prompts and
  tool hooks establish work. `Stop` has no documented final-resolution callback;
  after it, work remains unknown rather than inventing idle. The user must trust
  injected hooks through `/hooks`; Octarium does not bypass trust or re-enable
  explicitly disabled hooks. In the isolated 0.166.0 resume control, `/status`
  confirmed the saved session immediately, but its startup hook arrived only on
  the next input. Before that event, observation readiness remains unknown.
- **OpenCode:** the TUI plugin reads the selected root session's native status,
  permission/form lists and execution outcomes. Child waits are included, foreign
  roots are excluded, and switching sessions resets the previous outcome. Missing
  cache data is unknown, not an empty blocker list. The server plugin only
  registers the combined package; it does not publish a competing stream.
- **Pi:** `ctx.isIdle()` initializes and refreshes native state;
  `agent_settled`, not `agent_end`, confirms a completed/interrupted run.
  `ui_prompt_start`/`ui_prompt_end` restore the underlying idle/work state.
  Coverage stays partial because the public API has no permission-specific event.

OpenCode and Pi periodically republish a full **native** snapshot (about two
seconds) and retry failed writes. This repairs receiver-side loss too; elapsed
silence never implies idle. A full state, explicit idle or settlement can recover
work state after `Lost`; a reconnect or an ordinary delta cannot. Lost coverage
remains partial even after state resynchronizes.

Claude/Codex hook payloads without a native request id use
`turn_id + tool_name` as the wait identity; parallel calls of the same tool in
one turn therefore share an identity. These hook-only adapters cannot promise
complete permission rejection/cancellation or immediate final idle coverage.

Explicit low-level resume flags remain adapter-owned: Claude
`--continue`/`--resume <id>`, Codex `resume --last`/`resume <id>`, OpenCode
`--continue`/`--session <id>`, Pi `--continue`/`--session <id>`. Durable restoration
uses the stricter flow above rather than the most-recent-session flags.

## Native session names

All adapters publish the selected session's display name through the same neutral
`TerminalAgentSnapshot.session_name`. The tab retains the product mark, uses the
name when available, and falls back to the product name. Names are presentation
metadata, never work evidence or a resume locator. Product-specific session-list
fallbacks are copied from native APIs, not generated summaries.

- OpenCode reads the selected **root** session's `title`; its native-state polling
  also picks up idle renames and route changes.
- Pi reads `sessionManager.getSessionName()` and uses the native session selector's
  fallback when there is no explicit name: the first nonempty user text returned
  by `getEntries()`, bounded to the display-name limit. Image-only and assistant
  entries are skipped. `session_info_changed` and `message_end` refresh the name
  immediately, with periodic native checkpoints as recovery. Missing/failed APIs
  are unavailable, not an invented empty name.
- Claude Code accepts native `session_title` from the current session's hook,
  including startup before the transcript exists. It follows matching
  `custom-title`/`ai-title` transcript records and the title-only
  `<session-id>/custom-title.json` sidecar for idle renames, including before the
  transcript exists. Explicit clears cannot resurrect an old rename, and an
  incomplete bounded scan cannot expose a historical automatic title. When no
  title exists, the reader follows the native session-list fallback priority:
  stored summary, last-prompt checkpoint, then first meaningful user text.
  Foreign sessions, tool results, meta/compaction/sidechain records and internal
  markup are not used as ordinary display text. This bounded fallback is not a
  generated summary; internal command/plugin label transformations remain
  best-effort. A hook checkpoints
  the transcript's receipt-time EOF: old history cannot replace that name or
  resurrect a cleared rename, while later metadata remains observable. A changed
  transcript path for the same session gets a fresh reader.
- Codex's default title is separate from its explicit name/index. The adapter
  reads the current `threads.title`/`threads.name` from the exact optional
  `OCTARIUM_CODEX_STATE_DB` file, then uses matching `id`/`thread_name` records from
  the exact optional `OCTARIUM_CODEX_SESSION_INDEX` file when the native name
  column is unavailable. A current native rename/clear wins over stale index
  data; unavailable reads preserve the last known metadata. The native title is
  used as supplied, never reconstructed from a prompt. A validated restore starts
  the saved session's name reader before its first hook, without claiming that
  native work observation is connected or ready.

These Claude/Codex storage formats are best-effort, not stable public APIs. The
Codex database reader uses a non-default, bundled Unix SQLite VFS that forces
read-only database/WAL opens and denies writes, truncation, deletion and SHM
initialization. It observes live committed WAL data without requesting a
checkpoint. Queries have no busy wait, a 10 ms/20,000 VM-operation cancellation
budget, bounded SQL/value sizes and schema checks. Missing, locked or unknown
storage is unavailable, not a startup error or a name clear. Privileged processes
skip this lookup. Both file sources are explicit and optional: there is no
`HOME`/`CODEX_HOME` fallback, directory probing, or inferred database filename.
Unknown effective storage is unavailable, not a reason to inspect another
installation's files. Codex config/profile and wrapper-local storage selection
are not independently resolved by Octarium.

The JSONL readers are private to their adapters: regular descriptors only,
nonblocking open, 256 KiB per 500 ms poll, complete JSONL records up to 8 KiB,
with incremental reads and replacement/truncation guards. Initial large files
may take multiple polls before their latest name becomes available. They never
write native files or log raw records. Only the bounded display label crosses
into snapshots, including native user-text fallbacks; no full conversation is
published. A transcript
path can be retained inside the private opaque restore locator; it is not a
public display-name field. Names are trimmed, stripped of control characters and limited to
256 characters. A missing/unreadable record does not clear a known name; a native
session switch or an explicit empty name does. Sequence and producer-lifetime
fences reject delayed names from previous sessions or reloaded observers. Backend
name updates have a per-run, single-slot latest-value mailbox, independent of the
bounded activity queue. Saturation cannot permanently lose a rename/clear; only
the Backend worker publishes the resulting snapshot, including final metadata
after process exit.

## Checks

```sh
cargo ck -p octarium-terminal-agents
cargo nextest run -p octarium-terminal-agents --lib
node --test crates/terminal-agents/tests/node/observers.test.mjs
```

The Rust library suite runs the Node regressions too (`OCTARIUM_NODE_PATH` can
select Node). They execute the shipped assets against native API doubles and
real Unix sockets, covering startup, idle/work, concurrent waits, session
switching, idle rename/clear, outcomes, hydration and loss recovery. Rust tests
also cover bounded metadata reads, hook checkpoints, locator migration,
source precedence, independent live-WAL writers, no native file creation/content
changes, and stale-producer rejection. Isolated Claude Code 2.1.318 and Codex
0.166.0 controls exercised the real CLI → helper → receiver → codec chain for
startup/default names, including unnamed Claude sessions, and `/rename`;
Pi 1.5.0 controls exercised the native
unnamed-session label and `/name`. Codex restore also produced its saved name
before any new input or connection hook. They used temporary homes and synthetic
local input, not existing user sessions. Separate real Dock regressions verify
active/inactive title updates without forcing a root redraw. Neither layer
replaces provider-parity or native Desktop acceptance.

Restart controls used the same real facade/helper/receiver with isolated homes:
Pi 1.5.0, OpenCode 2.2.5 and Claude Code 2.1.318 observed the same native identity
again after restart. Codex 0.166.0 restored the same `/status` identity, then
confirmed it through the observer after the next synthetic local prompt. These
controls do not establish native Desktop close/relaunch acceptance. Unit/Node
controls separately cover missing targets, changed authority, loaded-ID mismatch,
no create-on-missing route and stale/omitted metadata.
