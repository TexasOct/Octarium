# Offline native fixture authoring candidate

[Pi crate owner](../../README.md) · synthetic controls: `tests/node/native/`

This directory owns native capture tooling, not shipped runtime modules. All
scripts use ESM `.mjs`; app extensions come from `../../assets/`. Moving source
invalidates old path-bound configs: re-author fresh source bindings after review.
Frozen receipts and historical configs are not rewritten or accepted by relocation.

Status: v4 repair candidate; no v4 native execution. The frozen v3 source/configs
and genuine failed wire attempt1 remain preserved. All three native acceptance records remain OPEN.
Fresh independent parent review must precede use of `--execute-reviewed`.
This marker is an execution guard, not evidence that review occurred.

`prepare.mjs DIRECTORY` is the safe authoring operation: it reads package/source
bytes, inventories transitive required/optional/peer dependencies, records canonical
node_modules link targets and exact versions/hashes, and writes three capture
configs. It never imports the SDK/producer or starts a native session. Source
trees and source dependency paths must remain available for verification.

The recovered producer's old node_modules link reaches Pi 0.84.2. The harness
instead copies the producer package into its fresh runtime root and links its
four Pi peers to the installed host release 1.3.0. Other producer dependencies
resolve from the installed pi-subagents dependency tree; exact-version requirements
are checked. This matters for undici: the root npm copy is 8.11.2, but the
producer requires and has a local 8.10.2 copy. No installed package is modified.
Closure discovery records absent optional peers; missing required dependencies
fail authoring/capture. The manifest includes full package file inventories,
not only manifests or entry files, plus every local harness/app source hash.

The complete source bindings travel in a mode-0600 file beneath the isolated
root, referenced by MINIPI_NATIVE_CAPTURE_CONFIG_PATH. The multi-megabyte JSON
is never an environment value. Capture provenance binds the outer runner as well
as the fixture, helper/app sources and inventory. The final verifier rehashes both
explicit bindings and every source referenced inside the inventory, including
liveness.mjs; hashing only the inventory JSON is insufficient. Initial and final
source-check failures, primary failures and cleanup errors are retained separately
in execution/source-check receipts. Failed attempts are not overwritten by retries.

The real parent process is the pinned host SDK distribution's RPC CLI. It creates
the real AgentSession and loads the actual app liveness and subagents bridge
modules, the recovered producer and scripted provider. Every child uses the
producer's unmodified default SDK child-session factory. No injected child
factory, fake ExtensionContext, synthetic observation JSON, hand-applied domain
event or direct observer registry mutation is used.

Isolation: the repaired capture runner creates fresh cwd/HOME and removes inherited
credential environment. The harness creates agent, project, session and temp
directories beneath that root. Parent discovery is disabled by CLI flags; the
agent definition supplies an explicit child extension list, which the producer's
child-tool-plan uses to disable ambient discovery, and disables project-context
and skill inheritance. Nested subagents are explicitly enabled to depth three.
Only the local scripted model and subagent tool are selected. A Node preload
denies HTTP(S), fetch, global WebSocket, UDP/dgram, callback/promise DNS including
Resolver instances, and TCP/TLS connections. Unix socket parents (and existing
leaf paths) must resolve canonically within the run root. The preload is inherited
and validated on detached Node launches. Each process and launch has an HMAC-bound
attempt identity, ancestry and nonce; cleanup rechecks UID, birth, complete argv
digest, canonical Node text mapping and cwd using exact-PID ps/lsof probes before
TERM and again before KILL. The parent approved these narrow probes. No PID-only,
wildcard group or pgrep signalling is used. macOS has no pidfd here, so this does
not eliminate the OS check-to-signal race and is not an OS filesystem/process
sandbox. Identity mismatch refuses signals and records failure. No model tool can launch
shell/network commands. Unexpected dialogs fail instead of approving trust.

The v3 wire attempt produced six genuine child outputs/details but failed cleanup;
it has no success provenance. Its additional parent model error came from the
producer's actual subagent-notify completion followed by its exact parent wake.
Late read-only reconciliation found all eight registered PIDs OS-absent. That
separate reconciliation does not extend the failed capture deadline or accept it.
The historical mismatching live probe fields were not retained; SDK setup does
legitimately change process.title, but the exact historical mismatch is unknown.

V4 retains redacted current/expected probe fields and distinguishes OS absence,
exited-but-unreaped state, unknown identity and local ChildProcess reaping. A held
actual ChildProcess with authenticated initial identity may cooperatively reap
within the original budget despite a changed title/cwd. No such change permits
relaxed TERM/KILL identity checks. A pending mismatch without reaping still fails.
The finite wake handler requires the exact producer wake, a real session-branch
subagent-notify, completed fixture runs matched to that parent's actual spawn
replies, known outputs, isolated paths and no repeated run. It acknowledges only
those known native completions, adds no child and refuses unknown model inputs.
Host error/aborted assistant messages now fail the harness immediately.

## Causal trace and assertion plan

| Scenario | Genuine trigger and expected trace |
| --- | --- |
| wire | Six public async producer spawn requests launch actual SDK children, each scripted output distinct. Wait for the real observation tree to contain six terminal agents and activity zero. Invoke app bridge inspection commands on each exact returned identity/epoch; preserve six emitted/retracted details and exact outputs. |
| control | A real parent model tool call runs a foreground SDK child held at a deterministic provider gate. Send exact bridge steering to its observed target using `native-explicit-steer`, release the child, wait for activity zero, repeat the same request/text. Require one matching SDK `message_end` user message across the actual sessions. The native test still requires two exact Delivered receipt frames. A queued receipt is not silently promoted. |
| outlive | Public async spawn starts an SDK child held at a provider gate. Parent runs its own scripted prompt and emits real `agent_settled`; actual RPC get_state must show isStreaming=false while real registered liveness sample remains active. Release direct child to make a real nested subagent tool call, observe two agents, then release nested child. After observation zero and exact direct/nested finalOutput inspections, separately await the matching registered host liveness sample active=false. Retain both samples in the capture and causal trace. |

Trace records preserve raw RPC stdin/stdout, producer spawn replies, SDK message
ends/session IDs/settlement, actual liveness host samples, scripted request gates,
process launch/exit, stderr and wall timestamps. The capture JSON only packages
facts derived from those real records. No isStreaming/liveness/consumed values are
hardcoded. Inspection targets come from exact producer identities and epochs;
output mapping compares finalOutput equality, never labels or substring matches.

The outer utility owns one fixed 30-second budget (including setup/checks) and
reserves at least six seconds for independent cleanup. The scenario receives its
absolute deadline, at most 20 seconds; producer/bridge requests retain two-second
bounds and local provider gates retain 15-second bounds. Cleanup has cooperative
grace, TERM escalation, fresh verification, KILL and OS exit observation within
the same original deadline, even if the fixture wedges. No watchdog is renewed.
The source checks run on failure as well as success and preserve the primary,
source and cleanup errors separately. These are harness bounds, not replacements for any original test
deadline. Polling waits for native facts under one deadline; no Rust/UI pumps or
owner-generation guards are changed.

## Proposed commands after parent review only

Use newly authored configs and fresh output paths, not frozen historical configs:

```sh
node crates/pi/tools/native-fixtures/prepare.mjs /absolute/fresh/configs
node crates/pi/tools/native-fixtures/native-evidence.mjs capture /absolute/fresh/configs/wire.config.json wire /absolute/fresh/wire-receipt.json
node crates/pi/tools/native-fixtures/native-evidence.mjs capture /absolute/fresh/configs/control.config.json control /absolute/fresh/control-receipt.json
node crates/pi/tools/native-fixtures/native-evidence.mjs capture /absolute/fresh/configs/outlive.config.json outlive /absolute/fresh/outlive-receipt.json
```

These commands have NOT run. No native capture PASS is claimed. SDK/producer
compatibility, native routing, callback receipt state, async artifact delivery,
nested projection, Unix-socket guard compatibility and cleanup are unexecuted
review/gate concerns. Any failure preserves the receipt/trace/root; it must be
repaired in F without weakening identity, output, consumption or liveness checks.
