# Modular logic, UI and Agent drivers — planning supplement, 2026-10-15

> Migrated legacy reference from the deleted `10-04-workspace-remote-refactor`
> task. It is historical and not an active task or implementation authorization.

This preserves the current architecture discussion during task maintenance.
It is a proposal for further planning, not authorization to implement new crates
or a replacement for the existing Backend task's accepted scope. Remote protocol,
TCP/TLS, QUIC and SSH work remain unimplemented planning children.

## Current baseline

The root workspace currently has seven packages: `octarium-desktop`, `octarium-api`,
`octarium-domain`, `octarium-pi`, `octarium-backend`, `octarium-i18n` and `octarium-ui`.
The shipping binary remains `octarium-ui`. The original six-package extraction
is archived with qualified structural/automated acceptance and unverified native
AC-W1/AC-W6. Backend extraction is still in progress.

Concrete boundary evidence from the architecture investigation:

- `backend/src/sessions/service/adapter.rs` still exposes Pi-specific
  selection, extension response and event types through `RuntimeAdapter`.
- `app/backend_host.rs` and `app/backend_host/runtime_dependencies.rs` already
  compose the Backend runtime owner. A new driver seam must preserve that owner,
  its injected policy, exact release and shared-adapter lifetime.
- `api/src/commands.rs` exposes Pi-style steering/follow-up semantics;
  `domain/src/session/message.rs` contains a Pi assistant label.
- `pi/src/process/supervisor.rs` owns Pi RPC launch and
  `pi/src/history/saved.rs` reads Pi JSONL history.
- Session UI still consumes Pi types; Files UI consumes concrete WorkspaceService
  and DraftStore. Cross-directory inherent `impl AppView` blocks cannot simply
  become implementations of a foreign crate's type after extraction.
- Backend client-store activation, workspace membership and client references
  have joint persistence constraints. Splitting modules must preserve these
  transactions rather than introduce independently committed state.

## Proposed local package responsibilities

The proposal covers business logic and Backend as well as UI. This is a target
responsibility map, not a demand to create every package in one batch.

| Package | Ownership |
| --- | --- |
| `octarium-domain` | Shared neutral identities and data, no GPUI or Agent protocol |
| `octarium-api` | Client-facing Backend commands, queries, snapshots and receipts |
| `octarium-agent-api` | Agent factory/connection/session contracts, capabilities, events and host requests |
| `octarium-sessions` | Session bindings, turns, delivery, application queue, projection, history coordination and recovery |
| `octarium-files` | Contained file operations, revisions and business rules |
| `octarium-workspaces` | Workspace/project rules, membership and resource relationships |
| `octarium-storage` | Versioned durable formats, migration, atomic activation and storage adapters |
| `octarium-terminal` | Headless PTY ownership and lifecycle |
| `octarium-backend` | Application admission, service assembly, subscriptions and cross-module release/persistence coordination |
| `octarium-pi` | First concrete Agent driver, Pi native history, RPC and extension integration |
| `octarium-i18n` | Typed labels and shipping catalogs |
| `octarium-ui` | Shared GPUI components, theme, assets and UI utilities |
| `octarium-sessions-ui` | Session/Stream/composer and session-owned auxiliary views |
| `octarium-files-ui` | File editor/preview views and retained editor state |
| `octarium-workspace-ui` | Workspace presentation, navigator and Dock integration |
| `octarium-desktop` | App bootstrap, shell/settings and concrete driver/Backend composition |

These are 16 local packages including existing ones. `octarium-agent-acp` and
`octarium-agent-codex` are optional concrete driver proposals, chosen only when
needed. Existing remote proposals (`octarium-server`, `octarium-protocol`,
`octarium-transport`, `octarium-client`, `octarium-ssh`) remain separate later scope.
Use `foo.rs` plus `foo/`, with `lib.rs` and `main.rs` as roots.

## Agent contract decisions to carry forward

Agent choice and model choice are distinct. A session first binds to an Agent
profile, then selects models/options supported by that Agent. The application
API and Agent driver API are different boundaries:

```text
UI -> octarium-api -> Backend -> octarium-sessions -> octarium-agent-api
                                                     ^
                                          Pi / ACP / Codex drivers
desktop or headless host registers concrete drivers and supplies storage adapters
```

- Distinguish DriverId, AgentProfileId, application SessionId, opaque
  NativeSessionRef, TurnId and RuntimeLease. Drivers interpret native references.
- Model one connection/process serving multiple sessions when supported;
  releasing one session must not kill a shared process used by another.
- Capabilities describe both support and current availability. Model/Thinking,
  images, resume, native queues, steering, approval, extensions and subagents
  are optional. Distinguish an application pending queue from a native queue.
- Normalize messages, content blocks, tool progress, usage, completion and
  interactive requests at the driver boundary. Preserve source provenance and
  native diagnostic payloads without requiring UI protocol parsing.
- Preserve Agent-owned execution and native history. Application projections or
  copied chat messages cannot reconstruct arbitrary native sessions.
- Distinguish local admission, dispatch, native acceptance, terminal outcome and
  uncertainty. Disconnect cannot authorize resending possibly accepted input.
- Keep interrupt, cancellation, session closure and connection/process disposal
  separate. Approval replies retain exact request identity, choices and scope.
- Capability is not permission: host file/terminal callbacks still require
  scoped authorization and the current resource owner.
- Default to a fixed Agent binding per session. Cross-Agent handoff creates a
  linked new session using explicit summary/messages/files, without replacing
  native history or silently replaying prior commands.

## Proposed sequence and unresolved choices

1. Review neutral identity/event/capability contracts and compatibility mappings.
2. Adapt Pi to the contract while preserving current behavior and runtime owner.
3. Choose and integrate one real second Agent; validate recovery, interruption,
   approval, disconnect uncertainty and shared-connection disposal.
4. Refine the contract from both drivers, then extract Sessions and the other
   logic modules in compiling increments.
5. Extract feature UI crates after their public handles and type owners exist.
6. Refresh remote children against the accepted application API and driver model.

The second Agent is not selected. ACP is a protocol that may serve several Agent
products; a concrete ACP Agent would still need selection. Codex app-server is
another candidate. Re-read current authoritative schemas before implementation:
the earlier investigation used ACP initialization/session setup and Codex
app-server documentation, not a pinned dependency contract for future code.

The whole target graph, public traits, persistence compatibility and exact
source/test ownership need review before this proposal changes an implementation
lease. Do not infer that the original B2/B3/B4/B5 acceptance is complete.
