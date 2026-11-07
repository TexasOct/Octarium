# Unified daemon management

Status: **local M1 implemented**; platform services, safe stop/update/adoption
and remote management remain future work. Remote implementation is deferred.

The unified entrypoint is `crates/daemon-manager`; the independent local host
is `apps/octarium-supervisor`. Client startup, new control lanes and workspace
replacement share the injected connector and persisted backend binding.
Managed local starts recover missing/refused endpoints; attach-only profiles
never start, stop or adopt external processes. Business mutations are not replayed.

Implemented acceptance: unit/security regressions, real concurrent startup,
stale socket recovery, owned-worker crash diagnostics, exact workspace/service
replacement and persisted crash-loop protection. Packaging includes all three
executables. M1 survives UI exit, not logout/reboot. Stop/update/rollback plans
are explicitly blocked until an atomic backend drain/checkpoint contract exists.
See the [manager README](../../../crates/daemon-manager/README.md) for checks.

The remaining sections retain the broader target design; descriptions of
platform services, remote hosts and update transactions are not delivery claims.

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
2. **Managed remote:** installed and started on a selected host through an
   authenticated management channel, initially SSH bootstrap.
3. **External attach:** already started by a user, script, administrator or
   another product. It can be local or remote.
4. **Delegated external management:** an external owner explicitly grants a
   limited set of management operations. Reachability alone never grants them.

"External" describes authority/provenance, not a network transport.

Proposed product defaults:

- Keep the daemon running when the last UI disconnects; no implicit stop at UI
  shutdown. Explicit idle-stop can be a separate opt-in deployment policy.
- Start managed deployments on demand; login/autostart is opt-in.
- Prefer safety over unattended updates while agent execution is active.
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
| Daemon instance | One running business daemon; existing `ServiceId` identifies its backend incarnation |
| Artifact | An immutable executable bundle identified by build identity, target and content digest |
| Update plan | An expiring, authority-bound description of an intended deployment change and its preconditions |

Keep identities distinct:

- `ProfileId` is a local stable reference. Editing an address does not silently
  accept another backend.
- `NodeId` is a pinned management identity. SSH hostname and socket path are
  locators, not identities.
- `DeploymentId` identifies one installation slot on that node. It binds the
  configured store to the expected existing `BackendId` after initial creation.
- Existing `BackendId` belongs to durable backend state; existing `ServiceId`
  adds its process incarnation. A restart changes incarnation, not backend.
- A process-control handle is issued by the host supervisor. Never authorize
  stop/kill from a stale PID file, a reused PID, or a client-supplied PID alone.

A valid first contact may establish a new binding only through the profile's
explicit creation/enrollment flow. Rebinding to another store is a separate
confirmed change, not reconnection.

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
  +---- VerifiedRemoteChannel -----+--> NodeSupervisor
                                        | management journal / deployment lock
                                        | platform process adapter
                                        v
                                  octarium-daemon
                                        | existing StoreLock
                                        | existing host + activation/store
                                        v
                                  authoritative business data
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

Updating the supervisor itself is a separate installer/platform-service action,
with its own compatibility and restart plan. Business-daemon update must not
replace the executable currently executing its management transaction.

### Existing modules remain focused

- Protocol/framing and local/TLS transport carry bytes and authenticated lanes.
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
Remote bootstrap uses verified OpenSSH host identity and explicit trust; later
management/application channels authenticate the enrolled application identity.
SSH access is not authorization to an arbitrary daemon endpoint. Management
rights and business-API rights use separate credential scopes: management access
cannot be exchanged silently for a workspace or business token. Enrollment must
establish each needed scope explicitly, including for attach-only or partly
delegated installations. If one scope is absent/revoked, only its operations
fail; management diagnostics must remain usable when business wire is
incompatible. Store credential references in profiles, not secrets. Do not copy
native agent keys or forward a private SSH agent as part of deployment.

## 6. State, health and error model

Expose separate dimensions rather than one ambiguous `connected` flag:

- **Reachability:** unknown, reachable, unavailable, authentication denied.
- **Runtime:** unknown, stopped, starting, ready, draining, failed, crash-loop.
- **Compatibility:** unknown, compatible, business upgrade required, management
  upgrade required, unsupported artifact/platform.
- **Change:** idle, planned, staging, awaiting idle, stopping, activating,
  validating, rolling back, blocked.
- **Authority:** explicit permitted operations and the reason others are denied.

A lost SSH tunnel means the link is unavailable; it does not prove the remote
runtime stopped. Re-establishing a management connection starts by reconciling the
journal and authenticated runtime identity, not issuing another start/update.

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
   `crates/transport/src/unix.rs` bind and drop paths: the listener may unlink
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
writes. Profiles contain endpoint/transport, expected node/deployment/backend,
management policy, credential references and update preference.

Scope layouts, drafts and other view state by the appropriate existing backend
and workspace identities, not just display name or mutable address. Do not mix
profile persistence with business project registration.

### Host-owned deployment state

Proposed additions under the target user's `.octarium` installation root:

```text
manager/                    node identity references, deployment records, journals
releases/<artifact-id>/     verified immutable daemon bundles
run/manager.sock            private local management endpoint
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

This is restart-based updating, not hot process migration. Current runtime
processes cannot be promised to survive a daemon restart; saved history recovery
is different from preserving a live tool, PTY or exactly-once provider action.

## 10. Local, remote and external adapters

| Concern | Managed local | Managed remote | External attach |
| --- | --- | --- | --- |
| Bootstrap | User-authorized local installation/service registration | Reviewed SSH destination, artifact and action preview | None |
| Supervisor lifetime | Platform user service, independent of UI | Target's platform user service | External owner's concern |
| Business transport | Private local lane | Existing remote TLS plan; SSH loopback tunnel optional | Explicit supported lane |
| Data/config expansion | On local host | On remote host | Advertised/owner-configured |
| Update executor | Local node supervisor | Same supervisor on target | Owner tool, or explicitly delegated controller |
| Disconnect behavior | Worker continues by policy | Worker continues; tunnel loss not process death | Never infer shutdown rights |

SSH bootstrap reuses the existing plan's verified host keys, structured stdin,
pinned artifacts and credential enrollment. Do not concatenate user-controlled
paths/tokens into shell command text. A management retry must not blindly rerun
an unknown install/update action. Fetch the original journaled operation.

Direct remote connections use the existing TLS identity/enrollment design; an
SSH tunnel does not replace application authentication. Ordinary SSH forwarding
is TCP, not QUIC. Remote host contact/installation still needs a concrete reviewed
destination and authorization; writing this proposal performs none.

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
  agent execution rules. Share an internal management model/codec only where
  both sides need it; do not put process policy in byte transport.
- Existing `apps/octarium-daemon/`: add management-authenticated readiness and
  drain/checkpoint hooks while retaining business-store ownership.
- `apps/octarium-client/src/app/startup/remote.rs`: consume manager connection;
  remove file-existence/spawn policy from this call site.
- `apps/octarium-client/src/ipc/control.rs`: keep business control and existing
  child fixture helpers; production process ownership moves to management.
- Provide the injected connector in the client integration module. Route initial
  connection, `ClientControl` control-lane reconnect and workspace lane creation
  in `src/ipc/workspace_client.rs` / `src/ipc/backend.rs` through its authenticated
  connection factory. Those paths currently assume Unix transport/local tokens;
  an initial SSH connection alone does not make later lanes remote-capable.
  Each new lane must preserve the bound node/backend identity and its own
  application authentication. Preserve per-connection request/cancel authority.
- Platform and SSH adapters implement the management seam. Do not preemptively
  reorganize all remote client or store code to introduce them.

Suggested delivery order:

1. **M1, local lifecycle:** stable profiles, authority distinction, read-only
   diagnostics, stale-socket classification, serialized start, authenticated
   readiness, recorded child exits and startup integration. An isolated child
   adapter can prove these contracts but is not persistent service acceptance.
2. **M2, persistence of supervision:** macOS/Linux user-service integration,
   surviving UI exit, supervisor restart reconciliation and crash budget.
   Expose "managed persistent" only once this gate passes.
3. **M3, local safe update:** immutable artifact staging, independent management
   compatibility, drain/journal/activation/rollback and migration gates.
4. **M4, external adoption/delegation:** attach-only behavior first; explicit
   limited adoption workflow, revocation and owner-service interoperability.
5. **M5, remote:** reuse TCP/TLS + SSH plans with the same host controller,
   remote paths and journals; isolated-host install/update/reconnect evidence.

M1 must leave the interface ready for all authority/location combinations, but
must not advertise SSH deployment before its prerequisites pass. An emergency
stale-socket repair alone is not completion of this plan.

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
- [ ] Active session or second client races an update: drain lease fences new
      writes and idle-only policy does not silently interrupt work.
- [ ] Interrupted download/activation/controller: one recoverable journaled
      update, no duplicate installation or inconsistent active pointer.
- [ ] Failed candidate readiness: compatible rollback works; incompatible or
      post-write rollback is blocked without destructive snapshot restoration.
      Quarantine fences hooks/autonomous writers too; an external store-lock
      winner during handover invalidates stale recovery preconditions.
- [ ] Standalone/UI/remote managed paths and overrides: exact store/session
      identity retained; long socket paths and aliased roots fail safely.
- [ ] Actual macOS/Linux service lifetime and actual isolated SSH install,
      reconnect, update and rollback are tested beyond fake process adapters.
- [ ] Real installed agent: repeated prompts, UI disconnect/reconnect,
      persistence/restart and update refusal while active; native window
      interaction remains a separate acceptance scope.

## 13. Decisions before implementation

Review these defaults rather than treating them as already approved:

1. Ship the dedicated host supervisor, platform user-service scope and first
   supported OS/architecture matrix; establish its independent upgrade path.
2. Accept on-demand start + survive UI exit, versus an explicit login-start
   option. Define resource limits and restart budget before automatic recovery.
3. Accept idle-only updates by default and the exact explicit-interruption UX;
   do not promise live execution survives restart.
4. Establish release signing/trust roots, development trust and management
   credential enrollment/revocation before enabling unattended installation.
5. Define permitted legacy-store adoption/migration. Preserve old directories
   and externally managed services until a separately confirmed plan acts.

## Related plans and contracts

- [SSH bootstrap design](../10-04-ssh-host-bootstrap/design.md) and
  [requirements](../10-04-ssh-host-bootstrap/prd.md).
- [TCP/TLS remote host](../10-04-implement-remote-tcp-host/design.md).
- [Runtime dependency composition](../../spec/architecture/runtime-dependency-composition-contract.md).
- [Client preference persistence](../../spec/workspace/client-preference-persistence-contract.md).
- [Paths owner](../../../crates/paths/README.md),
  [client owner](../../../apps/octarium-client/README.md),
  [daemon owner](../../../apps/octarium-daemon/README.md).
