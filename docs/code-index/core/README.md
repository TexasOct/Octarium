# Core services and shared models

[All code indexes](../README.md)

[Cross-crate flows](../flows.md) · [Scoped verification](../verification.md) · [Architecture contracts](../../spec/architecture/README.md)

Start here for the headless model, typed service API, local implementation,
Pi integration, localization or shared test fixtures. Each crate page routes to
its manifest, facade, meaningful module groups, contracts and validation seams.

| Package | Read when changing | Crate index |
| --- | --- | --- |
| `minipi-agent-protocol` | Neutral profile/registration, runtime, catalog and optional ports | [agent](../../../crates/agent-protocol/README.md) |
| `minipi-agents` | Agent directory: registrations, durable session bindings, project/session settings and composite catalogs | [agents](../../../crates/agents/README.md) |
| `minipi-api` | Typed commands, queries, identities, admission or observer delivery | [api](../../../crates/api/README.md) |
| `minipi-client` | Client connection: opening handshake, typed frame exchange under negotiated bounds | [client](../../../apps/minipi-client/README.md) |
| `minipi-codex` | Native App Server, opaque native thread identities/public resume, bounded protocol/process controls; Desktop-registered with external-provider/native UI acceptance still open | [codex](../../../crates/codex/README.md) |
| `minipi-acp` | Official ACP SDK connection, shared domain stream projection and experimental Codex ACP runtime registration | [acp](../../../crates/acp/README.md) |
| `minipi-backend` | Terminal execution: PTY and terminal agent lifecycle; scheduled for deletion | [backend](../../../crates/backend/README.md) |
| `minipi-domain` | Neutral values, conversation projection, workspace identities or preferences | [domain](../../../crates/domain/README.md) |
| `minipi-git` | Installed-Git inspection, explicit local mutations, commit manifests and patches | [git](../../../crates/git/README.md) |
| `minipi-host` | Local composition: `LocalBackendOwner`, workspace acquisition/admission, execution reservations, rebind and shutdown | [host](../../../crates/host/README.md) |
| `minipi-i18n` | Typed UI copy, Fluent catalogs, formatting or fallback diagnostics | [i18n](../../../crates/i18n/README.md) |
| `minipi-logging` | Independent safe logging, paired storage, temporary diagnostics or capture health | [logging](../../../crates/logging/README.md) |
| `minipi-pi` | JSONL/RPC, subprocess ownership, saved history or session-free SDK discovery | [pi](../../../crates/pi/README.md) |
| `minipi-protocol` | Remote wire envelope, frame bounds, limit negotiation or opening handshake | [protocol](../../../crates/protocol/README.md) |
| `minipi-service` | Local service state machine: dispatch, ownership queue, opening, release, permissions or inspection | [service](../../../crates/service/README.md) |
| `minipi-sessions` | Retained session projection, runtime host, scheduling, queue custody or session log inventory | [sessions](../../../crates/sessions/README.md) |
| `minipi-store` | Metadata/draft persistence, workspace registry or contained workspace files | [store](../../../crates/store/README.md) |
| `minipi-telemetry` | Backend evidence: event specs, field inventory and request/service log contexts | [telemetry](../../../crates/telemetry/README.md) |
| `minipi-test-support` | Cross-crate Backend fixtures, summary builders, performance observations or optional UI setup | [test-support](../../../crates/test-support/README.md) |
| `minipi-transport` | Frame transport trait, bounded memory duplex or connect/accept handshake driver | [transport](../../../crates/transport/README.md) |

## Routes across crates

| Change | First route | Follow-through |
| --- | --- | --- |
| Add a typed service operation | [API vocabulary](../../../crates/api/README.md#module-routes) | [Service dispatch and original completions](../../../crates/service/README.md#module-routes) |
| Decode a Pi event into retained conversation state | [Pi protocol](../../../crates/pi/README.md#module-routes) | [Domain projection](../../../crates/domain/README.md#module-routes), then [Sessions resource routing](../../../crates/sessions/README.md#module-routes) |
| Restore a saved session without starting Pi | [Pi saved history](../../../crates/pi/README.md#module-routes) | [Service opening and preview](../../../crates/service/README.md#module-routes) |
| Change a persisted preference | [Domain settings](../../../crates/domain/README.md#module-routes) | [Backend client writer](../../../crates/backend/README.md#files-persistence-and-workspaces), then [i18n](../../../crates/i18n/README.md) for localized presentation |
| Change a workspace or dock identity | [Domain workspace](../../../crates/domain/README.md#module-routes) | [Backend validation and host ownership](../../../crates/backend/README.md) |
| Reuse a fixture across feature crates | [Shared test support](../../../crates/test-support/README.md) | Keep private helpers in their current crate/test tree |

## Authority and status

The [workspace manifest](../../../Cargo.toml) and current Rust declarations are
the package/module inventory. The [ownership contract](../../spec/architecture/directory-structure.md)
defines dependency boundaries; its earlier package counts are historical.
Domain, API, Pi, Backend, i18n and logging remain headless. Logging is independent
of those business owners and has not yet replaced their application emitters.
Shared test support has a
headless default and an explicitly selected `ui` feature for consumer tests.

The [sessions crate](../../../crates/sessions/README.md) owns retained headless
session resources; the typed Backend composes it and
[Sessions](../../../crates/ui-sessions/README.md) keeps separate client presentation.
Follow the specific facade and caller before changing execution or close ownership.
[Legacy continuation](../../spec/sessions/legacy-session-continuation-contract.md)
is historical and superseded for typed continuation by the successor contracts
linked on the crate pages. For implemented workspace selection retention, follow
[current B3 status](../../plans/current-status.md#后端当前完成到哪里),
[application residents](../../../crates/ui-app/src/app/navigation.rs) and
[desktop retained selection](../../../apps/minipi-desktop/src/app/startup/navigation.rs).
The [workspace-switch contract](../../spec/workspace/workspace-switch-contract.md)
records the older proposal and stop-before-mount/rebind evidence; its pending-policy
wording predates the implemented selection route.

These pages describe source presence and navigation, not acceptance. Contracts
retain their own bounded evidence, planned work and native/provider/UI limits.
The [contract index](../../spec/README.md) and
[test organization](../../spec/engineering/testing-guidelines.md) provide further routes.
The [root README](../../../README.md) is command authority; crate pages show
package-scoped forms of those checks. Documentation-only index validation does
not execute or accept the Rust, Node or native behavior described there.
