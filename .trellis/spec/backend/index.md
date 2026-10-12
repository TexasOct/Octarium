# Backend Development Guidelines

> Best practices for backend development in this project.

---

## Overview

This directory contains the local desktop's backend and UI contracts. Start with
the workspace ownership guide before changing packages or cross-package seams.

---

## Guidelines Index

| Guide | Description | Status |
|-------|-------------|--------|
| [Directory Structure](./directory-structure.md) | Six Cargo owners, headless dependencies, public facades, resources and cross-package test seams | Active |
| [Database Guidelines](./database-guidelines.md) | ORM patterns, queries, migrations | To fill |
| [Error Handling](./error-handling.md) | Error types, handling strategies | To fill |
| [Quality Guidelines](./quality-guidelines.md) | Rust/GPUI virtual-window acceptance, frame/action boundaries and shared verification ownership | Active |
| [Logging Guidelines](./logging-guidelines.md) | Structured logging, log levels | To fill |
| [Pi RPC GUI Contract](./pi-rpc-gui-contract.md) | Pi subprocess, JSONL, session, extension, and workspace boundaries | Active |
| [Composer Model and Thinking](./session-settings-contract.md) | Verified backend attached settings and dormant local selection/defaults, preserved uncertain-outcome refusal/recovery; broader lifetime gates open | Active |
| [Backend Saved Opening and History](./saved-opening-history-contract.md) | Independently accepted retained discovery/hydration, worker tokens, cursor errors and workspace preparation guards; release has separate bounded evidence | Active |
| [Backend First-Prompt Delivery](./first-prompt-delivery-contract.md) | Independently accepted pending original completions, versioned startup/attach/flush eligibility and projection-before-retry; production UI remains open | Active |
| [Backend Queue Control](./queue-control-contract.md) | Independently checked clear-before-abort phases, exact text/original identities, shared request sequence and bounded retention; production composer remains open | Active |
| [Backend Extension Replies](./extension-reply-contract.md) | Independently checked nonzero dialog versions, dedicated typed delivery and authoritative service admission before matched expiry; production typed UI remains open | Active |
| [Activated Client Preferences](./client-preference-persistence-contract.md) | Validated generation, worker writes, recovery and shared persistence close deadline | Active |
| [GPUI Window Chrome](./gpui-window-chrome.md) | Platform window options, pane-header drag regions, and native controls | Active |
| [Workspace Switching Contract](./workspace-switch-contract.md) | Independently checked bounded backend exact stop/drain, complete capture/preflight, retained progress/failure/capacity; production UI remains open | Active |
| [Headless Workspace Host Binding](./workspace-switch-contract.md#headless-workspace-host-binding-after-independent-repair-pass) | Independently checked host replacement/recovery, retained candidate cleanup, immutable validation deadlines and original release provenance; typed UI remains open | Active |
| [Workspace Dock Snapshot](./workspace-dock-snapshot-contract.md) | Neutral persisted dock data, UI-only GPUI adapters, and wire compatibility | Active |
| [Backend Observer Snapshots](./workspace-dock-snapshot-contract.md#backend-observer-snapshot-prerequisite) | Independently checked retained summary/opening/settings/model projections and nonmutating bootstrap/resync; production typed UI remains open | Active |
| [Backend Editor Observation and Retirement](../../tasks/10-04-extract-backend-capabilities/research/editor-text-observation-contract.md#independent-composed-editor-observation-and-retirement-acceptance) | Independent composed511-test PASS for exact lease/version/text, held admission through allocation, active contention/poison preservation and real-retirement invalidation; genuine red and original assertions retained, typed UI/task gates open | Active |
| [Context Capacity and Controlled Host Fixtures](../../tasks/10-04-extract-backend-capabilities/research/context-window-projection-contract.md#independent-composed-capacity-and-fixture-acceptance) | Independent composed436-test PASS for origin-only Option<u64>, shared observation and exactly three controlled fixture migrations; retained failures and broader UI/native/task gates remain open | Active |
| [Typed Observer and Discovery](../../tasks/10-04-extract-backend-capabilities/research/typed-observer-discovery-contract.md) | Frozen-source PASS for actual catalog consumer, atomic no-replay observation, raw root policy and unsubmitted exact-stop scheduling; full typed UI/close/task remain open | Active |
| [UI Module Guidelines](./ui-module-guidelines.md) | UI module hierarchy, ownership, reuse, tests, and refactoring rules | Active |
| [UI Component Foundations](./ui-component-foundations-contract.md) | Six registered UI interfaces, focused acceptance and the separate production migration gate | Active |
| [Session Stream Controls](./session-stream-controls-contract.md) | Pi titles, navigation, dock closure, retained bodies, live locale changes and metadata omission | Active |
| [Conversational Markdown](./markdown-rendering-contract.md) | Source preservation, rich selection, safe links, scoped identities, and overflow verification | Active |
| [Typed i18n Keys](./i18n-key-contract.md) | MessageId registry, exact Fluent catalog coverage, variables, and Cargo tests | Active |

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
