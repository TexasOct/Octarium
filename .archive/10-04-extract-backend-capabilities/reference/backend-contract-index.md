# Backend Development Guidelines

[Current spec index](../README.md)

> Historical navigation snapshot. The table, status labels, package counts,
> language instruction and acceptance receipts below describe the former
> backend-oriented index; they do not override the current topical indexes or
> current task disposition. Research links under `.archive/.../research/` may be
> unavailable in this checkout. They are retained as provenance, not verified
> current guarantees. Do not recreate the missing research archives.

> Best practices for backend development in this project.

---

## Overview

This directory contains the local desktop's backend and UI contracts. Start with
the workspace ownership guide before changing packages or cross-package seams.

---

## Guidelines Index

| Guide | Description | Status |
|-------|-------------|--------|
| [Directory Structure](../architecture/directory-structure.md) | Six Cargo owners, headless dependencies, public facades, resources and cross-package test seams | Active |
| [Database Guidelines](../engineering/templates/database-guidelines.md) | ORM patterns, queries, migrations | To fill |
| [Error Handling](../engineering/templates/error-handling.md) | Error types, handling strategies | To fill |
| [Quality Guidelines](../engineering/quality-guidelines.md) | Rust/GPUI virtual-window acceptance, frame/action boundaries and shared verification ownership | Active |
| [Test Organization](../engineering/testing-guidelines.md) | Adopted placement contract for unit-test child modules, `tests/<contract>.rs` targets, helper reuse scopes and fixture data | Active; existing layouts pending migration |
| [Logging Guidelines](../engineering/templates/logging-guidelines.md) | Structured logging, log levels | To fill |
| [Pi RPC GUI Contract](../architecture/pi-rpc-gui-contract.md) | Pi subprocess, JSONL, session, extension, and workspace boundaries | Active |
| [Subagent Observation](../sessions/subagent-observation-contract.md) | Local all-run bridge, exact identity/admission, dormant inline history and retained UI; runner/lifecycle/desktop acceptance open | Implemented, acceptance open |
| [Legacy Session Continuation](../sessions/legacy-session-continuation-contract.md) | Former controller protocol and source-bound evidence; current continuation, restoration, expiry and close semantics are owned by the typed successor contracts | Historical; superseded for typed Backend |
| [Composer Model and Thinking](../sessions/session-settings-contract.md) | Verified automatic attachment initialization, dormant local selection/defaults and uncertain-outcome recovery; direct typed-setter eligibility and broader lifetime gates remain open | Active |
| [Session Composer Transitions](../sessions/session-composer-transitions-contract.md) | Typed Prompt refusal merge, exact accepted-payload clearing, visible queue-to-idle adoption and pending-image ownership; historical evidence separately scoped | Active |
| [Backend Saved Opening and History](../sessions/saved-opening-history-contract.md) | Independently accepted retained discovery/hydration, worker tokens, cursor errors and workspace preparation guards; release has separate bounded evidence | Active |
| [Retained Runtime Owner Identity](../sessions/retained-runtime-owner-contract.md) | Private canonical identity, immediate unattached close versus exact attached release, and late-start cleanup custody; broader lifecycle coverage remains separately bounded | Active; verification scoped |
| [Backend First-Prompt Delivery](../sessions/first-prompt-delivery-contract.md) | Original completion and payload custody, exact retirement wait, bounded startup/attach/flush eligibility and current legacy-control mapping; execution acceptance remains separate | Active |
| [Backend Queue Control](../sessions/queue-control-contract.md) | Independently checked clear-before-abort phases, exact text/original identities, shared request sequence and bounded retention; production composer remains open | Active |
| [Backend Extension Replies](../sessions/extension-reply-contract.md) | Versioned typed delivery, authoritative reply-admission expiry and retained eligibility on refusal; historical evidence separately scoped | Active |
| [Activated Client Preferences](../workspace/client-preference-persistence-contract.md) | Validated generation, worker writes, recovery and shared persistence close deadline | Active |
| [Syntax Resource Binding](../ui/syntax-resource-binding-contract.md) | Runtime resources, retained Files adapters and neutral preference patches; full language-task acceptance remains open | Implemented boundary; verification open |
| [GPUI Window Chrome](../ui/gpui-window-chrome.md) | Platform window options, pane-header drag regions, and native controls | Active |
| [Workspace Switching Contract](../workspace/workspace-switch-contract.md) | Independently checked bounded backend exact stop/drain, complete capture/preflight, retained progress/failure/capacity; production UI remains open | Active |
| [Workspace Agent Retention Design](../../../.archive/10-04-extract-backend-capabilities/research/workspace-agent-retention-design.md) | Proposed ordinary selection without agent interruption, application-owned workspace scopes, shared writers and hidden-workspace shutdown; pending implementation review, no retention acceptance | Planned |
| [Headless Workspace Host Binding](../workspace/workspace-switch-contract.md#headless-workspace-host-binding-after-independent-repair-pass) | Independently checked host replacement/recovery, retained candidate cleanup, immutable validation deadlines and original release provenance; typed UI remains open | Active |
| [Workspace Dock Snapshot](../workspace/workspace-dock-snapshot-contract.md) | Neutral persisted dock data, UI-only GPUI adapters, and wire compatibility | Active |
| [Backend Observer Snapshots](../workspace/workspace-dock-snapshot-contract.md#backend-observer-snapshot-prerequisite) | Independently checked retained summary/opening/settings/model projections and nonmutating bootstrap/resync; production typed UI remains open | Active |
| [Backend Editor Observation and Retirement](../../../.archive/10-04-extract-backend-capabilities/research/editor-text-observation-contract.md#independent-composed-editor-observation-and-retirement-acceptance) | Independent composed511-test PASS for exact lease/version/text, held admission through allocation, active contention/poison preservation and real-retirement invalidation; genuine red and original assertions retained, typed UI/task gates open | Active |
| [Context Capacity and Controlled Host Fixtures](../../../.archive/10-04-extract-backend-capabilities/research/context-window-projection-contract.md#independent-composed-capacity-and-fixture-acceptance) | Independent composed436-test PASS for origin-only Option<u64>, shared observation and exactly three controlled fixture migrations; retained failures and broader UI/native/task gates remain open | Active |
| [Typed Observer and Discovery](../../../.archive/10-04-extract-backend-capabilities/research/typed-observer-discovery-contract.md) | Frozen-source PASS for actual catalog consumer, atomic no-replay observation, raw root policy and unsubmitted exact-stop scheduling; full typed UI/close/task remain open | Active |
| [UI Module Guidelines](../ui/ui-module-guidelines.md) | UI module hierarchy, ownership, reuse, tests, and refactoring rules | Active |
| [UI Component Foundations](../ui/ui-component-foundations-contract.md) | Shared UI interfaces and retained value selectors, caller-owned policy and qualified production migration verification | Active |
| [Session Stream Controls](../sessions/session-stream-controls-contract.md) | Pi titles, navigation, dock closure, retained bodies, live locale changes and metadata omission | Active |
| [Conversational Markdown](../ui/markdown-rendering-contract.md) | Source preservation, rich selection, safe links, scoped identities, and overflow verification | Active |
| [Typed i18n Keys](../ui/i18n-key-contract.md) | MessageId registry, exact Fluent catalog coverage, variables, and Cargo tests | Active |

---

## How to Fill These Guidelines

For each guideline file:

1. Document your project's **actual conventions** (not ideals)
2. Include **code examples** from your codebase
3. List **forbidden patterns** and why
4. Add **common mistakes** your team has made

The goal is to help AI assistants and new team members understand how YOUR project works.

---

**Language**: All documentation should be written in **English**.

## Borrowed transcript reader status

[Accepted borrowed transcript reader](../ui/ui-module-guidelines.md#accepted-borrowed-transcript-reader)
records the seven-section executable read contract and five actual controls.
[Reader and virtual tab verification](../engineering/quality-guidelines.md#accepted-reader-and-virtual-tab-verification)
records independent panel309/controller119/architecture12=440 distinct passes,
limited static checks and historical failure/preservation scopes. Both production
callers still read retained legacy resources; typed owning integration, native and
whole-task acceptance remain open. The
[accepted evidence record](../../../.archive/10-04-extract-backend-capabilities/research/transcript-read-contract.md#independent-committed-reader-acceptance)
retains actual report/log hashes, dependency-copy references and current empty
index evidence separately from older nonempty staging.

| Contract | Status |
| --- | --- |
| [Runtime dependency composition](../architecture/runtime-dependency-composition-contract.md) | Independent bounded composition and asynchronous startup PASS; typed owning/UI/native/remote/whole-task gates remain open. |
