# Six-package workspace design

## Baseline clarification, 2026-10-06

The accepted dependency source is registry GPUI Base 0.7.0. Cargo files remain protected until this child's structural migration is separately reviewed and authorized. The conditional vendor tree and patched TOML example below are preserved historical planning material. Do not copy their `[patch.crates-io]` or vendor exclusion into the current registry baseline, restore a vendor package, or change dependency resolution. Use a fresh A0 inventory and the parent source-map clarification for the eventual implementation review.

## Ownership and target tree

The authoritative expanded target tree and graph are in [parent design](../10-04-workspace-remote-refactor/design.md#first-stage-target-tree). The complete current-source migration map is in [baseline research](../10-04-workspace-remote-refactor/research/current-source-map.md).

```text
minipi-ui/
├── Cargo.toml
├── Cargo.lock
├── vendor/
│   └── gpui-base/                  # when present in accepted baseline
├── apps/
│   └── minipi-desktop/
│       ├── Cargo.toml
│       ├── examples/markdown-native-fixture.rs
│       └── src/main.rs
└── crates/
    ├── minipi-domain/src/lib.rs
    ├── minipi-pi/src/lib.rs
    ├── minipi-backend/src/lib.rs
    ├── minipi-i18n/src/lib.rs
    └── minipi-ui/src/lib.rs
```

Each library directory also owns a Cargo manifest and the modules/resources/tests expanded in the parent tree. This compact tree is not permission to leave empty libraries.

## Cargo configuration

```toml
[workspace]
resolver = "3"
members = [
    "apps/minipi-desktop",
    "crates/minipi-domain",
    "crates/minipi-pi",
    "crates/minipi-backend",
    "crates/minipi-i18n",
    "crates/minipi-ui",
]
default-members = ["apps/minipi-desktop"]
exclude = ["vendor/gpui-base"]

[workspace.package]
version = "0.1.0"
edition = "2024"

[workspace.dependencies]
minipi-domain = { path = "crates/minipi-domain" }
minipi-pi = { path = "crates/minipi-pi" }
minipi-backend = { path = "crates/minipi-backend" }
minipi-i18n = { path = "crates/minipi-i18n" }
minipi-ui = { path = "crates/minipi-ui" }
gpui-kit = "0.7.0"
markdown = "=1.0.0"

[patch.crates-io]
gpui-base = { path = "vendor/gpui-base" }
```

This example reflects the refreshed live patch. A0 determines the accepted implementation baseline: retain this root patch and exclusion when present; omit them if that accepted baseline has removed the patch. Do not change dependency source or vendor contents to match a stale example.

Add other shared dependencies with their actual baseline version/features; each member inherits only what it uses. Preserve the exact GPUI dev constraint in test-owning members with `gpui-kit = { version = "=0.7.0", features = ["test-support"] }` instead of loosening it through workspace inheritance. Preserve root-only patch/profile configuration from the accepted baseline.

Keep one root lockfile and target directory. Initially refresh only workspace path-package entries, then validate with `--locked`. The desktop member explicitly declares `[[bin]] name = "minipi-ui"`. A temporary intact desktop package can declare `[lib] name = "minipi_ui"` until the final UI member owns that library name; never retain duplicate owners.

## API and lifetime treatment

Preserve internal `crate::ui` ancestry and current AppView/controller/task ownership. Use narrow exports for real backend operations needed by UI; audit foreign inherent impls, public type visibility, test helpers and macro paths. Serializable appearance identities move to domain, with UI re-exports/helpers preserving callers and wire compatibility.

Keep files/persistence/workspace modules together in backend. Move only config/service construction from `app`; the GPUI launch wrapper stays in UI. Domain's Pi-dependent test assertions move to Pi integration tests without losing pure domain unit coverage.

## Resource and test seams

Rehome catalogs to i18n, JSON fixture to Pi, architecture/performance tests to UI and the registered native example to desktop. Preserve embedded helper bytes. Rewrite Node harness paths while keeping both `.mjs` files adjacent. Rehome test-only deferred rename support to UI so dependency `cfg(test)` is not assumed. Update the architecture scanner to actual member roots and its exact performance include exception.

The native example declares the checkout-relative renderer `#[path]` at file root before using it inside its inline `native` module. Preserve the public `minipi_ui::theme` seam and current verification environment inputs.

## Compatibility and rollback

Preserve metadata version 3, enum defaults/wire names, neutral dock geometry/payloads, first-prompt startup and generation/close deadlines. Snapshot the actual dirty contents outside the checkout; restore only child-owned edits from that snapshot. HEAD or the index is not a substitute for unstaged/untracked source. Stop a batch on an unresolved API/resource seam rather than reporting a partial extraction complete.
