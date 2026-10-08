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
| [Composer Model and Thinking](./session-settings-contract.md) | Per-session selection, confirmed RPC synchronization, retained controls, and read-only recovery | Active |
| [GPUI Window Chrome](./gpui-window-chrome.md) | Platform window options, pane-header drag regions, and native controls | Active |
| [Workspace Switching Contract](./workspace-switch-contract.md) | Two-phase resource close, dock restoration, and stale catalog results | Active |
| [Workspace Dock Snapshot](./workspace-dock-snapshot-contract.md) | Neutral persisted dock data, UI-only GPUI adapters, and wire compatibility | Active |
| [UI Module Guidelines](./ui-module-guidelines.md) | UI module hierarchy, ownership, reuse, tests, and refactoring rules | Active |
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
