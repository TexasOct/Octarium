# Fix Pi 1.0.2 SDK discovery

## Goal

Restore session-free settings and model loading after upgrading to the managed Pi 1.0.2 installation, without requiring users to set an SDK path manually.

The user authorized both task creation and the repair with “创建并修复”. This is a bounded compatibility fix; PRD-only planning is sufficient.

## Background

The screenshot reports `Pi SDK is unavailable; set MINIPI_PI_SDK_PATH to its installed package directory`, followed by `Could not load Pi settings.` The error was reproduced with the installed managed launcher on PATH. Supplying its SDK directory explicitly succeeds and returns 46 available models.

`src/pi/offline-settings.mjs:22` discovers packages from explicit directories, executables, and Node resolution. The managed launcher resolves to `~/.pi/agent/bin/pi`, while its active SDK lives beneath `install/releases/<current-version>/node_modules/@earendil-works/pi-coding-agent`. Walking the launcher's parent directories cannot find that SDK.

## Requirements

- R1: Automatically discover the active managed Pi release through the installation metadata, including the normal home installation and an installation associated with a selected launcher.
- R2: Support `PI_MANAGED_INSTALL_ROOT` when supplied, while preserving `MINIPI_PI_SDK_PATH`, `PI_PACKAGE_DIR`, `MINIPI_PI_PATH`, package-owned executables, and workspace Node package resolution. Explicit SDK overrides retain their existing priority and error behavior.
- R3: Re-read the active version for every helper invocation. Do not hardcode `1.0.2`, choose an arbitrary release, or execute a launcher during SDK discovery.
- R4: Ignore unusable automatic candidates and reject version values that cannot name a single safe release directory. Preserve an actionable missing-SDK error when no candidate resolves.
- R5: Keep catalog/history reads session-free and read-only. Do not start Pi RPC, run extensions, contact providers, or write settings, credentials, trust, or session files.

## Acceptance Criteria

- [x] AC1 (R1, R3): The installed 1.0.2 SDK loads settings and models without any explicit SDK override, including with `PI_MANAGED_INSTALL_ROOT` absent.
- [x] AC2 (R1, R2): Isolated fixtures cover default home installation, custom managed roots, direct and symlinked launchers, and explicit path precedence.
- [x] AC3 (R2): Legacy package-owned executables and workspace-installed packages continue to load; invalid explicit SDK paths still fail.
- [x] AC4 (R3, R4): Changing `current-version` selects the new release. Missing, malformed, traversal, and incomplete-install cases produce the existing failure or fall back to another valid candidate.
- [x] AC5 (R5): Settings/catalog files retain their contents after a real SDK smoke test. Regression fixtures never read the developer's Pi stores.
- [x] AC6: Regression tests fail against the original resolver and pass after the repair. Run the focused Node suite, Rust offline/controller tests, and required Cargo checks; record any pre-existing failures separately.

## Scope and decisions

The behavior belongs in the embedded helper `src/pi/offline-settings.mjs`, which serves both dormant catalogs and legacy history normalization. Add fixture-based tests and a Cargo test entrypoint so the resolver coverage runs with the existing Rust checks. Preserve the helper's stdout schema and existing SDK API calls.

UI layout, model selection semantics, Pi installation changes, provider configuration, and general Node executable discovery are outside this repair. Keep unrelated staged and unstaged work intact.

## Validation

Use isolated SDK fixtures that exercise the complete embedded helper through its history branch. Also smoke-test catalog loading with the actual installed Pi 1.0.2 SDK. Required Rust checks are `cargo fmt --check`, `cargo check --locked --all-targets`, `cargo test --locked`, and `cargo clippy --locked --all-targets -- -D warnings`.

## Risks

The repository contains extensive unrelated pending work. Capture the existing affected files before edits and assess only this repair's changes. Automatic discovery must follow the selected launcher or current-version metadata rather than selecting an old release from directory enumeration.
