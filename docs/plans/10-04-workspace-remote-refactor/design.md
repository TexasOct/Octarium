# Workspace and remote-host architecture

## Current planning checkpoint — 2026-10-15

The live workspace has seven packages; structural extraction is archived with
native gaps, Backend extraction is in progress, and the four remote children
remain planning. The original trees and baseline paragraphs below are historical
phase proposals. For the updated logic/UI split and Agent driver direction, read
[the planning supplement](research/modular-multi-agent-direction.md). It supersedes
the old later-tree responsibility map for discussion, without approving new code
or changing existing acceptance criteria. Published registry GPUI remains the
accepted dependency source; historical vendor observations are not instructions.

## Baseline clarification, 2026-10-06

The accepted dependency source is published registry GPUI Base 0.7.0. Cargo.toml and Cargo.lock remain protected; this maintenance pass does not authorize a dependency-source change, override or vendor restoration. The vendor trees and patch observations below describe an earlier source snapshot. They are not the current implementation baseline. Refresh A0 from the accepted live sources and retain registry resolution before any workspace move.

The parent and six children remain planning. F0-G belongs to parent integration acceptance, so no seventh child is missing. Planned commands and future dispatch tables are not completed verification evidence. Current UI acceptance uses Rust/GPUI production TestPlatform windows; historical native plans do not establish OS delivery or authorize desktop operations in this maintenance pass.

## Phase boundaries

Phase A is a structural six-package workspace extraction. Preserve existing GPUI/runtime ownership and local persisted data. Phase B introduces headless service ownership and capability UI crates. Phase C develops the network protocol, server and client. Phase D adds QUIC conformance and SSH host setup.

This staging keeps crate moves separate from process-lifetime and remote-policy changes. GPUI Kit capability guidance is retained inside UI modules first; capability crates are extracted only after their service/lifetime interfaces are explicit.

## First-stage target tree

Unexpanded directories retain their current cohesive children and tests. Module entry files replace owned `mod.rs` files recursively; no vendor or generated source is renamed.

```text
minipi-ui/
├── Cargo.toml                       # virtual workspace, shared dependencies
├── Cargo.lock
├── AGENTS.md
├── .trellis/
├── vendor/
│   └── gpui-base/                  # retain if present in accepted baseline
├── apps/
│   └── minipi-desktop/
│       ├── Cargo.toml              # package minipi-desktop, binary minipi-ui
│       ├── examples/
│       │   └── markdown-native-fixture.rs
│       └── src/
│           └── main.rs
└── crates/
    ├── minipi-domain/
    │   ├── Cargo.toml
    │   └── src/
    │       ├── lib.rs
    │       ├── session.rs
    │       ├── session/
    │       ├── workspace.rs
    │       ├── workspace/
    │       ├── settings.rs
    │       └── settings/
    │           ├── locale.rs
    │           ├── appearance.rs
    │           └── theme_preset.rs
    ├── minipi-pi/
    │   ├── Cargo.toml
    │   ├── src/
    │   │   ├── lib.rs
    │   │   ├── activity.rs
    │   │   ├── protocol.rs
    │   │   ├── protocol/
    │   │   ├── process.rs
    │   │   ├── process/
    │   │   ├── history.rs
    │   │   ├── history/
    │   │   ├── runtime.rs
    │   │   ├── offline.rs
    │   │   ├── offline-settings.mjs
    │   │   └── offline-settings.test.mjs
    │   └── tests/
    │       ├── domain_protocol.rs
    │       └── fixtures/
    │           └── pi_get_entries.json
    ├── minipi-backend/
    │   ├── Cargo.toml
    │   └── src/
    │       ├── lib.rs
    │       ├── app.rs
    │       ├── app/
    │       │   ├── config.rs
    │       │   └── services.rs
    │       ├── files.rs
    │       ├── files/
    │       ├── sessions.rs
    │       ├── sessions/
    │       ├── workspaces.rs
    │       ├── workspaces/
    │       ├── persistence.rs
    │       ├── persistence/
    │       ├── settings.rs
    │       └── settings/
    ├── minipi-i18n/
    │   ├── Cargo.toml
    │   ├── locales/
    │   │   ├── en-US.ftl
    │   │   └── zh-CN.ftl
    │   └── src/
    │       ├── lib.rs
    │       ├── catalog.rs
    │       ├── catalog/
    │       ├── diagnostics.rs
    │       ├── message.rs
    │       └── format.rs
    └── minipi-ui/
        ├── Cargo.toml
        ├── src/
        │   ├── lib.rs
        │   ├── app.rs
        │   ├── app/
        │   ├── theme.rs
        │   ├── theme/
        │   ├── ui.rs
        │   └── ui/
        │       ├── app.rs
        │       ├── app/
        │       ├── launch.rs
        │       ├── shell.rs
        │       ├── shell/
        │       ├── workspace.rs
        │       ├── workspace/
        │       ├── sessions.rs
        │       ├── sessions/
        │       ├── files.rs
        │       ├── files/
        │       ├── settings.rs
        │       ├── settings/
        │       ├── components.rs
        │       ├── components/
        │       ├── test_support.rs
        │       └── test_support/
        └── tests/
            ├── ui_architecture.rs
            └── fixtures/
                └── session_performance_fixture.rs
```

The refreshed checkout contains a root patch to `vendor/gpui-base`; the initial read did not. A0 refreshes this concurrent baseline again. Preserve the accepted live patch/contents and exclude the vendor package from workspace membership; if the accepted baseline no longer has that patch, do not recreate it from history. Dependency-source changes are outside structural extraction.

## First-stage ownership and graph

```text
desktop -> ui
ui -> backend, domain, pi, i18n
backend -> domain, pi
pi -> domain
i18n -> domain
domain -> no internal package
```

Files/persistence's current bidirectional module relationship stays inside backend. Existing domain projections stay in domain initially. `AppView`, session controllers, retained entities, runtime polling/start/stop workers, and workspace/native close orchestration remain in UI. Keep `crate::ui` as an internal ancestor so restricted visibility remains valid.

Extract appearance and theme-preset serialized identities into domain settings. Preserve defaults and wire names. GPUI palettes and operations remain in UI. Replace their foreign inherent methods with UI-owned helpers/extension traits rather than duplicate identities.

## Later target tree

Create these packages only when their child phase begins. This tree defines future responsibilities, not existing implementations.

```text
minipi-ui/
├── Cargo.toml
├── Cargo.lock
├── vendor/
│   └── gpui-base/                  # follows accepted dependency baseline
├── apps/
│   ├── minipi-desktop/
│   │   └── src/
│   │       ├── main.rs
│   │       ├── bootstrap.rs
│   │       ├── shell.rs
│   │       ├── shell/
│   │       ├── settings.rs
│   │       ├── settings/
│   │       ├── connection_profiles.rs
│   │       └── client_state.rs
│   └── minipi-server/
│       └── src/
│           ├── main.rs
│           ├── config.rs
│           ├── identity.rs
│           ├── acceptor.rs
│           ├── connection.rs
│           ├── connection/
│           ├── dispatcher.rs
│           ├── subscriptions.rs
│           └── shutdown.rs
└── crates/
    ├── minipi-domain/
    ├── minipi-pi/
    ├── minipi-i18n/
    ├── minipi-backend/
    │   └── src/
    │       ├── lib.rs
    │       ├── backend.rs
    │       ├── sessions.rs
    │       ├── sessions/
    │       ├── files.rs
    │       ├── files/
    │       ├── workspaces.rs
    │       ├── workspaces/
    │       ├── persistence.rs
    │       └── persistence/
    ├── minipi-api/
    │   └── src/
    │       ├── lib.rs
    │       ├── backend.rs
    │       ├── commands.rs
    │       ├── queries.rs
    │       ├── events.rs
    │       ├── snapshots.rs
    │       ├── capabilities.rs
    │       └── error.rs
    ├── minipi-protocol/
    │   ├── proto/
    │   │   └── v1/                  # if the proposed Protobuf encoding is adopted
    │   └── src/
    │       ├── lib.rs
    │       ├── frame.rs
    │       ├── codec.rs
    │       ├── version.rs
    │       └── mapping.rs
    ├── minipi-transport/
    │   └── src/
    │       ├── lib.rs
    │       ├── connection.rs
    │       ├── channel.rs
    │       ├── limits.rs
    │       ├── tcp.rs
    │       ├── tcp/
    │       │   ├── tls.rs
    │       │   ├── mux.rs
    │       │   └── data_connection.rs
    │       ├── quic.rs
    │       └── quic/
    ├── minipi-client/
    │   └── src/
    │       ├── lib.rs
    │       ├── backend.rs
    │       ├── requests.rs
    │       ├── events.rs
    │       └── reconnect.rs
    ├── minipi-ssh/
    │   └── src/
    │       ├── lib.rs
    │       ├── profile.rs
    │       ├── probe.rs
    │       ├── install.rs
    │       ├── credentials.rs
    │       ├── tunnel.rs
    │       └── diagnostics.rs
    ├── minipi-sessions-ui/
    │   └── src/
    │       ├── lib.rs
    │       ├── controller.rs
    │       ├── view_model.rs
    │       ├── views.rs
    │       ├── views/
    │       ├── commands.rs
    │       ├── dialogs.rs
    │       └── dialogs/
    ├── minipi-files-ui/
    │   └── src/
    │       ├── lib.rs
    │       ├── controller.rs
    │       ├── view_model.rs
    │       ├── drafts_store.rs
    │       ├── views.rs
    │       └── views/
    ├── minipi-workspace-ui/
    │   └── src/
    │       ├── lib.rs
    │       ├── workspace_view.rs
    │       ├── navigator.rs
    │       ├── dock.rs
    │       ├── dock/
    │       └── switch.rs
    └── minipi-ui/
        └── src/
            ├── lib.rs
            ├── components.rs
            ├── components/
            ├── theme.rs
            └── theme/
```

Every future package owns its own `Cargo.toml` and tests; manifests are omitted from the second tree for readability.

## Later boundaries and compatibility

UI features consume `minipi-api`, not concrete transport or Pi wire messages. Desktop composes LocalBackend or RemoteBackend. Backend owns execution and contained files; network adapters own connections/subscriptions. Server restart epochs and durable BackendId distinguish remote state from endpoint addresses.

Move client appearance, locale, dock, tabs, scroll, endpoint profiles, and unsubmitted editor drafts out of shared server records through a versioned metadata migration. Phase A preserves `UiStateV3`; Phase B owns its deliberate split.

TCP uses TLS 1.3 and application framing/multiplexing; bulk data uses separately authenticated TLS connections. QUIC maps the same messages to native streams and integrates TLS 1.3. Disable early application data initially. Request identity, bounded event replay, snapshot handoff, revisions, resync, and unknown outcomes belong to the application protocol.

SSH setup reuses verified OpenSSH host profiles/agent identities. It enrolls application credentials and supports loopback TCP forwarding. Standard SSH forwarding does not carry native QUIC/UDP. QUIC direct requires UDP reachability; both direct transports authenticate independently of SSH login.

## References

- `implement.md` and each child's `implement.md`: delivery waves, work-package prerequisites and acceptance barriers.
- `research/parallel-work-map.md`: scheduling evidence, shared-file ownership and dispatch/rollback contract.
- `research/current-source-map.md`: current source ownership, changed dependency baseline, and resource/test hazards.
- `research/remote-contracts.md`: proposed transport, authentication, recovery, and SSH boundaries.
- GPUI Kit coding guide: https://gpui-kit.com/docs/coding-guides/#organize-large-applications-by-capability
- Cargo workspaces: https://doc.rust-lang.org/cargo/reference/workspaces.html
- Rust module paths: https://doc.rust-lang.org/edition-guide/rust-2018/path-changes.html

## Parallel ownership boundary

Keep the six child deliverables and their independent acceptance gates. Numbered work packages inside a child are dispatch units; they share that child's approved scope and cannot be archived as independently completed features. Their explicit dependencies live in the child execution plan.

One integration owner controls root Cargo configuration, lockfile changes, crate public facades, cross-feature shell/lifecycle wiring, metadata activation and live spec updates. Feature workers own disjoint module trees and submit required facade/import changes to that owner. A compile failure in another worker's unfinished package does not justify editing its files.

Freeze each public contract before its consumers run in parallel. Phase A serializes theme/domain identity extraction before Pi and i18n migration; files/persistence/workspaces remain one backend work package. Phase B first accepts the headless API and local adapter, then permits parallel sessions/files UI extraction. Workspace/dock/shell integration follows those feature handles. Protocol and TCP workers consume agreed framing, identity and service contracts before their branches meet.

QUIC and SSH run concurrently after complete TCP acceptance and acceptance of its artifact/identity/readiness contract. QUIC owns native transport modules; SSH owns bootstrap modules. Their shared client/server/profile registrations use the integration owner. SSH TCP tunnel acceptance is independent of QUIC, while combined direct-QUIC setup evidence waits for both children.

Worktrees or private source snapshots start from the accepted live dirty contents, including sidecars/resources/vendor, with their equality recorded. A HEAD-only worktree cannot substitute for that baseline. Runtime tests use isolated data and targets; native desktop tests reserve one host/window. Verification records identify immutable inputs, and affected checks run again after integration or concurrent input changes. The detailed ownership and failure protocol is in `research/parallel-work-map.md`.
