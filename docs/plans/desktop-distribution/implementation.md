# macOS/Linux integration implementation and validation

## Result and contract

Integration fixes review F1–F3 under the latest Octarium-only contract. Production bundle lookup, manifests and exact pins are removed. Both installed apps and developer binaries discover one user-managed Node/Pi installation, lazily shared by live/offline consumers. Explicit invalid selections still fail without fallback. Absolute Node plus metadata CLI entrypoint and separate RPC argv remain intact; existing session/credential/plugin/process ownership remains intact.

The selected Pi version must have valid SemVer precedence strictly greater than 1.2.0. Selected Pi's Node engines and declared earendil dependency ranges remain authoritative; no arbitrary exact pi-ai equality is imposed. Probe imports required helper SDK function/class exports, builtInExtensions and pi-ai model exports without constructing services/sessions or loading user extensions. A bounded separate Node invocation executes the selected bin metadata target with `--help` in temporary HOME/cwd with isolated config/cache and compile cache disabled. It requires advertised `--mode ... rpc` and `--session-dir`. This explicit compatibility criterion rejects a non-CLI target but does not prove a provider conversation. Temporary help-probe state is removed in finally.

## Exact integration-owned edits

- `crates/pi/src/runtime_resolution.rs`: remove bundle policy; installed-layout, stale-payload, absolute argv and explicit-error tests.
- `crates/pi/src/offline-settings.mjs`: strict SemVer minimum, actual SDK imports/exports and CLI help compatibility.
- `crates/pi/src/offline-settings.test.mjs`: eight SemVer fixtures, three negative capability fixtures, installed identity wording.
- `.github/workflows/desktop-artifacts.yml`: pinned setup-node test tool and runtime regression step before packaging. CI Node 24 is not a distributed dependency pin.
- `docs/plans/desktop-distribution/design.md`: current status and evidence link above historical proposal.
- `docs/plans/desktop-distribution/packaging.md`: implemented runtime contract and CLI criterion.
- `docs/plans/desktop-distribution/implementation.md`: durable evidence.

All unrelated local work is preserved. No reset/staging/commit/publishing/subagents. All 41 initial staged path names remain identical; worker staged nothing. The index remains intentionally nonempty.

## Validation

Commands ran from `/Users/texas/Workspace/octarium-ui` on native macOS arm64. Saved logs below are under ignored `target/distribution/`, prefixed `integration-`.

| Command | Final result | Log suffix |
| --- | --- | --- |
| `cargo fmt --all -- --check` | PASS | fmt.log |
| `cargo check -p octarium-pi --all-targets --locked --offline` | PASS | check.log |
| `cargo clippy -p octarium-pi --all-targets --all-features --locked --offline -- -D warnings` | PASS | clippy.log |
| `cargo test -p octarium-pi --all-targets --locked --offline -- --test-threads=1` | 129 unit PASS, 3 existing ignored; 28 integration PASS | pi-tests.log |
| `node --test crates/pi/src/offline-settings.test.mjs` | 43 PASS, 14 installed tests skipped | node.log |
| Same Node command, `OCTARIUM_PI_SDK_PATH` selecting host managed coding-agent 1.4.0 | 57 PASS, zero skipped | node-installed.log |
| `python3 -m unittest discover -s packaging -p 'test_*.py' -v` | 5 PASS; Linux tools mocked | packaging-tests.log |
| `python3 -m py_compile packaging/distribute.py packaging/test_distribute.py` | PASS | no output |
| `uv tool run ruff check --select E,F,I packaging` | PASS | ruff.log |
| Ruby YAML.load_file of workflow | PASS syntax only; no remote CI execution | workflow.log |
| `python3 packaging/distribute.py` | locked release build and app/DMG PASS | build.log |
| `python3 packaging/distribute.py --verify <app>` | stage and mounted app PASS | tool output |
| `codesign --verify --deep --strict <app>` | stage and mounted app PASS, ad-hoc only | tool output |
| `hdiutil verify <dmg>` | PASS | dmg-verify.log |
| `hdiutil attach -readonly -nobrowse -plist <dmg>` | mounted app layout/signature/Applications link PASS; detached | dmg-attach.plist |
| Python hashlib installer-manifest recomputation | PASS | tool output |
| `git diff --check`; initial/final staged-path comparison | PASS | no output |

SemVer cases reject 1.1.0, 1.2.0, 1.2.0+build, 1.2.0-rc.1 and invalid; accept 1.2.1, 1.3.0-rc.1 and 2.0.0+build.7. Explicit fixtures have an unrelated managed fallback present. Missing export, broken dependency import and empty CLI fail without a real Pi installation. Fixtures use npm's bundled SemVer library: standalone tests require Node plus npm; production uses selected Pi's dependencies. Installed tests confirm no home state created and retain existing provider/plugin/store checks.

During iteration, adding a managed fallback created `.pi` in the fixture itself, invalidating an empty-home assertion. Corrected to check expected fixture contents and unchanged managed-version mtime; final suites pass. Initial `python3 -m ruff` lacked the module; uv tool runner passed the same checks. Existing upstream block/nix future-incompatibility and hdiutil deprecation warnings do not fail assembly.

## Current artifacts

- `/Users/texas/Workspace/octarium-ui/target/distribution/octarium-only/darwin-arm64/Octarium.app`
- `/Users/texas/Workspace/octarium-ui/target/distribution/octarium-only/darwin-arm64/Octarium-0.1.0-macos-arm64-unsigned.dmg`

Same stage contains build-provenance.json, SHA256SUMS, Octarium.app-SHA256SUMS and Cargo notices/inventory. App has no runtime/node_modules payload. Prior stage was preserved under timestamped `darwin-arm64-before-integration-*`; obsolete bundled spike remains excluded. Production runtime source was rebuilt; later edits affect tests/docs/workflow only.

## Final independent review

The final focused read-only review passed after integration: F1 (installed app
requiring a missing bundled manifest), F2 (missing strict Pi minimum), and F3
(missing SDK/CLI capability checks) are closed. No new P0/P1/P2 findings were
reported. The reviewer independently reran resolver and SemVer/capability
regressions and the installed SDK suite (57 passing tests). This accepts the
reviewed code changes, not native platform or public release readiness.

The parent also verified that the current app and DMG exist, the installer SHA256
matches `SHA256SUMS`, the Octarium-only app layout passes, and `git diff --check`
passes. No commit or release was made.

## Remaining gates

Finder/GUI PATH, installed-artifact catalog/history/live provider RPC, prompt/abort/close/child cleanup, GUI upgrade retention, native Linux release/install/GUI/X11/Wayland, oldest macOS and credentialed signing/notarization/Gatekeeper remain unperformed. CLI help is weaker evidence than live RPC. Workflow parsed and constituent commands passed locally; remote execution is not claimed. No signing credentials were available. Generic icon/provisional publisher and redistribution-license confirmation remain inherited release limitations. No Windows expansion or public publishing.

## Formal macOS DMG CI implementation (current follow-up)

The formal packaging owner added mandatory `--formal-release` gates in
`packaging/distribute.py` with 14 passing mocked/native-layout tests; its
[handoff](../../../packaging/macos-release.md) defines the CI boundary. This CI
follow-up changes no packaging or Rust source. The earlier internal artifact
workflow remains unchanged, read-only and ad-hoc. Current work supersedes the
older statement above that CI has no signing provisioning: a separate protected
formal path now exists, pending credentialed execution.

New `.github/workflows/macos-formal-release.yml` accepts stable version tags,
validates Cargo version and clean/default-branch/event/tag source, pins action
revisions and checkouts, and splits read-only macOS signing from a separately
protected draft-only write job. `.github/workflows/macos_release.py` owns isolated
P12/P8/keychain setup, exact identity/Team/bundle preflight, search-list restoration
and always-cleanup, plus transferred-candidate hash/provenance gates. Its source
fetches use an ephemeral read token without persisted checkout credentials.
`.github/workflows/test_macos_release.py` exercises source/version/tag/clean-tree
rejection, missing credentials, scoped cleanup including failed restoration,
symlink rejection and final candidate hash/Accepted-evidence rejection.

The [formal release runbook](macos-release.md) defines required environment secrets,
variables, external environment/ruleset protection, administrator commands, strict
failure behavior, human draft approval and native acceptance. README, packaging
runbook and design status link it. No research content was changed.

Current local checks on native macOS arm64:

| Command | Result |
| --- | --- |
| `python3 -B -m unittest discover -s .github/workflows -p 'test_macos_release.py' -v` | 7 PASS; CI gates mocked, no real Apple credentials |
| `python3 -m unittest discover -s packaging -p 'test_*.py' -v` | 14 PASS |
| `uv tool run ruff check --select E,F,I,SIM117 .github/workflows/*macos*.py` | PASS |
| `PYTHONPYCACHEPREFIX=/tmp/octarium-ci-pycache python3 -m py_compile .github/workflows/macos_release.py .github/workflows/test_macos_release.py packaging/distribute.py packaging/test_distribute.py` | PASS; bytecode outside source tree |
| `go run github.com/rhysd/actionlint/cmd/actionlint@v1.7.7 -shellcheck= .github/workflows/macos-formal-release.yml .github/workflows/desktop-artifacts.yml` | PASS; ShellCheck unavailable/disabled, no remote CI run |
| `python3 packaging/distribute.py --help` | PASS; formal CLI advertised |
| `git diff --check`; `git diff --cached --name-only` | PASS; index empty for this follow-up |

Official GitHub environment/secret/Apple-signing docs, Apple DocC notarization
reference/TN2206, local security/notarytool/gh CLI help and upload/download action
revision remotes were inspected. An initial actionlint error caught unsupported
`runner` context in job-level env; the final helper derives its owned directory
from runner environment instead. An initial Ruff import/format failure was fixed;
final checks pass. No environment settings, secrets, tags, commits, staging,
pushes, deployment, draft creation or publication were performed. All unrelated
preexisting UI/archive/plan changes remain outside this task.

Final focused reviewer acceptance is recorded below. No actual credentialed signing,
Apple service submission, staple/Gatekeeper, quarantined/offline Finder install,
oldest OS, GUI/provider, release rights/artwork or remote CI success is claimed.
Historical internal native build hashes from the packaging handoff are ad-hoc
artifact evidence only and are not formal release evidence.

## Formal macOS integration review correction

The independent review returned REWORK for one reproduced P1 in
`packaging/distribute.py:verify_publisher`: `codesign -R` treated the requirement
source as a file path. Integration now prefixes that argument with `=`, retaining
the Developer ID certificate OID, exact Team ID and optional bundle identifier.
`packaging/test_distribute.py` adds exact app/DMG argument assertions and a native
macOS regression: Apple system code accepts `=anchor apple generic`, while the
full requirement with the fixture publisher rejects it with `code failed to
satisfy`, rather than a parsing/file error. Final independent focused re-review
returned PASS, superseding the earlier REWORK verdict: the reviewer independently
reran both targeted regressions (including the native test, not skipped), checked
the formal app/DMG/mounted-app call sites and fail-closed exception propagation,
and found no new P0/P1/P2 in the correction's direct scope.
No workflow/helper, Linux packaging or runtime discovery behavior was changed.
External Node, Pi strictly >1.2.0 and plugins remain user-managed.

Integration checks ran on native macOS arm64 at dirty HEAD
`26f499474443894f8b15b2b58998d778dcd9f30d`. Logs and the replayable local artifact
verification script are in ignored `target/distribution/formal-integration/`.
These are local checks, not credentialed release acceptance:

| Command/check | Result and evidence |
| --- | --- |
| `python3 -B -m unittest discover -s packaging -p 'test_*.py' -v` | 16 PASS, including native codesign regression; `packaging-tests.log` |
| `python3 -B -m unittest discover -s .github/workflows -p 'test_macos_release.py' -v` | 7 PASS; `ci-tests.log` |
| `uv tool run ruff check --select E,F,I packaging` | PASS; `ruff-packaging.log` |
| `uv tool run ruff check --select E,F,I,SIM117 .github/workflows/*macos*.py` | PASS; `ruff-ci.log` |
| `PYTHONPYCACHEPREFIX=/tmp/octarium-integration-pycache python3 -m py_compile packaging/distribute.py packaging/test_distribute.py .github/workflows/macos_release.py .github/workflows/test_macos_release.py` | PASS |
| `go run github.com/rhysd/actionlint/cmd/actionlint@v1.7.7 -shellcheck= .github/workflows/macos-formal-release.yml .github/workflows/desktop-artifacts.yml` | PASS; ShellCheck disabled/unavailable; `actionlint.log` |
| Actual `python3 packaging/distribute.py --formal-release`, with all four packaging variables removed from subprocess environment | Nonzero as required, listing all missing variables before build/staging; existing stage mtime unchanged; `formal-missing-credentials.log` |
| `python3 packaging/distribute.py`, with signing identity unset | PASS, current-source locked release build and ad-hoc app/DMG; `internal-build.log` |
| `cargo build --release --locked --bin octarium-ui --message-format=json` | PASS, confirms Cargo-reported executable; `current-cargo-build.log` |
| `python3 target/distribution/formal-integration/validate_artifacts.py` | PASS; 20 file-backed Mach-O section hashes match Cargo executable, staged/mounted layout and strict signatures, staged/mounted app checksum manifests, Applications symlink, installer checksum and `hdiutil verify`; detached in finally; `artifact-validation.json` and related logs |
| `git diff --check`; `git diff --cached --name-only` | PASS; no staged files |

The rebuilt internal artifact remains
`target/distribution/octarium-only/darwin-arm64/Octarium-0.1.0-macos-arm64-unsigned.dmg`.
Final SHA256 is
`b61472cfc5a452d69d1a6847d9e062e7918ce34ebe93f59efceed3f4657c2648`.
Its app, notices/inventory, app sums, installer sums and dirty-source provenance
are alongside it. The previous stage was preserved at
`target/distribution/octarium-only/darwin-arm64-before-final-integration-20261025-021658`.
Whole executable hashes differ after ad-hoc signing, including after naive
signature removal; comparison instead verifies every file-backed Mach-O section
against the current Cargo-reported executable (20 matching sections). Raw
executable hashes and section hashes are recorded in `artifact-validation.json`.
An initially overbroad SIM117 lint invocation found eight preexisting packaging
test style findings; the documented per-component lint scopes above pass. No
unrelated style or working-tree changes were made.

Required external configuration remains exactly the [release runbook](macos-release.md):
the five P12/P8/API secrets and three publisher/Team/bundle variables in protected
`macos-release`, additional protected `macos-release-draft`, reviewer/no-self-review/
no-bypass/tag restrictions, and protected default-branch/tag rulesets. CI provisions
the fourth packaging variable, `OCTARIUM_NOTARY_PROFILE=octarium-ci-notary`.
No credentials, environment settings, commits, staging, tags, pushes, drafts or
publication were performed here. Real Developer ID success, notarization Accepted
and log, staple/Gatekeeper, remote CI, quarantine/offline Finder drag-install and
launch, oldest macOS, GUI/provider/plugin/upgrade acceptance, publisher/artwork
and redistribution rights remain release-owner gates. Internal ad-hoc evidence
and the native CLI regression establish none of those gates.

The parent verified the rebuilt DMG exists, its SHA256 matches `SHA256SUMS`,
the Octarium-only app layout passes, and `git diff --check` passes. No external
configuration or publishing action was taken during this final verification.
