# Current source map and extraction constraints

## Baseline clarification, 2026-10-06

The current accepted checkout uses registry GPUI Base 0.7.0. Cargo.toml SHA-256 is `199cf58fcc1b06f613017ddf44debb70508fe5fac385cfbbfdcec44802ef16aa`; Cargo.lock SHA-256 is `28803f82839b73e29cb009a2f0339a4529a584867acdd4b3ecb1b6e507a47375`. Both match the retained 224-input verification checkpoint. The local-patch observations and older hashes below are historical, not authority to restore vendor contents or overrides. Workspace implementation must preserve the accepted registry source; A0 still requires a fresh source/test inventory and child approval.

## Initial observation and refreshed baseline

The checkout remains a single `octarium-ui` Cargo package on `main`, with `src/lib.rs` and `src/main.rs`. No `apps/` members exist; `crates/` is empty. The previous root workspace plan was not found during task creation. Reconstructing these task artifacts does not authorize restoring deleted historical files.

The initial read observed no vendor directory or Cargo patch and registry resolution for GPUI Base. Independent review and a fresh read subsequently observed `vendor/gpui-base/Cargo.toml`, the root `[patch.crates-io] gpui-base = { path = "vendor/gpui-base" }`, and Base 0.7.0 without a registry source in the lockfile. This is concurrent baseline drift, not an edit made by this planning task.

The refreshed manifest declares regular `gpui-kit = "0.7.0"`, dev `gpui-kit = "=0.7.0"` with `test-support`, and `markdown = "=1.0.0"`. Kit/Component 0.7.0 resolve from crates.io, Base 0.7.0 resolves locally, and Markdown remains 1.0.0. Refreshed manifest SHA-256 is `6ab3390d3711682c1efff739703c4f1daf241e8d0173aff0d819782d95a1dddb`; lockfile SHA-256 is `451ddc2ae2bffdf0910f0baabebd3852da9967ae2221242f5b0c2b37cb936005`.

A0 must refresh and accept manifest, lockfile and vendor contents again before migration. Preserve any patch present in that accepted baseline at the workspace root and exclude its package from workspace membership. If the accepted baseline has no patch, do not manufacture one from history. Never switch the dependency source as a side effect of workspace extraction.

## Source ownership

| Source | First-stage owner | Treatment |
| --- | --- | --- |
| `src/main.rs` | desktop | Keep binary name, GPUI init, theme registration, bundled assets |
| `src/lib.rs` | member facades | Distribute every exported root family; no root tests left behind |
| `src/domain/**` | domain | Root becomes lib; projections remain; split Pi-dependent tests |
| `src/pi.rs`, `src/pi/**` | Pi | Root becomes lib; preserve protocol/process/history/offline modules |
| `src/files/**` | backend files | Keep containment, fingerprints, editor I/O, tree and draft policy |
| `src/sessions/**` | backend sessions | Plain resources, provenance and receipts; no runtime-owner rewrite |
| `src/workspaces/**` | backend workspaces | Neutral snapshots, registry, validation and mount policy |
| `src/persistence/**` | backend persistence | Existing metadata schema, atomic writes, drafts and coordinator |
| `src/settings/**` | backend settings | Pure locale resolution |
| `src/app/services.rs`, pure StartupConfig | backend app | Separate config/services from GPUI launch |
| GPUI part of `src/app/**` | UI app | Compatibility launch facade |
| `src/theme/**` | UI theme plus domain identities | Serializable enums to domain; palettes/helpers remain UI |
| `src/ui.rs`, `src/ui/**` | UI | Preserve ancestor scope, retained entities, controller and close owners |
| `src/i18n/**`, `locales/**` | i18n | Embedded resources follow the crate; preserve catalog bytes/contracts |
| `tests/ui_architecture.rs` | UI integration test | Replace root-path assumptions with explicit member/workspace locations |
| `tests/fixtures/pi_get_entries.json` | Pi fixture | Protocol-to-domain integration consumer |
| `tests/fixtures/session_performance_fixture.rs` | UI fixture | Preserve the test-only include and exact architecture allowlist |
| Registered native Markdown fixture | desktop example | Rehome from active task research; replace absolute renderer source path |
| `vendor/gpui-base/**` and root Cargo patch, when present in the accepted baseline | Retain root location | Preserve live contents/patch; exclude package from workspace membership |

## Known extraction hazards

1. `UiStateV3` imports GPUI-adjacent theme enums. Move their identities once, keep serde names/defaults, and use UI helpers for foreign inherent methods.
2. Files and persistence use each other's draft/fingerprint types; keep both modules in backend during Phase A.
3. Domain session tests consume Pi decoding. Move integration assertions to Pi without a reverse domain dev-dependency or loss of private-state unit assertions.
4. `pub(in crate::ui)` and `Context<AppView>` couple UI modules. Preserve the subtree initially instead of widening every field or splitting all UI crates at once.
5. `DeferredIntent::Rename` in `src/sessions/runtime/host.rs` is test-only, and controller compatibility tests consume it. A dependency does not inherit the caller's `cfg(test)`. Move compatibility-only rename/queue/retry support to UI test ownership, preserve production bookkeeping and existing assertions, and check normal plus UI test builds without hidden features.
6. `src/pi/offline.rs` launches Node at `/src/pi/offline-settings.test.mjs`. After moving scripts to the Pi member's `src/`, change the suffix to `/src/offline-settings.test.mjs`. Keep the production and test `.mjs` scripts adjacent, and require Node or `OCTARIUM_NODE_PATH` for the retained regression test.
7. The native fixture has an absolute `#[path]` to `src/ui/sessions/panel/markdown.rs`. Rehome it under desktop examples and declare a relative path module at file root before importing it inside `native`.
8. Virtual workspace roots do not own integration tests/examples. Reattach every target and preserve the only permitted performance-fixture test include.
9. Regular and dev GPUI version declarations differ. Share the regular dependency, but keep the exact dev declaration where needed rather than silently loosening it through inheritance.
10. Existing tests/native acceptance are not assumed green. Capture fresh baseline results and known failures before attributing a failure to extraction.

## Live spec references

Use `.trellis/spec/backend/ui-module-guidelines.md`, `workspace-switch-contract.md`, `workspace-dock-snapshot-contract.md`, `pi-rpc-gui-contract.md`, `session-settings-contract.md`, `markdown-rendering-contract.md`, `i18n-key-contract.md`, `quality-guidelines.md`, and `gpui-window-chrome.md`.

The UI hierarchy and stable launch boundaries, dormant session startup, model/thinking selection, exact generation release, neutral dock wire compatibility, file save/draft policy, selection/virtualization, and localization assertions must follow the code to its new package. Refresh live spec paths after implementation; leave archives unchanged.
