# Crate and module index

[文档任务入口](../README.md) · [规范](../spec/README.md) · [跨 crate 调用链](flows.md) · [验证选择](verification.md)

Use this index to locate the owner of a change, then open that crate's `README.md`
beside its `Cargo.toml` for module routes and relevant contracts. Paths describe
the current working tree, not a historical extraction layout.

## Reading path

1. Choose a task below or a package in the hierarchy.
2. Open its crate-local README. Follow the module table to the implementation,
   applicable contract and tests; open neighboring owners only when the change
   crosses a seam.
3. Use the [root README](../../README.md) for check commands and prerequisites,
   scoped to the affected packages. Crate pages identify useful targets and filters.

| 需要定位什么 | 导航层级 |
| --- | --- |
| crate 属于哪组、由谁负责 | 本页的 package hierarchy 和四个 branch README |
| 跨层问题经过哪些 owner | [flows.md](flows.md)：启动、会话、子代理、工作区、Dock、文件 |
| 包内部模块和测试 | 对应 `crates/*/README.md`、`crates/ui/ui-*/README.md` 或 `apps/*/README.md` |
| 应选择哪些检查、有哪些限制 | [verification.md](verification.md)，再读 owner README |

These pages are navigation, not behavior specifications. The
[contract index](../spec/README.md) owns documented behavior; current manifests,
module declarations and callers establish the implemented structure.
[Current task status](../plans/current-status.md) and the
[plans index](../plans/README.md) separate delivered work from unfinished requirements.

## Package hierarchy

The four branch READMEs group related owners for navigation. Their crate links
lead to READMEs beside the owning manifests in `crates/` or `apps/`; module
sections there route into the actual Rust source tree. The central index contains
only navigation pages. The grouping is not an additional Cargo dependency rule.

| Branch | Cargo package | Crate-local module routes |
| --- | --- | --- |
| [Core services and shared models](core/README.md) | `octarium-domain` | [Values, projection, workspace and preferences](../../crates/domain/README.md) |
| Core | `octarium-api` | [Typed operations, identities, snapshots and observation](../../crates/api/README.md) |
| Core | `octarium-pi` | [Protocol, process I/O, saved history and SDK discovery](../../crates/pi/README.md) |
| Core | `octarium-codex` | [Native App Server transport and headless integration prototype](../../crates/codex/README.md) |
| Core | `octarium-acp` | [Official ACP SDK connection and domain stream mapping](../../crates/acp/README.md) |
| Core | `octarium-host` | [Composition, workspace admission, reservations, rebind and shutdown](../../crates/host/README.md) |
| Core | `octarium-service` | [Session state machine, admission, worker spawn and terminal agent leases](../../crates/service/README.md) |
| Core | `octarium-sessions` | [Retained session resources, history retention and runtime supervision](../../crates/sessions/README.md) |
| Core | `octarium-store` | [Files, drafts, persistence, workspaces and extractors](../../crates/store/README.md) |
| Core | `octarium-agents` | [Agent registry, native session locators and bindings](../../crates/agents/README.md) |
| Core | `octarium-telemetry` | [Safe event state, request context and capture verification](../../crates/telemetry/README.md) |
| Core | `octarium-i18n` | [Typed copy and Fluent catalogs](../../crates/i18n/README.md) |
| Core | `octarium-logging` | [Safe events, client storage, diagnostics and health](../../crates/logging/README.md) |
| Core | `octarium-paths` | [Shared `~/.octarium` data, session, runtime and log defaults](../../crates/paths/README.md) |
| Core | `octarium-bootstrap` | [Local and remote daemon bootstrap profiles, socket/token and pinned identity](../../crates/bootstrap/README.md) |
| Core | `octarium-test-support` | [Shared headless and opt-in UI fixtures](../../crates/test-support/README.md) |
| Core | `octarium-daemon-manager` | [Unified lifecycle port, captured local profiles, backend binding and local supervision](../../crates/daemon-manager/README.md) |
| [Supervisor](../../apps/octarium-supervisor/README.md) | `octarium-supervisor` | [UI-independent local process owner and bounded diagnostics/recovery](../../apps/octarium-supervisor/README.md) |
| [Daemon](../../apps/octarium-daemon/README.md) | `octarium-daemon` | [Local backend socket, business dispatch, workspace ownership and built-in agents](../../apps/octarium-daemon/README.md) |
| [Client composition](desktop/README.md) | `octarium-client` | [Native UI, client-only state, headless IPC and remote workspace lifecycle](../../apps/octarium-client/README.md) |
| Core | `octarium-wire` | [Typed daemon/client business DTOs and validation](../../crates/wire/README.md) |
| Client UI implementation | `octarium-client` | [Default NSH entry, production transcript reader, draft/send and permission responses](../../apps/octarium-client/src/nsh/README.md); no GPUI rollback executable |
| [Conversation features](conversation/README.md) | `octarium-ui-message` | [Production transcript projection, source identities, grouping and prepared payloads](../../ui/ui-message/README.md) |
| Conversation | `octarium-ui-sessions` | [One SessionController per workspace: observation, permissions, drafts, queue and actions custody](../../ui/ui-sessions/README.md) |
| Conversation | `octarium-ui-subagents` | [Browser, inspection, child history and exact control](../../ui/ui-subagents/README.md) |
| Surface contributions | `octarium-ui-surface` | [Page contracts and registration](../../ui/ui-surface/README.md) |
| [Shared UI and work surfaces](surfaces/README.md) | `octarium-ui-theme` | [Toolkit-free Modern tokens, Quiet palette data, fonts and icon family](../../ui/ui-theme/README.md) |
| Surfaces | `octarium-ui-files` | [File tree, editor buffers, save and preview](../../ui/ui-files/README.md) |
| Surfaces | `octarium-ui-settings` | [Appearance, locale, fonts and syntax settings](../../ui/ui-settings/README.md) |
| Surfaces | `octarium-ui-syntax` | [Syntax resources, service and NSH highlighter](../../ui/ui-syntax/README.md) |
| Surfaces | `octarium-ui-terminal` | [Terminal view, input and retained lifecycle](../../ui/ui-terminal/README.md) |
| Surfaces | `octarium-ui-text` | [Literal text, Markdown, selection and Copy](../../ui/ui-text/README.md) |

Package names come from each linked manifest. The executable's package is
`octarium-client` and its binary is `octarium-ui`. The former widget kit
(`octarium-component`), composer skin and `octarium-client-daemon-tests` were removed;
legacy GPUI reference sources have also been removed and remain in Git history.
Their removal does not establish NSH behavior parity.

## Route by task

| Task | Start | Follow when needed |
| --- | --- | --- |
| Add or change a typed Backend operation | [API](../../crates/api/README.md) | [Service state machine](../../crates/service/README.md), then the consuming feature |
| Change prompt delivery, queue control, extension replies or session close | [Session client](../../ui/ui-sessions/README.md) | [Service typed worker](../../crates/service/README.md#module-routes) and its operation-specific contracts |
| Change agent selection or neutral ports | [Agent contract](../../crates/agent-protocol/README.md) | [Daemon product registration](../../apps/octarium-daemon/src/agents.rs), [Host composition](../../crates/host/README.md#rules) |
| Change terminal agent hooks, extension or official mark | [Terminal agents](../../crates/terminal-agents/README.md) | [API observation model](../../crates/api/README.md), [Terminal UI](../../ui/ui-terminal/README.md) |
| Decode Pi events or read saved history | [Pi](../../crates/pi/README.md) | [Domain projection](../../crates/domain/README.md), [Retained history](../../crates/sessions/README.md#module-routes) |
| Change subagent tree, child transcript or steer behavior | [Subagents](../../ui/ui-subagents/README.md) | [Session inspection](../../ui/ui-sessions/README.md), [Retained inspection and history](../../crates/sessions/README.md#module-routes) |
| Change transcript projection, native reading, Markdown, selection or scrolling | [Message projection](../../ui/ui-message/README.md) | [Native text/image rendering](../../ui/ui-text/README.md), [NSH reading adapter](../../apps/octarium-client/src/nsh/README.md); canonical/live child reading is mounted, while browser/independent-child/steering gaps are tracked in the [UI backlog](../plans/11-06-nsh-ui-migration/ui-development-backlog.md#子代理) |
| Change startup, workspace selection, persistence close or application shutdown | [NSH App](../../apps/octarium-client/src/nsh/README.md) | [Daemon manager](../../crates/daemon-manager/README.md), [Client adapters](../../apps/octarium-client/README.md), [Daemon ownership](../../apps/octarium-daemon/README.md) |
| Add a page or change Dock identity, snapshot or close fencing | [NSH App](../../apps/octarium-client/src/nsh/README.md) | Dock close/restore is not mounted; see the [retired-owner ledger](../../.archive/nsh-client-ui-boundary/README.md) before adding a framework |
| Change shared UI appearance or repeated controls | [Theme](../../ui/ui-theme/README.md), [NSH style adapter](../../ui/ui-theme/src/style.rs) | [UI style system](../spec/ui/ui-style-system.md) and the affected consumer |
| Change file/editor operations or syntax preferences | [File presentation](../spec/ui/file-presentation-contract.md), [Files](../../ui/ui-files/README.md) | [Syntax](../../ui/ui-syntax/README.md), [Settings](../../ui/ui-settings/README.md), [Store files and workspaces](../../crates/store/README.md) |
| Change terminal launch, input or retirement | [Terminal](../../ui/ui-terminal/README.md) | [Client terminal rendering](../../apps/octarium-client/README.md), [Daemon PTY ownership](../../apps/octarium-daemon/src/backend/pty.rs) |
| Change binary terminal output / plan Windows and remote relay | [TTY implementation and plan](../plans/11-14-tty-binary-stream/README.md) | [Exact file manifest](../plans/11-14-tty-binary-stream/files.md), [platform prerequisites](../plans/11-14-tty-binary-stream/platforms.md); Unix implemented, Windows/remote pending |
| Change localized copy or locale selection | [i18n](../../crates/i18n/README.md) | [Settings](../../ui/ui-settings/README.md), then the owning view |
| Add shared test helpers or check architectural boundaries | [Test support](../../crates/test-support/README.md) | [UI architecture guards](../../apps/octarium-client/tests/architecture.rs), [test organization](../spec/engineering/testing-guidelines.md) |
| Change safe logging, retention, diagnostics or AI log analysis | [Logging](../../crates/logging/README.md) | [Archived integration record](../../.archive/unified-client-logging/implementation.md) and [acceptance scope](../../.archive/unified-client-logging/archive-note.md); application emitters are installed, logging-only acceptance does not certify whole-product/native gates |
| Package or release the desktop app | [Client, daemon and supervisor executables](../../apps/octarium-client/README.md) | [macOS release setup](../../packaging/macos-release.md), `packaging/distribute.py` |

## Norms to load for a change

| Change scope | Relevant entrypoint |
| --- | --- |
| Ownership, dependency boundaries or public facades | [Directory structure](../spec/architecture/directory-structure.md), [UI module guidelines](../spec/ui/ui-module-guidelines.md); use manifests for current package counts |
| Cross-layer changes or reuse decisions | [Engineering guides](../spec/engineering/README.md) |
| NSH state, API, architecture or implementation | [NSH implementation boundary](../../apps/octarium-client/src/nsh/README.md), [UI contracts](../spec/ui/README.md); former GPUI skills are not bundled |
| Layout, styling, interaction states, interface copy or UI review | [Project design](../../DESIGN.md), [UI contracts](../spec/ui/README.md), [UI style system](../spec/ui/ui-style-system.md) |
| Test placement, shared fixtures or acceptance evidence | [Test organization](../spec/engineering/testing-guidelines.md), [quality guidelines](../spec/engineering/quality-guidelines.md) |

Contract pages can retain predecessor paths, source-bound receipts and open gates.
The index routes to those distinctions without promoting old evidence into new passes.

## Maintaining the index

When adding, moving or removing a crate/module, update the README beside its
manifest and the relevant central navigation routes in the same change. Keep
contract links beside the module/task they govern, and link test entrypoints
rather than caching test counts or results. Keep the root and branch READMEs
under `docs/code-index/` as navigation. Add a deeper page within the owning crate
only when a module branch needs its own reading path; retain a backlink to its
crate README. Resolve local paths and heading fragments after moves.
