# Parallel work packages and shared-file ownership

> Migrated legacy reference from the deleted `10-04-workspace-remote-refactor`
> task. It is historical and not an active task or current ownership contract.

## Baseline and routing clarification, 2026-10-06

Registry GPUI Base 0.7.0 is the accepted source; Cargo files are protected and no override or vendor restoration is authorized. The vendor/hash observations below belong to an earlier snapshot. Preserve their provenance, and refresh the actual source before any authorized migration.

Session Stream is now archived with incomplete acceptance explicitly retained. Markdown and session-opening acceptance are being reviewed; an old task pointer does not establish a current source lease. The routing and worker tables below apply only after the owning child's future approval/activation. Goal mode is inactive. No implementation runners or completed product gates are supplied by this planning review.

## Evidence and scope

This is a planning contract for the six existing children. Work-package IDs and immediate dependencies are declared in their `implement.md` tables; the parent plan groups eligible packages into waves. A package is a worker-sized unit within an approved child, with its own verification gate. The six child acceptance boundaries remain unchanged. No additional Trellis tasks or implementation runners are created by this decomposition.

The read-only source refresh confirmed the current source map. `domain/session/tests.rs` imports Pi decoding, Pi activity projections import domain, and i18n imports domain locale. Serializable theme enums live in `theme/apply.rs` and `theme/preset.rs` and are consumed by `persistence/schema.rs` and `ui/app.rs`. This forces A2-D before parallel Pi/i18n moves and preserves the pure domain graph.

`persistence/drafts.rs` consumes files fingerprints/line endings, `files/resource.rs` consumes persisted draft state, and metadata validation consumes neutral workspace snapshots. A3-B therefore owns files, persistence and workspaces together. `ui/app.rs`, session controller, workspace dock and UI files still coordinate retained state and close/switch decisions. Their shared wiring is integrated serially in A4-U, B2-L and B4-W.

Active Markdown work overlaps `src/ui/sessions/panel/markdown.rs`, `rows.rs`, the registered native fixture and root dependency/vendor files. Active session-opening work overlaps session commands/controller/settings/runtime, panel settings, `src/sessions/resource/settings.rs`, `src/pi/process/supervisor.rs` and `src/pi/offline.rs`. Session stream styling overlaps the same panel/presentation tree. A0-G needs a handoff/lease from those source owners before source movement. Planning does not freeze other sessions by itself.

At the refresh, Cargo.toml SHA-256 remained `6ab3390d3711682c1efff739703c4f1daf241e8d0173aff0d819782d95a1dddb`, Cargo.lock SHA-256 remained `451ddc2ae2bffdf0910f0baabebd3852da9967ae2221242f5b0c2b37cb936005`, and `vendor/gpui-base/Cargo.toml` existed. These observations are not fixed future inputs; A0 refreshes and accepts the live baseline again.

## Roles and exclusive ownership

I is one named integration owner per delivery wave. Scoped feature workers have exclusive path leases listed in each child table. A worker may change only its leased paths and tests; it sends cross-owner import/export requests to I. Role assignment does not change task assignee TexasOct. Later-stage paths are proposed until their child review accepts them.

| Shared surface | Exclusive writer | Worker handoff |
| --- | --- | --- |
| Root Cargo.toml/Cargo.lock, member manifests, profiles, patch and workspace membership | I | Dependency/features/member proposals; preserve accepted resolution, exact dev pins and vendor contents |
| Crate `src/lib.rs`, `src/main.rs` and public facade registration | I | Export/import/module requests and their consumers; scoped worker owns its feature entry such as `sessions.rs` |
| Domain appearance identities, theme compatibility helpers and persisted enum imports | I during A2-D | Preserve defaults, wire names, UiStateV3 and foreign-impl legality before consumers proceed |
| Backend API/feature handles, common error/identity policy | I during B0-A | Consumer contract proposals; freeze before B1 and B3 workers |
| Metadata reader/migration activation, backend composition and UI runtime handoff | I during B2-L | B1-E/B1-M tested implementations; migration/source-data evidence and exact release receipts |
| Workspace dock/switch, AppView/shell and feature registration | I during A4-U/B4-W | Feature handles and event sinks; preserve local two-phase close and generation checks |
| Protocol envelope/common IDs/setup/limits, mapping facade and aggregate golden fixtures | I during P0-C/P2-I | Disjoint schema/codec/scenario contributions; schema additions follow accepted compatibility rules |
| Transport connection/channel/limits, shared TLS identity/setup and server/client public seams | I during T0-C/T2-I | Adapter/server/client contracts and bounded test doubles; no implicit new business semantics |
| QUIC endpoint registration, acceptor/reconnect selection, SSH desktop profile registration and credential-store binding | I during Q2-I/S3-I | QUIC modules and SSH modules remain disjoint; I queues shared changes across both children |
| Live specs, injected research/context updates and final acceptance log | I | Reviewed path/contract corrections and evidence; archive documents stay unchanged |

`vendor/**` has no new refactor writer. Preserve it from the accepted baseline. A required vendor change belongs to its separately authorized source owner and invalidates any affected dependency verification until recaptured.

## Parallel execution conditions

1. Review/approve the owning child and activate it before any implementation dispatch. Each participating session has its own correct child route; the parent route is not a substitute. Every prompt begins `Active task: <task path from task.py current>` and names the work-package ID, accepted prerequisite evidence, exact write lease, test commands and excluded shared surfaces.
2. Supply the child's PRD/design/implement files and both spec/research manifests. Refresh paths from accepted upstream deliveries before dispatch; frozen contracts retain a content hash or revision in the execution log. Read/apply the installed Humanizer skill for prose.
3. Capture live source and staging outside the checkout. If workers use worktrees, seed the accepted dirty inputs explicitly and compare them, including Cargo files, vendor, Node sidecars, locales and fixtures. A worktree based only on main/HEAD omits this project's current work. Record private target/data directories and the exact input inventory.
4. Grant disjoint source/destination leases. Cross-tree moves, widespread import updates and ownership changes wait for their integration package. I may register a ready package while another writes unrelated leased paths; Cargo/lock changes cannot overlap validation that reads them.
5. Workers test their stable scoped inputs with dedicated targets/data. Reviews during implementation are read-only and use immutable snapshots. Run the mutating Trellis quality checker only after the relevant writers finish and the assembled inputs freeze. Native windows and SSH host/service/port fixtures have exclusive runtime leases.
6. Inspect delivered diffs and retained assertions, apply facade/manifest changes through I, and run the package gate. Release source leases after accepted integration. A downstream package can begin as soon as its immediate dependencies pass; unrelated slower packages need not finish first.
7. Run child-wide checks after every required branch is integrated. Fingerprint verification inputs before/after; any concurrent change invalidates affected evidence. Later integration reruns affected checks on the composed tree. Unit/compile evidence never substitutes for native, OpenSSH or platform checks.

## Failure and rollback

A failed branch blocks its dependents while an independent accepted branch can remain integrated. Keep partial diffs and failure logs for review. A shared-contract failure pauses all consumers of that seam; I revises artifacts, recaptures inputs and validates rebased consumers. A source lease lost to concurrent work pauses that move rather than restoring a historical file.

Restore only the exact package-owned edits from its live snapshot and compare concurrent edits/staging before doing so. Never restore HEAD/index to undo workspace migration. Metadata rollback preserves original readable data; activation rollback preserves remote user config/data. A stopped process or partial committed workspace teardown cannot be revived by a code rollback and must retain its failure outcome.

Q3-G and S4-G can complete independently. Combined SSH-to-direct-QUIC evidence belongs to F0-G and requires both. Failed QUIC work does not invalidate already verified SSH TCP tunneling, and failed SSH setup does not change accepted direct TCP/QUIC protocol behavior.
