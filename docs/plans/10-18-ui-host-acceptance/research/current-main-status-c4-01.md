# Current main integration — C4 and Desktop

The frozen C4 delta is included in main: exactly 35 source paths (3 Framework tests/guide, 32 research artifacts) match their frozen bytes and modes. Historical matrices, original failures, logs and receipts remain unchanged; see [the original matrix](acceptance-matrix.md). Main migration evidence is outside the repository in `main-integration-c4-01/migration-audit.json`.

The new main-source Framework batch passed on 2026-10-19: scoped rustfmt for both changed test files, all-target tests (34 passed), doc tests (1 passed), and all-target/all-feature Clippy with `-D warnings`. Commands used the main cwd, private `main-target`, locked/offline resolution, one Cargo job and one test thread. Raw command, log, exit, source manifests and process observations are in `main-integration-c4-01/validation/c4-*`.

A separate Desktop repair revision replaced the demonstrated missing legacy `minipi_workspace_ui::app::open_app` entry with native composition over C2 launch and the retained AppView. `desktop-check-05` and `workspace-check-01` both passed with all targets, locked/offline resolution and one job. These are compiler results, not native interactive acceptance. The original compiler failures and the subsequent source revision are preserved separately in `desktop-startup-repair-01` and validation receipts.

C1–C3's earlier 40-path inclusion and 71-test evidence remains historical evidence for its original source. Later Desktop changes to those owners are a separate authorized revision. Externally changed staging layers were preserved and sealed; no integration step restored an older index or wrote the normal index. Source-format and local lock-edge drift was audited, with its actor left unknown.

AC1–AC10/native acceptance remains open. AC7 unavailable-reason/Retry, Files mixed-page routing, native interaction, the full original Workspace-engine retirement and the new Subagents/Agent production integration require their own evidence. A new compilation PASS does not turn earlier pending acceptance rows green.
