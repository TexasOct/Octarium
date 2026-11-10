# Unified daemon management

Status: **local M1 implemented**; platform services, hot generation handoff,
task-host extraction and remote management remain future work. Remote
implementation is deferred.

The unified entrypoint is `crates/daemon-manager`; the independent local host
is `apps/octarium-supervisor`. Client startup, new control lanes and workspace
replacement share the injected connector and persisted backend binding.
Managed local starts recover missing/refused endpoints; attach-only profiles
never start, stop or adopt external processes. Business mutations are not replayed.

Implemented acceptance: unit/security regressions, real concurrent startup,
stale socket recovery, owned-worker crash diagnostics, exact workspace/service
replacement and persisted crash-loop protection. Packaging includes all three
executables. M1 survives UI exit, not logout/reboot. Stop/update/rollback plans
remain explicitly blocked in the current implementation; the hot-update target is
§9.1. See the [manager README](../../../crates/daemon-manager/README.md) for checks.

The remaining sections retain the broader target design; descriptions of
platform services, remote hosts and update transactions are not delivery claims.

## Target update: business-blind supervisor and hot generation handoff

The M1 text below treated update as restart-based: stop the daemon, activate the
new artifact, restart, and let clients recover history. That remains the safe
fallback, but it cannot preserve a live PTY or agent child process.

The target is now:

- `octarium-supervisor` is resident and **business-blind**. It owns process
  lifetime, generation and artifact pointers, the update journal, the crash budget
  and, when remote administration is enabled, a management-only QUIC endpoint.
  "Lightweight" means a small dependency and responsibility surface, not a one-shot
  lifetime; the remote-admin endpoint is feature-gated so local-only builds need not
  link QUIC/Tokio.
- `octarium-task-host` (name provisional) owns live PTY and agent child
  processes, their pipes and bounded event buffers. It survives replacement of
  the daemon generation.
- `octarium-daemon` is a replaceable generation. It owns the store lock, business
  protocol, client leases and subscriptions, and reattaches to the task host
  after handoff.
- The client is the primary control panel. When the epoch changes it
  re-handshakes, refreshes capabilities, reacquires permission/workspace/control
  leases and resubscribes from cursors.

Without the task host, a deployment may still use an explicit idle-only restart,
but it must not claim that live tasks survived. Section 9.1 is the normative
hot-update target; the earlier restart sequence remains the fallback.

```mermaid
flowchart LR
    subgraph client["Client host"]
        ui["Client UI<br/>primary control panel"]
        manager["octarium-daemon-manager<br/>profile + management API"]
        ui --> manager
    end

    subgraph host["Managed host · local or remote"]
        supervisor["octarium-supervisor<br/>resident · business-blind<br/>process + generation + admin endpoint"]
        daemon["octarium-daemon generation N<br/>store lock · business protocol<br/>client leases · subscriptions"]
        taskhost["octarium-task-host<br/>PTY / agent child custody<br/>bounded event buffers"]
        store[("business store<br/>single writer")]
        supervisor -->|"spawn / watch"| daemon
        supervisor -->|"spawn / watch"| taskhost
        daemon -->|"store lock"| store
        daemon <-->|"private attach / replay"| taskhost
    end

    manager -->|"local management socket"| supervisor
    manager -.->|"first init: SSH<br/>then paired admin QUIC"| supervisor
    ui <-->|"business: Unix / QUIC"| daemon
```

The solid business path never enters the supervisor. The supervisor starts and
watches processes, records the generation journal and crash budget, and exposes
only deployment management. The task host is the only component that holds live
PTY/agent children across a daemon generation change.

The supervisor management surface is deployment-only: status, ensure, stage,
activate, rollback and stop, plus management-client pair/renew/revoke. It never
accepts session, file, workspace, permission, subscription or agent operations, and
it does not expose the task-host protocol to the client. The client reaches it
through an owner-only local socket locally. Remotely, first SSH initialization
enrolls the initial administrator; subsequent connections auto-pair over a separate
management QUIC endpoint with a management certificate and the pinned host SPKI.
SSH is not the normal remote management path, and a business certificate is not
accepted by the admin endpoint.

## 1. Problem and evidence

Before the local M1 implementation, the client had several individually useful
mechanisms but no owner of the complete daemon lifecycle:

- `RemoteStartup::control` in
  `apps/octarium-client/src/app/startup/remote.rs` starts a companion only when
  the socket path does not exist. An existing, unserved socket makes a refused
  connection terminal instead of triggering a managed recovery decision.
- `LocalDaemon` in `apps/octarium-client/src/ipc/control.rs` starts a child,
  waits for a successful connection and intentionally detaches on drop. Its
  explicit shutdown controls only its own child; it is not a persistent
  deployment manager.
- `ClientControl` and `WorkspaceClient` own control-lane reconnection and exact
  workspace acquisition, not installation, process ownership or updates.
- `StoreLock` in `apps/octarium-daemon/src/backend/lock.rs` already provides the
  process-lifetime single-writer exclusion that must remain authoritative.
  The PID written in the file is diagnostic, not proof of a live owner.
- The daemon opens its backend before publishing a listener and drains on
  termination. Its durable state already uses the store activation mechanism;
  missing a legacy metadata file does not mean nothing was persisted.
- Wire compatibility checks exist, but there is no independent management path
  for safely replacing an incompatible, authorized deployment.

For the reported failure, the socket and a PID record were present while the
read-only inspection found no listening process. This is evidence of an
unusable endpoint, not evidence of why the process exited or who stopped it.

The installed-Pi test starts and owns its test daemon explicitly. It verifies
execution and restart persistence, but does not certify discovery, stale socket
recovery, concurrent UI starters or production supervision.

## 2. Scope and defaults to review

The design supports both ways a daemon can be local or remote:

1. **Managed local:** installed and started through this application's manager.
2. **Managed remote:** initialized on a selected host through first SSH
   initialization, then managed over the paired admin QUIC endpoint.
3. **External attach:** already started by a user, script, administrator or
   another product. It can be local or remote.
4. **Delegated external management:** an external owner explicitly grants a
   limited set of management operations. Reachability alone never grants them.

"External" describes authority/provenance, not a network transport.

Proposed product defaults:

- Keep the daemon running when the last UI disconnects; no implicit stop at UI
  shutdown. Explicit idle-stop can be a separate opt-in deployment policy.
- Start managed deployments on demand; login/autostart is opt-in.
- Default to hot generation handoff when the task host is available. If it is
  absent or cannot preserve live work, fall back to an explicit idle-only drain;
  never kill a live PTY or agent task to make an update succeed.
- Run the supervisor as a resident, business-blind process owner. Do not move
  its lifecycle logic into the client, a shell script or a service-manager
  wrapper; those remain thin adapters around the same Rust management core.
- Use SSH only for first initialization. After the initial administrator is
  enrolled, management and upgrades use the paired admin QUIC endpoint; normal
  operation never depends on an SSH process.
- Start platform integration with macOS user services and Linux user services.
  Other platforms require their own process, transport and acceptance adapter;
  this proposal does not claim existing Windows daemon support.
- Treat an existing standalone daemon as attach-only until explicit adoption.
  Do not silently take it over because it uses the default directory.

## 3. Terminology and identities

These are proposed terms, not changes to an accepted glossary.

| Term | Meaning |
| --- | --- |
| Daemon profile | Client-owned connection intent, expected identity and policy; not a project registration |
| Node | An authenticated host-side management installation, independent of one worker process |
| Deployment | A named daemon installation on a node, with one store binding and lifecycle policy |
| Management authority | The verified operations a caller may perform on a deployment |
| Management endpoint | The supervisor's separate, deployment-only QUIC listener; not a business dispatcher |
| Paired admin profile | Client-owned admin endpoint, host pin and management credential reference |
| Daemon instance | One running business daemon; existing `ServiceId` identifies its backend incarnation |
| Artifact | An immutable executable bundle identified by build identity, target and content digest |
| Update plan | An expiring, authority-bound description of an intended deployment change and its preconditions |

Keep identities distinct:

- `ProfileId` is a local stable reference. Editing an address does not silently
  accept another backend.
- `NodeId` is a pinned management identity. SSH hostname, admin endpoint and socket
  path are locators, not identities.
- `DeploymentId` identifies one installation slot on that node. It binds the
  configured store to the expected existing `BackendId` after initial creation.
- Existing `BackendId` belongs to durable backend state; existing `ServiceId`
  adds its process incarnation. A restart changes incarnation, not backend.
- A process-control handle is issued by the host supervisor. Never authorize
  stop/kill from a stale PID file, a reused PID, or a client-supplied PID alone.

A valid first contact may establish a new binding only through first SSH
initialization or an explicit admin pairing flow. Rebinding to another store is a
separate confirmed change, not reconnection.

## 4. Architecture: one interface, host-owned execution

```text
UI / future CLI
       |
       v
DaemonManager                 client-side lifecycle module, no GPUI
  | profile + trust + plan
  |------------------- ExternalConnector ----------> external daemon
  |
  +---- LocalManagementChannel ----+
  |                                |
  +---- VerifiedRemoteChannel -----+--> NodeSupervisor (business-blind)
                                          | generation journal / deployment lock
                                          | process handles / crash budget
                                          |
                                          +--> octarium-daemon generation
                                          |      | StoreLock + business protocol
                                          |      v
                                          |   client business lane (Unix/QUIC)
                                          |
                                          +--> octarium-task-host
                                                 | PTY / agent child custody
                                                 | bounded event buffers
```

### DaemonManager

A deep module concentrates discovery, connection classification, authorization,
startup races, update planning and recovery. UI and CLI use the same interface.
It does not own project registration, settings rules or agent execution.

Proposed interface sketch, not a committed Rust API:

```text
observe(profile) -> stream<ManagementSnapshot>
connect(profile, ConnectPolicy) -> ConnectionLease
plan_change(profile, ChangeIntent) -> ChangePlan
apply_change(plan, Confirmation, ExpectedRevision) -> ChangeHandle
```

`ChangeIntent` includes start, graceful stop, update, rollback, adoption and
explicit relocation. `ChangePlan` describes affected data, active work, required
permissions, expected identities, expiry and allowed interruption policy.
The resulting `ConnectionLease` supplies the existing typed client connection
factory and adopted backend identity; feature code never implements spawn or
socket cleanup itself.

Opening a dialog or rendering a management state must not start a process.
`observe` is read-only; `connect` may start only under an explicit policy granted
to that managed profile. An attach-only profile does not acquire that policy by
being selected.

### NodeSupervisor

Introduce a small host-side management executable, proposed name
`octarium-supervisor`, separate from the replaceable business daemon. It keeps
management available while the business daemon is absent or schema-incompatible.
It owns deployment reconciliation, the update journal and process handles, not
business state or native agent credentials.

When remote administration is enabled, the supervisor also owns a management-only
QUIC endpoint on a separate port and ALPN. It uses mTLS with a management-role
client certificate and the pinned host SPKI, and accepts only deployment operations
and bounded artifact uploads. It is feature-gated so a local-only supervisor does
not link QUIC/Tokio, and it never carries business operations.

A platform service launches the supervisor independently of the UI. The
supervisor is the sole automatic restart owner for its daemon children; the
platform service supervises the supervisor, not a competing copy of each worker.
Do not combine two independent worker restart policies.

A platform without a reviewed persistent service integration is initially
unsupported for managed persistence. Distinguish survival of a UI/SSH disconnect
from survival of user logout or a reboot. A user service does not automatically
guarantee all three: remote headless hosts and Linux users without a persistent
user-service session need an explicit supported lifetime policy. Do not silently
change login/lingering or system-service settings. Report unmet prerequisites;
any such host change requires its own authorization. A future detached-supervisor
adapter must prove the same lifetime, recovery and ownership guarantees before
exposure; an untracked shell background job is not an acceptable fallback.

Updating the supervisor itself is a separate two-slot/platform-service action with
its own compatibility and restart plan. After first initialization it must be staged
over the paired admin channel, not routine SSH; if safe self-replacement is not
available, the plan reports blocked and requires the explicit break-glass recovery
flow. Business-daemon update must not replace the executable currently executing its
management transaction.

### TaskHost

A long-lived, per-deployment execution custodian separate from the replaceable
daemon generation. It owns physical PTY masters, agent child processes, their
stdio pipes and bounded event buffers. It does not open the metadata store,
serve the client protocol, decide permissions or own UI state.

The daemon attaches to it over a private, owner-only endpoint. On daemon
replacement the task host keeps the children alive, fences the old attachment,
grants a new attachment to the successor and replays output from the last
acknowledged cursor. A full buffer applies backpressure to the child; it never
silently drops task output.

The supervisor starts and watches the task host but never speaks its protocol.
A task-host crash is a process failure, not a successful update; it is reported
separately and cannot be hidden by a daemon activation.

### Existing modules remain focused

- Protocol/framing and Unix/QUIC transport carry bytes and authenticated lanes.
- Existing remote client handles API request/receipt mapping, observations and
  workspace leases. Manager reconnection must preserve these contracts.
- Daemon host and store remain the only business persistence/migration owners.
- OS process details, SSH invocation and release installation stay behind
  management adapters, never in a composer, project picker or workspace owner.

## 5. Authority and management protocol

Location, connectivity and management rights are independent profile fields.
A local/remote endpoint is not by itself managed/unmanaged.

| Operation | Attach-only | Authorized managed deployment |
| --- | --- | --- |
| Connect, inspect advertised compatibility | Yes, with application authentication | Yes |
| Start or recover a missing daemon | No | Within launch policy |
| Graceful stop/restart | No | Explicit right and checked active-work policy |
| Install/update/rollback | No | Explicit right and confirmed plan |
| Relocate/restore data | No | Separate privileged plan and exclusive access |

Actual rights are derived from authenticated host policy, not trusted client
JSON. Delegation can grant only a subset and may be revoked. An external daemon
without a compatible management controller returns an actionable manual-update
requirement; do not invent a remote shell takeover.

Keep a small, versioned management protocol independent of the business wire
schema. It advertises node/deployment identity, artifact identity, management
capabilities and business compatibility metadata even when the business worker
cannot accept this UI. Management protocol incompatibility requires its own
installer/manual path; it is not bypassed by accepting older business DTOs.

Local management uses a private endpoint, peer/user checks and scoped authority.
Remote first initialization uses verified OpenSSH host identity and explicit trust;
it enrolls separate management and business identities. After initialization,
management uses the paired admin QUIC channel and business uses its own business
identity; SSH is not a normal management path. SSH access is not authorization to an
arbitrary daemon endpoint. Management rights and business-API rights use separate
credential scopes: management access cannot be exchanged silently for a workspace or
business token, and a business pairing code cannot enroll an administrator.
Enrollment must establish each needed scope explicitly, including for attach-only or
partly delegated installations. If one scope is absent/revoked, only its operations
fail; management diagnostics must remain usable when business wire is incompatible.
Store credential references in profiles, not secrets. Do not copy native agent keys
or forward a private SSH agent as part of deployment.

## 6. State, health and error model

Expose separate dimensions rather than one ambiguous `connected` flag:

- **Reachability:** unknown, reachable, unavailable, authentication denied.
- **Runtime:** unknown, stopped, starting, ready, draining, failed, crash-loop.
- **Compatibility:** unknown, compatible, business upgrade required, management
  upgrade required, unsupported artifact/platform.
- **Change:** idle, planned, staging, awaiting idle, stopping, activating,
  validating, rolling back, blocked.
- **Authority:** explicit permitted operations and the reason others are denied.

A lost management connection (local socket, first-init SSH or paired admin QUIC)
or a lost business QUIC connection means the link is unavailable; it does not prove
the remote runtime stopped. Re-establishing a management connection starts by
reconciling the journal and authenticated runtime identity, not issuing another
start/update.

Readiness requires authenticated identity, compatible business bootstrap and
successful backend opening. A file, open port or process-exists check is not
readiness. Keep liveness and readiness separate from agent execution progress;
a long model response is not a signal to restart the backend.

Errors carry a safe stage and cause: resolving profile, authenticating,
inspecting, acquiring deployment lock, opening store, spawning, awaiting ready,
draining, activating or restoring. Include bounded stderr/exit diagnostics,
operation ID and actual artifact identity. Never log credentials, prompt text or
environment dumps. Preserve daemon startup diagnostics instead of discarding
all child stderr.

## 7. Connect and recovery algorithm

1. Load the profile and captured configuration. Resolve paths on the target
   host, not against the client's HOME. Validate endpoint length and ownership.
2. Probe and authenticate. If a compatible daemon with the expected backend is
   ready, reuse it; do not spawn just because the UI did not start it.
3. Classify failure. Missing/refused endpoints can justify recovery for an
   authorized managed deployment. Permission denied, unknown identity, failed
   authentication, incompatible schema and timeout are not equivalent to
   absence and must not trigger deletion or kill.
4. Ask the supervisor to ensure the desired deployment is ready. It serializes
   start/update operations with a deployment lock and expected revision.
   Concurrent clients join the same operation rather than spawn N workers.
5. The worker still acquires the existing process-lifetime store lock before
   binding. A busy store is diagnosed and reconciled; neither PID text nor a
   refused socket authorizes evicting its owner.
6. Only after exclusive store ownership may the daemon bind path repair replace
   an actual stale socket in its private, verified runtime directory. Check type,
   ownership and current path identity; never unlink a symlink, ordinary file,
   another user's endpoint or an endpoint merely because permission was denied.
   Preserve the same safety in startup race windows. Repair this in the actual
   `crates/transport/src/lanes/unix.rs` bind and drop paths: the listener may unlink
   only the same socket incarnation it created, never a replacement at the same
   pathname. This transport hardening is required, not just a manager precheck.
7. Wait for authenticated readiness and expected identity within a bounded
   deadline. Capture process exit and diagnostics if it fails.
8. Publish a connection factory. Reconnect observations with the proper bootstrap
   and new incarnation. Do not resend a user mutation that may have executed.

Supervisor crash recovery reconciles live worker identity and store ownership
before starting anything. If an orphan cannot be authenticated/re-associated
safely, expose a blocked state rather than kill it or create a second writer.
Use bounded backoff and a restart budget; a persistent crash loop is visible and
requires intervention, not an infinite rapid respawn loop.

An explicit ephemeral test deployment may choose stop-on-owner-exit. That is a
different policy from production UI disconnect and cannot leak into defaults.

## 8. Persistence: three separate owners

### Client-owned profiles and view state

Persist profiles under the existing client-owned root, proposed
`client/daemon-profiles-v1.json`, using schema validation, bounded input and atomic
writes. Profiles contain business and management endpoint/transport, expected
node/deployment/backend, management policy, credential references and update
preference. Management credential references are separate from business credential
references; SSH keys are never stored for normal post-initialization management.

Scope layouts, drafts and other view state by the appropriate existing backend
and workspace identities, not just display name or mutable address. Do not mix
profile persistence with business project registration.

### Host-owned deployment state

Proposed additions under the target user's `.octarium` installation root:

```text
manager/                    node identity references, deployment records, journals
admin/                      management identity, client allowlist and audit journal
releases/<artifact-id>/     verified immutable daemon bundles
run/manager.sock            private local management endpoint; remote admin uses paired QUIC
run/daemon.sock             existing default deployment endpoint
activation-v1.json          existing backend activation, unchanged ownership
generations/               existing backend generations (no layout rewrite)
client/                     client-owned documents where applicable
sessions/                   existing managed session default
logs/                       bounded daemon/supervisor diagnostics
```

Binary installation root and business data root are separate fields even when
both default under `.octarium`.
Explicit data, session, log and socket overrides retain their existing meaning.
Multiple deployments must have distinct store/session bindings; reject aliases
that could make two deployments write the same data. Validate resolved paths,
permissions and filesystem identity rather than only comparing strings.

The default deployment keeps the current store layout. Additional deployments
may use explicit roots; this proposal does not silently move the existing store
into a new per-deployment directory. Long Unix socket paths fail validation with
an explicit shorter-endpoint remedy; they must not silently select another store
or fall back to an insecure shared temporary endpoint.

Deployment records persist desired artifact, desired run policy, store binding,
last verified activation, update journal and bounded crash history. PID, current
socket availability and in-memory UI status are observations, not durable truth.

### Daemon-owned business data

Reuse the existing activation/generation protocol and store lock. Harden the
store lock file as a stable identity: reject symlinks/unsafe ownership, never
unlink and recreate it during normal start/stop/update, and verify the locked
file still identifies the configured store. Otherwise separate lock inodes can
permit two nominal owners. The deployment lock does not replace this guarantee.

Project and workspace registrations, sessions and native histories remain
backend authority. The supervisor asks for preparation/drain/checkpoint; it does
not parse or edit those files to implement a generic migration.

Native credentials stay in their native configuration facilities on the machine
running the agent. Remote data is persisted remotely; reconnecting a client is
not a backup, export or local copy. Backup/import/relocation is an explicit plan
with a preview of every affected managed and externally overridden directory.

## 9. Update protocol and rollback

Do not make the daemon overwrite its own executable. Stage a verified immutable
artifact and switch an activation record only under the management transaction.

1. **Plan:** bind plan to node/deployment, expected BackendId, store identity,
   current artifact, management revision and expiry. Report compatibility,
   active executions/PTYs, writers/other clients, disk needs and data migrations.
   Metadata includes build identity/digest, target, business wire schema and
   readable/writable store formats; package version alone is insufficient.
2. **Stage:** verify an accepted signed release manifest/trust root and digest;
   validate target and extract safely into an inactive directory. Download or
   verification failure leaves the current process and activation untouched.
   Development artifacts need an explicit nonproduction trust policy.
3. **Prepare:** supervisor requests a server-authoritative drain lease. The
   backend atomically fences new mutations, accounts for all clients and gives
   current blockers. Merely checking one UI's idle flag has a race.
4. **Wait or cancel:** default to waiting for active work to become safely idle,
   or cancel/postpone the update. An idle-only plan must not stop live agents.
   An interrupting plan requires separate consent naming affected work and
   explicit abort/reconciliation evidence. Busy and unknown outcomes are not
   automatically replayed after restart.
5. **Checkpoint/stop:** persist backend-owned state and acknowledge quiescence;
   release the store lock through graceful shutdown. A drain deadline does not
   silently become a kill. Force-stop is a distinct, explicit operation with
   recorded risk and tightly scoped process authority.
6. **Activate in quarantine:** journal and atomically publish the selected
   artifact. Start the new worker with the exact captured store/session binding
   in an explicit validation-only mode. It acquires the real store lock and
   verifies backend identity, revision and supported format before recovery or
   migration. No business mutation, autonomous background write or native-agent
   hook may escape quarantine. A normal publicly writable startup is not a
   substitute. If the backend cannot provide these guarantees for a migration,
   report that limitation and disallow automatic rollback claims.
7. **Commit or recover:** after full authenticated readiness and backend
   validation, persist the commit decision and explicitly release quarantine.
   Retain the previous artifact and journaled result. Before writes are admitted,
   validation failure may restore the previous artifact only if store and
   restore-point preconditions still hold.

Deployment serialization does not prevent an independent external daemon from
winning the store lock during a stop/start gap. Every candidate/recovery worker
must acquire that same lock and revalidate the store binding, current revision,
format and restore-point preconditions **while holding it**, before any data
change. If an external owner intervened, block or produce a revised plan; do not
kill it, infer exclusivity from the deployment lock or restore a snapshot over
its writes. The supervisor never restores business bytes itself.

Keep executable activation separate from `activation-v1.json`: the supervisor's
active-artifact pointer and update journal belong under `manager/`; the existing
business activation belongs to the daemon/store. Durable order is: verified
artifact -> staged journal -> backend checkpoint evidence -> activation-intent
journal -> atomic artifact pointer -> quarantined validation -> durable commit
decision -> release quarantine. Persist and synchronize the journal/pointer
changes before announcing their respective phase. Recovery reconciles every
phase and the backend's actual write/migration revision; it does not rerun a
migration or assume a missing final reply means no writes occurred. If a crash
happens after the commit decision, recovery must not automatically restore a
pre-commit snapshot.

Rollback is not synonymous with switching a binary:

- If the candidate has not changed data and the previous version supports the
  format, it can restart against the same store.
- An incompatible format migration requires a backend-produced, durable,
  verified restore point covering all relevant roots. Otherwise automatic
  rollback is forbidden and the plan must report recovery-required.
- Never run the old version on a store already migrated beyond its support.
  Never automatically restore an old snapshot after the candidate admitted new
  writes; that would lose user data. Recovery then needs an explicit plan.
- A failed update must never be reported as successful because a port opened.
  Disconnect mid-update leaves the host journal authoritative; reconnect
  queries the original change handle instead of submitting another transaction.

### 9.1 Hot generation handoff

The restart sequence above remains the safe fallback. It is not the target when
a live PTY or agent task must continue. The hot path requires the task host from
§4 and keeps the business daemon replaceable.

Authority split:

| Authority | Owner | Handoff rule |
| --- | --- | --- |
| Process lifetime | supervisor | Never transferred to a daemon; a daemon cannot self-replace or self-restart |
| Artifact, generation pointer, journal | supervisor | Committed only after successor readiness and store revalidation |
| Store lock | daemon generation | Released by the old generation, acquired and revalidated by the successor |
| Task custody | task host | Attachment moves to the successor; children are not stopped |
| Business control leases | client connection | Epoch-scoped; successor starts empty and the client reacquires |
| Transport identity | business client certificate + host SPKI pin | Unchanged across generations |
| Management authority | management client certificate + host SPKI pin | Owned by the supervisor endpoint; not transferred through the daemon handoff |

Hot sequence:

1. **Stage and verify.** The paired management channel stages an immutable artifact
   and verifies its manifest and digest; the first-initialization SSH flow may stage
   the initial artifact. The supervisor records the staged intent.
2. **Start the successor in handoff mode.** The successor loads, checks the
   management/business compatibility range and attaches to the task host for
   validation, but does not publish a usable business endpoint yet.
3. **Fence the old generation.** The old daemon stops admitting new mutations,
   waits for in-flight operations to reach a checkpoint or a terminal outcome,
   and stops consuming task-host events. Existing PTY/agent children keep
   running.
4. **Transfer the durable boundary.** The old daemon hands the listener to the
   successor, releases the store lock, and remains available only for rollback
   or exit bookkeeping. The successor acquires the store lock and revalidates
   the store binding, revision and format while holding it.
5. **Attach the successor.** The task host fences the old event attachment and
   grants the successor a new attachment. Output buffered since the last
   acknowledged cursor is replayed; a full buffer applies backpressure rather
   than dropping task output.
6. **Publish the new epoch.** The successor publishes readiness only after the
   store lock, task-host attachment and business endpoint are all valid. A
   socket that merely accepts connections is not readiness.
7. **Reattach the client.** The client re-runs `Hello`/`Ready`, refreshes
   capabilities and reacquires its control, permission, workspace and runtime
   leases before resubscribing from cursors.
8. **Commit and retire.** The supervisor commits the artifact/generation pointer
   and journal; the old generation exits. The previous artifact is retained for
   a rollback that satisfies the store-format rules above.

```mermaid
sequenceDiagram
    autonumber
    participant C as Client
    participant S as Supervisor
    participant O as Old daemon N
    participant T as Task host
    participant N as New daemon N+1
    participant DB as Store

    C->>S: stage + activate artifact
    S->>N: start in handoff mode
    N->>DB: validate store read-only
    N->>T: validate attachment
    S->>O: prepare handoff
    O->>O: fence new mutations, checkpoint
    O->>N: hand off listener
    O->>DB: release store lock
    N->>DB: acquire + revalidate
    N->>T: attach and replay buffered output
    T->>T: switch event custody to N+1
    N->>C: new epoch ready
    C->>N: Hello / Ready, reacquire leases
    C->>N: resubscribe from cursors
    S->>S: commit generation journal
    O-->>S: exit
```

The prepare/ready exchange is a private lifecycle channel. It carries generation
identity, store/lock readiness and process outcome only; no session, workspace,
file, permission or task-host data crosses the supervisor.

Failure rules:

- A handoff deadline is not a kill deadline. If live work cannot be preserved and
  the operator has not approved an interrupting plan, the update is blocked.
- Before the store-lock commit, the old generation remains authoritative. The
  supervisor stops the successor, the task host reattaches the old generation,
  and the client reconnects to it. No task is killed.
- After the store-lock commit, exactly one store writer is authoritative. The
  supervisor must not start a second candidate against the same store; recovery
  uses the journal and the store's migration/rollback preconditions.
- An incompatible migration forbids automatic rollback. Live tasks may continue
  in the task host, but business writes stay blocked until a compatible
  generation is available; the plan reports recovery-required instead of
  pretending the update succeeded.
- A failed successor must never be reported ready because a port opened. The
  timestamped handoff and readiness evidence must survive a supervisor restart.

Client control handback:

- `Ready`/`BackendInfo` carries a new epoch. Service identities, permission
  grants, workspace/runtime/terminal leases and subscriptions from the old epoch
  are invalid.
- The successor starts with an empty lease table. It must not auto-adopt old
  connections, replay old grants or silently redirect a stale lane as if the
  client still held control.
- A stale lane is closed with `SERVER_RESTART` or `GOING_AWAY`; the client is
  responsible for reconnecting and explicitly reacquiring authority.
- The supervisor records only generation/artifact identity and process outcome.
  It never receives a business lease and never declares a client reattached on
  its own.

Request and task semantics:

- Tasks continue in the task host across the generation boundary. Their process
  identities and output streams are not recreated.
- An individual request whose outcome crosses the handoff and was not
  checkpointed resolves as `Unknown`; it is never silently retried.
- New business requests are admitted only after store-lock revalidation and
  task-host attachment. The client may show a reconnecting state while tasks
  continue in the background.

## 10. Local, remote and external adapters

| Concern | Managed local | Managed remote | External attach |
| --- | --- | --- | --- |
| Bootstrap | User-authorized local installation/service registration | Reviewed SSH destination, artifact and action preview | None |
| Management channel | Owner-only local socket | First init: SSH; normal: paired management QUIC with mTLS | Owner tool or explicit grant |
| Admin endpoint | Not applicable | Separate UDP port/ALPN, feature-gated, deployment operations only | External owner's concern |
| Supervisor lifetime | Platform user service, independent of UI | Target's platform user service | External owner's concern |
| Task-host lifetime | Supervisor-owned, independent of UI and daemon generations | Same on target | External owner's concern |
| Business transport | Private local Unix lane | QUIC direct; SSH is first-init only | Explicit supported lane |
| Data/config expansion | On local host | On remote host | Advertised/owner-configured |
| Update executor | Local supervisor + task host | Same supervisor + task host on target | Owner tool, or explicitly delegated controller |
| Disconnect behavior | Worker continues by policy | Worker continues; transport loss is not process death | Never infer shutdown rights |

First SSH initialization reuses the existing plan's verified host keys, structured
stdin, pinned artifacts and credential enrollment. After initialization, normal
management and updates use the paired management QUIC endpoint; no SSH process is
part of that path. Do not concatenate user-controlled paths/tokens into shell command
text. A management retry must not blindly rerun an unknown install/update action.
Fetch the original journaled operation.

Direct remote connections use the QUIC identity/enrollment design in
[11-10](../11-10-quic-direct-remote/design.md). SSH never tunnels application
traffic and does not replace application authentication. Remote host
contact/installation still needs a concrete reviewed destination and
authorization; writing this proposal performs none. A client that holds only a
pairing code has business access but no deployment/update authority.

Adoption is explicit: inspect external installation/provenance, verify authority,
preview its current store and service owner, safely transition supervision, then
persist the binding. This applies equally to a remote external daemon with only
partial delegated rights: retain its existing service owner and deny operations
outside that grant. If an existing service owns the process, integrate with it
or require the owner to release it; do not start competing supervisors.

## 11. Repository seams and incremental migration

Proposed placement, consistent with file-name module registration:

- `crates/daemon-manager/`: the no-GPUI external interface and client-side state,
  policy, planning and observation. Depend only on lower protocol/transport/model
  modules; **never depend on the `octarium-client` application package**. That
  application will consume the manager, so importing its `RemoteClient` here
  would create a package dependency cycle even with default features disabled.
  Accept a small injected business connector/probe interface, with associated
  connection/factory types supplied by the application adapter. Callers still
  use the same manager interface; the manager does not construct business DTOs.
- `apps/octarium-supervisor/`: host deployment executor and journal; no UI or
  agent execution rules. Add the feature-gated paired management QUIC endpoint and
  management credential/allowlist state; keep it deployment-only. Share an internal
  management model/codec only where both sides need it; do not put process policy in
  byte transport.
- `apps/octarium-task-host/` (name provisional): long-lived PTY/agent child
  custody and bounded event buffers. Private daemon protocol only; no store, no
  client protocol and no network listener.
- Existing `apps/octarium-daemon/`: add management-authenticated readiness and
  drain/checkpoint hooks while retaining business-store ownership; reattach to
  the task host after handoff.
- `apps/octarium-client/src/app/startup/remote.rs`: consume manager connection;
  remove file-existence/spawn policy from this call site.
- `apps/octarium-client/src/ipc/control.rs`: keep business control; remove the
  production `LocalDaemon` spawn/kill path. Test fixtures may keep an explicit
  child adapter, but production process ownership belongs to the supervisor.
- `apps/octarium-client/src/ipc/admin.rs`: paired management QUIC connection,
  `RemoteAdminProfile`, management credential references and automatic re-pairing.
  It never stores or invokes an SSH key for normal management.
- Provide the injected connector in the client integration module. Route initial
  connection, `ClientControl` control-lane reconnect and workspace lane creation
  in `src/ipc/workspace_client.rs` / `src/ipc/backend.rs` through its authenticated
  connection factory. Those paths currently assume Unix transport/local tokens;
  an initial SSH connection alone does not make later lanes remote-capable.
  Each new lane must preserve the bound node/backend identity and its own
  application authentication. Preserve per-connection request/cancel authority.
- Platform, first-init SSH and paired admin adapters implement the management seam.
  Do not preemptively reorganize all remote client or store code to introduce them.

Suggested delivery order:

1. **M1, local lifecycle:** stable profiles, authority distinction, read-only
   diagnostics, stale-socket classification, serialized start, authenticated
   readiness, recorded child exits and startup integration. An isolated child
   adapter can prove these contracts but is not persistent service acceptance.
2. **M2, persistence of supervision:** macOS/Linux user-service integration,
   surviving UI exit, supervisor restart reconciliation and crash budget.
   Expose "managed persistent" only once this gate passes.
3. **M3, local hot update:** task-host extraction, immutable artifact staging,
   independent management compatibility, generation handoff, client reattach,
   journal/activation/rollback and migration gates. Idle-only restart remains
   the fallback when task custody cannot be preserved.
4. **M4, external adoption/delegation:** attach-only behavior first; explicit
   limited adoption workflow, revocation and owner-service interoperability.
5. **M5, remote:** reuse the QUIC-direct plan
   ([11-10](../11-10-quic-direct-remote/design.md)) for business and paired
   management, and the SSH plan for first initialization only, with the same host
   controller, remote paths and journals; isolated-host first-init/auto-pair/update/
   reconnect evidence.

M1 must leave the interface ready for all authority/location combinations, but
must not advertise first SSH initialization or paired remote administration before
their prerequisites pass. An emergency stale-socket repair alone is not completion
of this plan.

## 12. Acceptance gates

Exercise callers and tests through the same manager interface. Keep managed
nodes, stores and external processes isolated; never stop a developer's daemon.

- [ ] Missing socket: first connection starts exactly one authorized worker.
- [ ] Refused stale socket: recovery works even though the pathname exists.
- [ ] Two UIs start together: one store owner; both get the same ready backend.
- [ ] Permission/authentication/identity errors: no unlink, spawn takeover or kill.
- [ ] Busy store with unavailable endpoint: actionable blocked state, not a
      second writer or a stale-PID signal.
- [ ] Short-lived daemon/start failure: original exit/stderr and phase visible;
      no misleading ready state or infinite restart loop.
- [ ] UI exits/reopens and supervisor restarts: policy-consistent lifetime and
      safe reconciliation, including an orphan worker.
- [ ] Attach-only local/remote profiles: no unauthorized process or file changes.
- [ ] Profile edit/revocation/remote identity change: rejected or explicitly
      rebound; no cross-backend view-state or command authority leakage.
- [ ] Management-only, business-only and partially delegated remote external
      profiles: neither credential scope silently grants the other; existing
      service ownership and headless/logged-out host constraints are respected.
- [ ] Unknown mutation outcome and new daemon incarnation: no prompt/settings/
      file-write replay; observation and draft recovery are independently tested.
- [ ] Active session or second client races an update: the old generation
      fences new writes, the task host keeps PTY/agent children alive, and the
      successor takes over without a duplicate store writer.
- [ ] Hot generation handoff: a live PTY and a live agent run keep their process
      identities and continue producing output across the daemon swap; the
      client reconnects, reacquires leases and resubscribes from cursors.
- [ ] Business-blind supervisor: its management surface accepts only deployment
      operations, never business operations; it does not open the store, read
      session/PTY data or speak the task-host protocol.
- [ ] First-initialization-only SSH: after the initial administrator is enrolled,
      SSH is disabled and status, artifact stage, update, rollback and admin pairing
      still work over the paired management QUIC endpoint.
- [ ] Management authority separation: a business certificate or business pairing
      code is refused by the admin endpoint; a lost management credential requires
      explicit break-glass recovery and never silently reopens SSH.
- [ ] Supervisor self-update: staged over the paired admin channel, does not require
      routine SSH and never replaces the executable serving the transaction.
- [ ] Failed successor before store commit: the old generation resumes, the task
      host reattaches it, no task is killed and no second writer is admitted.
- [ ] No task host or incompatible migration: the update is reported blocked or
      idle-only; it never silently kills live work or claims uninterrupted tasks.
- [ ] Interrupted download/activation/controller: one recoverable journaled
      update, no duplicate installation or inconsistent active pointer.
- [ ] Failed candidate readiness: compatible rollback works; incompatible or
      post-write rollback is blocked without destructive snapshot restoration.
      Quarantine fences hooks/autonomous writers too; an external store-lock
      winner during handover invalidates stale recovery preconditions.
- [ ] Standalone/UI/remote managed paths and overrides: exact store/session
      identity retained; long socket paths and aliased roots fail safely.
- [ ] Actual macOS/Linux service lifetime and actual isolated first SSH
      initialization, auto-pair, reconnect, update and rollback are tested beyond
      fake process adapters.
- [ ] Real installed agent: repeated prompts, UI disconnect/reconnect,
      persistence/restart and update refusal while active; native window
      interaction remains a separate acceptance scope.

## 13. Decisions before implementation

Review these defaults rather than treating them as already approved:

1. Ship the dedicated host supervisor, platform user-service scope and first
   supported OS/architecture matrix; establish its independent upgrade path.
2. Accept on-demand start + survive UI exit, versus an explicit login-start
   option. Define resource limits and restart budget before automatic recovery.
3. Accept hot generation handoff with a task host as the target. Idle-only
   restart is the fallback when the task host is absent or a migration cannot
   preserve live work. Define the exact explicit-interruption UX separately;
   never infer consent from an update request.
4. Establish release signing/trust roots, development trust and management
   credential enrollment/revocation before enabling unattended installation.
5. Define permitted legacy-store adoption/migration. Preserve old directories
   and externally managed services until a separately confirmed plan acts.
6. Accept a resident, business-blind supervisor. Do not reintroduce one-shot
   lifecycle logic into the client or shell scripts; platform services and the
   first SSH flow are thin adapters around the same Rust management core.
7. Accept SSH only for first initialization. Normal management and upgrades use the
   paired management QUIC endpoint with a management certificate. Define the
   endpoint/firewall, management roles and break-glass recovery before enabling
   remote administration.

## Related plans and contracts

- [QUIC-direct remote](../11-10-quic-direct-remote/design.md): remote QUIC business
  and management planes, SSH first-initialization channel and client reattach
  semantics.
- [First-initialization SSH](../11-10-quic-direct-remote/tasks/03-first-init-ssh.md).
- [Paired management QUIC](../11-10-quic-direct-remote/tasks/04-paired-admin.md).
- [Task host and hot generation handoff](../11-10-quic-direct-remote/tasks/07-task-host-hot-update.md).
- [Protocol contract](../11-10-quic-direct-remote/tasks/01-protocol-contract.md).
- [Runtime dependency composition](../../spec/architecture/runtime-dependency-composition-contract.md).
- [Client preference persistence](../../spec/workspace/client-preference-persistence-contract.md).
- [Paths owner](../../../crates/paths/README.md),
  [client owner](../../../apps/octarium-client/README.md),
  [daemon owner](../../../apps/octarium-daemon/README.md).
