# 全类型 subagent 持续追踪追加设计

## Goal

Extend the existing native Subagents panel so users can follow every supported subagent execution path, inspect the selected agent, and recover attributable history after disconnection or reopening. Foreground execution must receive the same visibility as async execution.

The latest addition extends this task with a current-workspace conversation selector and a dedicated child-agent Dock tab with targeted steering. [The workspace and agent-window supplement](research/workspace-agent-window-design.md) records source-backed seams and behavior. The user chose an independent MiniPi Dock tab and clarified that there is one all/named-conversation selector, not All/Subagent/Workflow category tabs. Existing implementation authorization and open all-mode acceptance remain in effect.

This is an additional planning task for [native-subagent-panels](../10-12-native-subagent-panels/prd.md). The user requested a new design on 2026-10-12: “现在我们要求能够支持所有类型的subagent，请开始针对这个进行新的追加设计”. This request authorizes planning. The earlier task's open acceptance criteria remain open.

## Background

Installed `pi-subagents` 0.77.0 separates foreground tracking from its async RPC snapshot. The public Fleet DTO provides display records with opaque keys, while the current host inspection command takes an async run ID. Existing native decoding therefore cannot provide selected-agent inspection for every foreground path. Verified evidence and source locations are in [research/source-map.md](research/source-map.md).

The referenced session `minipi-1062175e8-18ddc6f897615d58-0` contains a completed async workflow with five `trellis-research` children. It is a historical recovery fixture, not evidence of foreground coverage or past native widget delivery.

## Requirements

| ID | Observable requirement |
| --- | --- |
| R1 | Show foreground single, counted parallel, explicit parallel, chain, scripted/named workflow, async counterparts, structured delegated leaves, detached foreground and nested descendants in one session-owned tree. Execution mode, context choice and runner kind must not cause an agent to disappear. |
| R2 | Preserve attributable parent/child identity. Repeated names and parallel children remain distinct. A visual wrapper and its sole child do not count as two agents. Detach keeps the same execution identity; resume/retry lineage is shown only when supplied by the producer. |
| R3 | Update status and current activity while the parent is busy or idle and while the panel is closed or another session is selected. Quiet long tools remain running without being judged by file age. Show queued, running, paused, partial, complete, failed, stopped and rejected states; show waiting or stopping only when attributable. |
| R4 | Allow task, transcript, output and raw-data inspection for the selected agent in every core execution mode. Missing attribution, unsupported detail, stale artifacts and truncation have explicit states. A new reply cannot replace another session's or attempt's inspector. Copy preserves the exact received source and identifies incomplete content. |
| R5 | Keep foreground/async host steps visible as monitor nodes with the metadata/logs the producer exposes. They are not counted as agents and cannot be queried through an agent-only target. External-job and pane/remote runners use provider-reported observations; unavailable provider data is explicit. |
| R6 | Keep attributable terminal history available after live rows leave a bounded snapshot. On session reopening, restore compact history and inspect existing artifacts without starting Pi or a model turn. Disconnected running records show last-known state and freshness separately. Missing historical artifacts are not inferred successes. |
| R7 | Preserve the existing Dock, shared Files/Subagents sidebar and narrow floating placement. Selection, expansion, detail tab and scroll survive placement transfer. Closing only the auxiliary panel does not terminate work. Workspace/session ownership remains isolated. |
| R8 | Preserve parent notifications, supervisor routing and the current authoritative liveness owner. Active descendants keep the relevant parent runtime alive even after a direct parent settles. Display limits and terminal history must not become new lifetime authority. |
| R9 | Retain async-v1 compatibility and show which execution paths the connected producer can observe. A legacy producer cannot be presented as full coverage. Unknown provider payloads remain observable through typed fallback rather than silently becoming completed agents. |
| R10 | Preserve existing drafts, queues, model/thinking selections, Pi session files, Dock wire data and staged/unrelated work. Observation cannot launch, stop, steer, resume or redispatch agents. |
| R11 | Align native Subagents rows, hierarchy guides, hover/pressed/selected fills and running animation with the existing Material 3 HTML preview. Preserve keyboard focus, semantic status colors and reduced-motion behavior. |
| R12 | In the current workspace, use one conversation selector to choose all conversations or a named conversation to observe its agents/workflows. Keep records attributable by conversation title and producer identity. Do not add All/Subagent/Workflow category tabs. Scope changes preserve attributable selection and do not open a conversation runtime or cross into another workspace. |
| R13 | Open a dedicated view for an individual agent execution, showing its actual task/transcript/output and live state. Include a text input that steers that exact existing child when supported. Model/thinking selection and parent-session launch/queue controls are unavailable in this view. Closing it closes only the view; completed, disconnected, historical or unsupported agents retain readable details with an explicit input limitation. |
| R14 | Steering is a separate explicit control command. Validate workspace, owning session, runtime lease, producer owner/epoch and exact execution identity at admission and dispatch. Target one child, retain the draft on refusal or uncertain outcome, distinguish queued/delivered/rejected/unknown receipts, and prevent duplicate dispatch. Do not recover, resume, broadcast or create a replacement execution. Read-only observation and inspection retain R10 semantics. |

## Scope

The core coverage list in [research/coverage-matrix.md](research/coverage-matrix.md) is mandatory. Runner and context variants use the same observation interface. Future providers can register a typed observational adapter; absent adapters retain available generic evidence with a clear capability limitation.

The design includes a maintained producer-side observation contract, a MiniPi-owned RPC bridge, versioned native decoding/projection, on-demand detail and bounded artifact-backed history. It extends the earlier task's async-only integration scope. Existing Dock placement and visual design remain the base.

The latest addition includes explicit child steering and aggregation across conversations of the current workspace. A new scheduler, global cross-workspace fleet management, automatic recovery launches, stop/resume/relaunch controls and post-completion follow-up are outside the requested steering scope. Peer project panes remain peer owners; their agents are not relabeled as children without an explicit relationship. Full historical reconstruction is limited by existing retained evidence.

## Acceptance Criteria

| ID | Acceptance criterion | Requirements |
| --- | --- | --- |
| A1 | Every core execution path in the coverage matrix appears during execution and reaches its producer-confirmed outcome. Run at least one foreground and one async case against the actual installed/integrated extension, with live RPC receipts. | R1, R3, R9 |
| A2 | Same-name siblings, simultaneous runs, chain progression and nested mixed execution have exact ownership, stable selection and unique agent counts. Detach preserves identity; separate resume attempts cannot overwrite predecessors. | R2 |
| A3 | Selected foreground single/parallel/chain/delegated leaves and async children return attributable details. Foreign owner/epoch/attempt, malformed and late replies are refused without changing drafts or inspector selection. | R4, R10 |
| A4 | A nested child that outlives its direct parent stays visible and keeps the appropriate notification runtime alive; closed panels and inactive tabs do not stop observation. Paused roots with live descendants remain correctly owned. | R3, R8 |
| A5 | Disconnect/reload/reopen preserves last-known records, separates stale observation from execution outcome, restores available history without Pi startup, and reports removed artifacts honestly. Include the referenced five-child session as a historical fixture. | R6 |
| A6 | Host steps, external-job and pane/remote runner observations show available metadata and explicit detail limitations. Unknown providers and omitted nodes do not produce invented lifecycle or counts. | R5, R9 |
| A7 | Old async-v1 producers still render and inspect async runs; capability absence shows limited coverage. New and legacy feeds do not produce duplicate roots. Unknown versions yield a diagnostic and preserve later valid traffic. | R9 |
| A8 | Existing Dock/sidebar/floating placement, empty-state cleanup, owner closure and focus behavior continue to pass their original acceptance checks. | R7 |
| A9 | Quiet tools, snapshot overflow, rapid completion, interrupted query, runtime replacement and artifact write failures preserve authoritative lifetime and error semantics. Original messages and GUI metadata remain unchanged by observation. | R8, R10 |
| A10 | Producer contract tests, affected Rust checks and meaningful native/virtual interaction tests pass with source-bound receipts. Desktop captures and extension integration receipts are reported separately from virtual-window tests. | R1 through R10 |
| A11 | Actual GPUI painted row fills match the preview's 4% foreground hover and 7% primary selection in light/dark narrow/wide views, without a second button fill. Dock rows match the browser-measured 54 px height (52 px CSS minimum), contiguous children and 19 px hierarchy advance. Use normal 12/20 labels, 10/16 metadata and the pane breakpoint gaps. Running indicators use a 10 px, one-second linear cycle; reduced motion schedules no continuing frames. | R7, R11 |
| A12 | Given two conversations with same-name children and a second workspace, all-conversation mode shows only the first workspace's attributable records. Selecting either conversation filters exactly; workflow topology and unique execution counts remain intact without category tabs. Dormant history is readable with zero runtime/model starts. Removed/changed owners cannot receive stale detail replies. | R2, R6, R12 |
| A13 | Opening two child views keeps their owners, details, scroll and steering drafts independent. Reselecting the same execution reuses its view. Switching the main session, transferring the aggregate panel and closing one child view neither retarget nor terminate either execution. Historical/terminal views remain readable. Verify actual keyboard focus, input, Copy and Refresh without decorative pixel matrices. | R7, R13 |
| A14 | A steer reaches exactly the selected existing child, including a same-name sibling and a workflow child. Foreign workspace/owner, stale lease/epoch, non-agent node, unsupported runner and settled target refuse without changing drafts or execution count. Pending supervisor asks are not implicitly answered. Repeated clicks, transport timeout and late receipts cannot cause duplicate delivery or a replacement launch. | R10, R13, R14 |

A11 retains the visual reference criteria. Following the user's later test preference, automated checks focus on interaction, ownership, accessible input, containment, Copy and motion behavior. Exact decorative colors, sizes, spacing and repeated theme/viewport matrices are handled through focused visual review rather than restored as routine test requirements.

## Design status

The user subsequently authorized implementation in an independent worktree: “开始在独立worktree中进行实现”. Implementation runs on `feature/all-subagent-tracking`, with the maintained producer in a separate source checkout. The user also requested HTML alignment for Subagents styling, animation and highlighting. [Implementation progress](research/implementation-progress.md) records current evidence and open stages. The installed `pi-subagents@0.77.0` still lacks the proposed all-run contract; local producer work does not change its capabilities.

The user subsequently authorized integration into the current directory; [the current-checkout receipt](research/integration-current-checkout.md) records that completed integration. R12–R14 are new, unimplemented additions; they do not turn the retained observer into a control authority or close the existing P5 acceptance gaps. The maintained producer remains a separate checkout and its packaged candidate is not a global installation.

## Docked conversation selector refinement

The user explicitly authorized implementation of this refinement. The selector
starts at the left of the same row as placement and close buttons. Every host
uses one existing spacing step (8 px) around that row and between its controls;
long titles shrink within the selector without pushing buttons outside the pane.

Named choices and All conversations include only main Session tabs in the current
workspace's Dock. Current restored main-tab placeholders count while loading.
Workspace membership, retained resources, Subagents tabs and individual Agent
tabs alone do not qualify. Opening/closing main tabs updates the choices. A
removed selected owner must not silently select another conversation. All-scope
history loading follows the same eligibility rule and starts no Pi runtime.
