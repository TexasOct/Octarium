# Test-only ownership assertion contract

The authorized repair changes only the leakage block in
crates/minipi-backend/src/persistence/tests/split.rs::plan_generation_splits_appearance_layout_and_registry_by_owner,
plus a private structural validator and additive controls in the same test file.
Original exact owner/value/equality assertions and every other original test body
remain intact. Production persistence/API/backend/domain/Pi/UI/Cargo and accepted
snapshot/preferences/settings/opening/prompt/release/queue code remain protected.

## Root cause and structural contract

BackendStateV1 serializes version/generation/backendId/revision/projects/workspaces.
ProjectId is a canonical root string used both as a projects map key and as a
registry value. The original encoded.contains checks falsely reject legitimate
paths/metadata containing appearance/themePreset/activeWorkspace/snapshot/navigator.
Migration already puts preferences, ordering and snapshots in the client document.

The test-private validator checks JSON field keys recursively at the root and
inside every project/workspace record, including arrays and nested objects. Only
identity keys immediately beneath the root projects/workspaces maps are exempt;
their record contents are still checked. Registry string values remain unrestricted
by this ownership assertion. Keep the five original forbidden families, covering
snapshot/snapshots and navigator fields, and add layout/dock/draft/order/locale and
related client presentation families. This is assertion logic, not another schema,
migration, serializer or production policy.

The original test retains serde_json::to_string and parses those actual bytes for
structural inspection. Positive controls use actual plan_generation and rich_v3,
a canonical root containing all five original words, matching workspace identity
and registry metadata containing those words. Assert backend registry equality and
client preferences/selection/order/layout equality. Negative controls inject field
keys into serialized root, project and workspace objects, including deeper arrays/
objects, and prove the same validator rejects each. Test values are never written
as production documents.

## Evidence and review boundary

Fresh before capture in /tmp/mpi-check/ownership-cb92 matches all494 entry files
and modes from snapshot-completeness-start-YHovYG, with zero drift. Exact index and
cached patch are recaptured, not restored. The staged index remains nonempty.
Original snapshot delivery/check reports and /tmp/mpi-check/snapshot-independent-7c56
are retained; the latter is copied to ownership-cb92/preserved-review.

The predecessor full backend result334/1 exit101 remains failed. Its separately
authorized neutral-TMPDIR335/0 run establishes352 distinct passes with API17 on
those earlier frozen inputs; it does not repair the brittle assertion. The checker
found no bounded snapshot defect but retains REWORK in manualNotes. Its acceptance
fields contain no machine-readable verdict. No docs acceptance stage launched.

This successor runs the full backend suite under a stable directory containing
snapshot-appearance-themePreset-activeWorkspace-navigator, plus API regressions,
strict API/backend Clippy and scoped read-only formatting/whitespace. Preserve
actual logs/exits/counts, frozen inputs/modes/dependencies/index/cached patch and
original assertion inventories. Do not recount snapshot/session filters beyond
their inclusion in full backend. Parent must obtain a fresh independent four-field
verdict under the checker's explicit read-only policy before acceptance docs.

UI521/18, workspace fmt1, native/installed-SDK/provider, host rebinding, extension
replies, B2-L3/B3/B4/B5 and whole-task acceptance remain open. Historical semantic,
infrastructure, index/report and test failures retain their original verdicts.
