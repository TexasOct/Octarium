# B5 continued test coverage

## Scope and inputs

The user requested continued testing after warning cleanup and module splitting.
This run tests the current checkout, including test revisions made after the
previous warning-cleanup receipts. No Rust, JavaScript, test or dependency source
is changed by this verification pass. B1–B4 behavior and the staged index remain
protected; whole-B5 acceptance is not asserted.

Raw logs and receipts originated at `/tmp/minipi-continued-tests-aNw8ug`.
Durable copies are stored at
`/Users/texas/Workspace/.minipi-ui-recovery/b5-ui-capabilities-74z5ai13/continued-testing-aNw8ug`.
`source.before.json` inventories 547 repository inputs with SHA-256 and modes.
Final comparison reports no source/mode drift and an identical raw Git index.
This is a bounded repository inventory, not an exact compiler input graph or
a duplicate of external dependencies.

## Commands and results

Cargo targets run serially with `--all-features --locked --offline -j1` and
`--test-threads=1`, using `/tmp/minipi-b5-target-74z5ai13` and stable `/tmp`
temporary roots. Every target has its own command, stdout, stderr and exit
receipt. Compiler JSON retains the actual test executable paths.

| Target | Passed | Failed | Ignored | Result |
| --- | ---: | ---: | ---: | --- |
| Sessions `retained_sessions` integration | 1 | 0 | 0 | Exit 0 |
| Sessions `subagent_stream` integration | 2 | 0 | 0 | Exit 0 |
| Sessions library | 420 | 107 | 40 | Exit 101 |
| Backend library | 699 | 0 | 0 | Exit 0 |
| API library | 11 | 0 | 0 | Exit 0 |
| API `service_semantics` | 20 | 0 | 0 | Exit 0 |
| API `settings_display` | 1 | 0 | 0 | Exit 0 |
| Domain library | 31 | 0 | 0 | Exit 0 |
| Pi library | 124 | 0 | 3 | Exit 0 |
| Pi `domain_projection` | 26 | 0 | 0 | Exit 0 |
| i18n library | 17 | 0 | 0 | Exit 0 |
| Shared UI library | 14 | 0 | 0 | Exit 0 |
| UI architecture | 14 | 0 | 0 | Exit 0 |
| Desktop binary unit target | 0 | 0 | 0 | Compiles/runs, no test cases |

The full Sessions failure-name set is identical to the previous 107-name set.
The current run is fresh evidence for its current inputs; the earlier original-
source control remains evidence under its own captured inputs.

Additional targets:

- `native_input_width`: exit 0 with 48 printed CoreText observations and its
  original raw-system-font negative control. `native_markdown_width`: exit 0
  with 24 containment observations and one overwide negative control. Both use
  native font measurement with TestWindow, not actual desktop windows. They
  are standalone harnesses, not 73 Rust unit-test cases.
- Node offline-settings tests with installed Pi SDK 1.3.0: **42 passed, 0 failed,
  0 skipped**. Fixture homes/stores and local HTTP providers are isolated.
  The preceding default run had 30 passes and 12 SDK-dependent skips; do not
  add those 30 overlapping cases to 42.
- An initial attempt selected the context runtime's Bun executable and failed
  before registering the Node tests (`test is not a function`). Preserve that
  launch failure separately from the corrected explicit-Node execution.
- Final workspace/all-target/all-feature Clippy with `-D warnings`: exit 0,
  no project compiler diagnostics. Cargo still reports the upstream future
  incompatibilities in `block 0.1.6` and `nix 0.28.0`.
- Workspace doctest command: exit 0, zero doctest cases in all eight libraries.
  This adds no executed behavior cases.

## Workspace abort and complete inventory

The ordinary Workspace library command again aborts during
`selected_panel_end_uses_product_close_coordinator`: the retained Backend owner
refuses a workspace absent from its registry, then cleanup panics on a poisoned
mutex. Preserve exit 101 and SIGABRT; there is no completed suite summary.

The same Cargo-produced executable enumerates **330** tests. Before the abort,
the ordinary process completes **127** statuses: **104 passed, 13 failed,
10 ignored**. The remaining **203** names run serially in separate processes,
using exact original names and assertions, with one finite timeout per process:
**160 passed, 19 failed, 9 crashed, 15 ignored**, with no timeouts.

`workspace-coverage.json` and `.tsv` join these disjoint name sets once:

| Status | Distinct Workspace names |
| --- | ---: |
| Passed | 264 |
| Assertion failure | 32 |
| Process crashed | 9 |
| Ignored | 25 |
| Total | 330 |

There are no missing or duplicate names. This is complete inventory accounting
across the aborted original process and isolated remainder, not a successful
full-suite rerun or evidence of cross-case ordering correctness. The test
executable hash is unchanged across isolated execution.

The original thirteen assertion failures were also replayed individually to
recover diagnostics that the suite abort prevented libtest from printing.
Twelve fail again; one passes in isolation:
`ui::app::tests::client_preferences::new_project_beside_selected_workspace_saves_both_worksets`.
That case is additional to the previous run's twelve pre-abort failures. Its
passing replay does not erase the original failed receipt or establish a fix;
test ordering/timing remains to be diagnosed. These replays add no distinct
cases to the 330-name inventory.

## Actionable failures and limits

`workspace-failures.json` retains all 41 failing/crashed names with their phase,
diagnostic, and individual replay receipt where applicable. Nineteen encounter
the explicit unregistered-workspace fixture error. The shared test helper
`register_test_service_snapshot` changes client metadata, whereas
`install_test_sessions` acquires a real Backend workspace; metadata insertion
alone does not establish that backend registration.

Other failures include close settlement, project removal/persistence, startup
observation, syntax rendering, painted tab Copy/focus, and Subagent control and
placement. Their assertions remain unmodified. The previously unexecuted cases
are newly observed results, not all proven pre-existing failures. They require
fixture/behavior diagnosis before claiming product acceptance.

This verification closes the missing test-coverage inventory after the abort.
It does not repair the failing fixtures, remove intentional ignores, establish
native OS event acceptance, or complete the B5 extraction task.
