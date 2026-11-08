# Crate and module index

[文档任务入口](../README.md) · [规范](../spec/README.md) · [跨 crate 调用链](flows.md) · [验证选择](verification.md)

Use this index to locate the owner of a change, then open that crate's `README.md`
beside its `Cargo.toml` for module routes and relevant contracts. It covers the
current [Cargo workspace](../../Cargo.toml), including test support, standalone
logging and the desktop executable. Paths describe the current working tree, rather than a historical
extraction layout.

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
| 包内部模块和测试 | 对应 `crates/*/README.md` / `apps/*/README.md` |
| 应选择哪些检查、有哪些限制 | [verification.md](verification.md)，再读 owner README |

These pages are navigation, not additional behavioral specifications. The
[contract index](../spec/README.md) owns documented behavior; current
manifests, module declarations and callers establish the implemented structure.
Use [current task status](../plans/current-status.md) and the
[plans index](../plans/README.md) to distinguish delivered work from unfinished
requirements. Historical receipts, archived proposals and source presence retain
their original acceptance limits. Verify changed behavior against current tests.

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
| Core | `octarium-test-support` | [Shared headless and opt-in UI fixtures](../../crates/test-support/README.md) |
| Integration tests | `octarium-client-daemon-tests` | [Public daemon/client controls and owned app processes](../../crates/client-daemon-tests/README.md) |
| Core | `octarium-daemon-manager` | [Unified lifecycle port, captured local profiles, backend binding and local supervision](../../crates/daemon-manager/README.md) |
| [Supervisor](../../apps/octarium-supervisor/README.md) | `octarium-supervisor` | [UI-independent local process owner and bounded diagnostics/recovery](../../apps/octarium-supervisor/README.md) |
| [Daemon](../../apps/octarium-daemon/README.md) | `octarium-daemon` | [Local backend socket, business dispatch, workspace ownership and built-in agents](../../apps/octarium-daemon/README.md) |
| [Client composition](desktop/README.md) | `octarium-client` | [Native UI, client-only state, headless IPC and remote workspace lifecycle](../../apps/octarium-client/README.md) |
| Core | `octarium-wire` | [Typed daemon/client business DTOs and validation](../../crates/wire/README.md) |
| Desktop | `octarium-ui-app` | [Application ownership, startup, workspaces and shutdown](../../crates/ui-app/README.md) |
| Desktop | `octarium-ui-shell` | [Shell slots, chrome, drawers and notices](../../crates/ui-shell/README.md) |
| Desktop | `octarium-ui-workspace` | [Navigation, Dock hosting and layout restoration](../../crates/ui-workspace/README.md) |
| [Conversation features](conversation/README.md) | `octarium-ui-message` | [Shared transcript projection, rendering and scrolling](../../crates/ui-message/README.md) |
| Conversation | `octarium-ui-sessions` | [Typed session client, composer, panels and close](../../crates/ui-sessions/README.md) |
| Conversation | `octarium-ui-subagents` | [Browser, inspection, child history and exact control](../../crates/ui-subagents/README.md) |
| [Shared UI and work surfaces](surfaces/README.md) | `octarium-ui-theme` | [Theme identity, tokens and fonts](../../crates/ui-theme/README.md) |
| Surfaces | `octarium-component` | [Shared widgets and selectors](../../crates/ui-component/README.md) |
| Surfaces | `octarium-ui-composer` | [Shared fields, composer surface, attachments and actions](../../crates/ui-composer/README.md) |
| Surfaces | `octarium-ui-framework` | [Page registry, Dock and window hosting](../../crates/ui-framework/README.md) |
| Surfaces | `octarium-ui-files` | [File tree, editor buffers, save and preview](../../crates/ui-files/README.md) |
| Surfaces | `octarium-ui-settings` | [Appearance, locale, fonts and syntax settings](../../crates/ui-settings/README.md) |
| Surfaces | `octarium-ui-syntax` | [Syntax resources and retained highlight adapter](../../crates/ui-syntax/README.md) |
| Surfaces | `octarium-ui-terminal` | [Terminal view, input and retained lifecycle](../../crates/ui-terminal/README.md) |
| Surfaces | `octarium-ui-text` | [Literal text, Markdown, selection and Copy](../../crates/ui-text/README.md) |

Package names come from each linked manifest. In particular, the executable's
package is `octarium-client` and its binary is `octarium-ui`; the `ui-component`
directory contains package `octarium-component`.

## Route by task

| Task | Start | Follow when needed |
| --- | --- | --- |
| Add or change a typed Backend operation | [API](../../crates/api/README.md) | [Service state machine](../../crates/service/README.md), then the consuming feature |
| Change prompt delivery, queue control, extension replies or session close | [Session client](../../crates/ui-sessions/README.md) | [Service typed worker](../../crates/service/README.md#module-routes) and its operation-specific contracts |
| Change agent selection or neutral ports | [Agent contract](../../crates/agent-protocol/README.md) | [Daemon product registration](../../apps/octarium-daemon/src/agents.rs), [Host composition](../../crates/host/README.md#rules) |
| Change terminal agent hooks, extension or official mark | [Terminal agents](../../crates/terminal-agents/README.md) | [API observation model](../../crates/api/README.md), [Terminal UI](../../crates/ui-terminal/README.md) |
| Decode Pi events or read saved history | [Pi](../../crates/pi/README.md) | [Domain projection](../../crates/domain/README.md), [Retained history](../../crates/sessions/README.md#module-routes) |
| Change subagent tree, child transcript or steer behavior | [Subagents](../../crates/ui-subagents/README.md) | [Session inspection](../../crates/ui-sessions/README.md), [Retained inspection and history](../../crates/sessions/README.md#module-routes) |
| Change message layout, Markdown, selection or scrolling | [Message](../../crates/ui-message/README.md) | [Text rendering](../../crates/ui-text/README.md), then the main/child host adapter |
| Change startup, workspace selection, persistence close or application shutdown | [Application](../../crates/ui-app/README.md) | [Daemon manager](../../crates/daemon-manager/README.md), [Client adapters](../../apps/octarium-client/README.md), [Daemon ownership](../../apps/octarium-daemon/README.md) |
| Add a page or change Dock identity, snapshot or close fencing | [Framework](../../crates/ui-framework/README.md) | [Workspace](../../crates/ui-workspace/README.md), then the feature's host adapter |
| Change shared UI appearance or repeated controls | [Theme](../../crates/ui-theme/README.md), [components](../../crates/ui-component/README.md) | [UI style system](../spec/ui/ui-style-system.md) and the affected consumer |
| Change file/editor operations or syntax preferences | [Files](../../crates/ui-files/README.md) | [Syntax](../../crates/ui-syntax/README.md), [Settings](../../crates/ui-settings/README.md), [Store files and workspaces](../../crates/store/README.md) |
| Change terminal launch, input or retirement | [Terminal](../../crates/ui-terminal/README.md) | [Client terminal rendering](../../apps/octarium-client/README.md), [Daemon PTY ownership](../../apps/octarium-daemon/src/backend/pty.rs) |
| Change localized copy or locale selection | [i18n](../../crates/i18n/README.md) | [Settings](../../crates/ui-settings/README.md), then the owning view |
| Add shared test helpers or check architectural boundaries | [Test support](../../crates/test-support/README.md) | [Framework architecture tests](../../crates/ui-framework/README.md), [test organization](../spec/engineering/testing-guidelines.md) |
| Change safe logging, retention, diagnostics or AI log analysis | [Logging](../../crates/logging/README.md) | [Archived integration record](../../.archive/unified-client-logging/implementation.md) and [acceptance scope](../../.archive/unified-client-logging/archive-note.md); application emitters are installed, logging-only acceptance does not certify whole-product/native gates |
| Package or release the desktop app | [Client, daemon and supervisor executables](../../apps/octarium-client/README.md) | [Packaging runbook](../plans/desktop-distribution/packaging.md), [macOS release setup](../plans/desktop-distribution/macos-release.md) |

## Norms to load for a change

| Change scope | Relevant entrypoint |
| --- | --- |
| Ownership, dependency boundaries or public facades | [Directory structure](../spec/architecture/directory-structure.md), [UI module guidelines](../spec/ui/ui-module-guidelines.md); use manifests for current package counts |
| Cross-layer changes or reuse decisions | [Engineering guides](../spec/engineering/README.md) |
| GPUI state, API, architecture or implementation | [GPUI Kit skill](../../.agents/skills/gpui-kit/SKILL.md) |
| Layout, styling, interaction states, interface copy or UI review | [Design guides skill](../../.agents/skills/gpui-kit-design-guides/SKILL.md), [project design](../../DESIGN.md), [UI style system](../spec/ui/ui-style-system.md) |
| Test placement, shared fixtures or acceptance evidence | [Test organization](../spec/engineering/testing-guidelines.md), [quality guidelines](../spec/engineering/quality-guidelines.md) |

Contract pages can retain predecessor paths, source-bound receipts and open gates.
For typed continuation, load the successor contracts linked from the API, Backend
and Sessions pages; the legacy continuation document remains historical. The
index routes to those distinctions without promoting old evidence into new passes.

## Maintaining the index

When adding, moving or removing a crate/module, update the README beside its
manifest and the relevant central navigation routes in the same change. Keep
contract links beside the module/task they govern, and link test entrypoints
rather than caching test counts or results. Keep the root and branch READMEs
under `docs/code-index/` as navigation. Add a deeper page within the owning crate
only when a module branch needs its own reading path; retain a backlink to its
crate README. Resolve local paths and heading fragments after moves.
