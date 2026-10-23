# macOS/Linux integration implementation and validation

## Result and contract

Integration fixes review F1–F3 under the latest MiniPi-only contract. Production bundle lookup, manifests and exact pins are removed. Both installed apps and developer binaries discover one user-managed Node/Pi installation, lazily shared by live/offline consumers. Explicit invalid selections still fail without fallback. Absolute Node plus metadata CLI entrypoint and separate RPC argv remain intact; existing session/credential/plugin/process ownership remains intact.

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

Commands ran from `/Users/texas/Workspace/minipi-ui` on native macOS arm64. Saved logs below are under ignored `target/distribution/`, prefixed `integration-`.

| Command | Final result | Log suffix |
| --- | --- | --- |
| `cargo fmt --all -- --check` | PASS | fmt.log |
| `cargo check -p minipi-pi --all-targets --locked --offline -j1` | PASS | check.log |
| `cargo clippy -p minipi-pi --all-targets --all-features --locked --offline -j1 -- -D warnings` | PASS | clippy.log |
| `cargo test -p minipi-pi --all-targets --locked --offline -j1 -- --test-threads=1` | 129 unit PASS, 3 existing ignored; 28 integration PASS | pi-tests.log |
| `node --test crates/pi/src/offline-settings.test.mjs` | 43 PASS, 14 installed tests skipped | node.log |
| Same Node command, `MINIPI_PI_SDK_PATH` selecting host managed coding-agent 1.4.0 | 57 PASS, zero skipped | node-installed.log |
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

- `/Users/texas/Workspace/minipi-ui/target/distribution/minipi-only/darwin-arm64/MiniPi.app`
- `/Users/texas/Workspace/minipi-ui/target/distribution/minipi-only/darwin-arm64/MiniPi-0.1.0-macos-arm64-unsigned.dmg`

Same stage contains build-provenance.json, SHA256SUMS, MiniPi.app-SHA256SUMS and Cargo notices/inventory. App has no runtime/node_modules payload. Prior stage was preserved under timestamped `darwin-arm64-before-integration-*`; obsolete bundled spike remains excluded. Production runtime source was rebuilt; later edits affect tests/docs/workflow only.

## Final independent review

The final focused read-only review passed after integration: F1 (installed app
requiring a missing bundled manifest), F2 (missing strict Pi minimum), and F3
(missing SDK/CLI capability checks) are closed. No new P0/P1/P2 findings were
reported. The reviewer independently reran resolver and SemVer/capability
regressions and the installed SDK suite (57 passing tests). This accepts the
reviewed code changes, not native platform or public release readiness.

The parent also verified that the current app and DMG exist, the installer SHA256
matches `SHA256SUMS`, the MiniPi-only app layout passes, and `git diff --check`
passes. No commit or release was made.

## Remaining gates

Finder/GUI PATH, installed-artifact catalog/history/live provider RPC, prompt/abort/close/child cleanup, GUI upgrade retention, native Linux release/install/GUI/X11/Wayland, oldest macOS and credentialed signing/notarization/Gatekeeper remain unperformed. CLI help is weaker evidence than live RPC. Workflow parsed and constituent commands passed locally; remote execution is not claimed. No signing credentials were available. Generic icon/provisional publisher and redistribution-license confirmation remain inherited release limitations. No Windows expansion or public publishing.
