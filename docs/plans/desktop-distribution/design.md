# Desktop packaging and distribution proposal

Status: macOS/Linux Octarium-only packaging and runtime integration implemented;
scoped regression checks and a rebuilt macOS app/DMG passed. Native GUI/provider,
Linux installation and credentialed signing acceptance remain pending. See the
[implementation and validation record](implementation.md) for current evidence.
Formal macOS arm64 packaging and protected draft-only release CI are implemented
for review; credentialed execution and native acceptance remain pending. See the
[formal release runbook](macos-release.md).
The proposal below is historical, superseded for this seam.
The user subsequently selected Octarium-only packages: no bundled Node, Pi CLI/SDK
or plugins; use a user-managed compatible Node and Pi strictly newer than 1.2.0.
Windows is excluded from this implementation. See the current
[packaging runbook](packaging.md) for commands, artifacts and acceptance limits.
Bundled-runtime recommendations below are historical and are not current policy.
This plan describes the inspected working tree, including local changes. It does
not establish that the current application builds or runs on all three platforms.

## Objective and recommended decisions

Deliver Octarium as an installable native desktop application for macOS, Windows,
and Linux. Keep the Rust/GPUI architecture. Use a common runtime payload contract
and native build jobs, with different installers per platform.

- Standard download: include a pinned Node runtime and a pinned Pi installation
  containing both CLI and SDK. A machine without Node/npm/Pi must be able to open
  the application, load its model catalog, and read supported saved sessions.
  Provider authentication and workspace tools remain separate prerequisites.
- Advanced configuration: allow an explicitly selected external Pi installation
  after validating its CLI, SDK, and Node as one compatible runtime. Do not
  silently combine independently discovered components.
- Initial channel: direct downloads through GitHub Releases, assuming the
  repository's hosting and release permissions support it. Otherwise use the
  existing project download host with the same artifact contract.
- Packaging candidate: Cargo Packager, pinned to an evaluated version. Run a
  short packaging spike before adopting it; its official guide labels it public
  preview [S1]. It handles ordinary native binaries and the proposed formats;
  adopting Tauri or Electron is unnecessary.
- Publish macOS first, Linux next, Windows after its runtime blockers are fixed.
  Build/test Windows early rather than deferring discovery until launch.
- Start with version checks and manual installation of a new release. Introduce
  automatic installation only after signed upgrades and recovery are proven.

These are recommendations, not already implemented product guarantees.

## Current repository evidence

| Finding | Evidence | Consequence |
| --- | --- | --- |
| Native Rust workspace, edition 2024, version 0.1.0, GPUI Kit 0.7.0 | [workspace manifest](../../../Cargo.toml) | Package a native binary, not a web frontend. Preserve Cargo.lock. |
| Binary is `octarium-ui`; desktop crate owns startup | [desktop manifest](../../../apps/octarium-desktop/Cargo.toml), [bootstrap](../../../apps/octarium-desktop/src/composition/bootstrap.rs) | Put platform entry points and bundle lookup at desktop composition. |
| No checked-in `.github` workflows or installer/updater configuration found in the inspection | [README](../../../README.md), desktop manifest | Release automation must be introduced; external infrastructure remains unknown. |
| Pi defaults to `pi` or `OCTARIUM_PI_PATH` and starts with argv | [supervisor](../../../crates/pi/src/process/supervisor.rs), [RPC contract](../../spec/architecture/pi-rpc-gui-contract.md) | GUI launch cannot rely on an interactive shell PATH; retain argv-based execution. |
| Offline catalog and history launch external Node and import SDK internal files | [offline.rs](../../../crates/pi/src/offline.rs), [offline-settings.mjs](../../../crates/pi/assets/offline-settings.mjs) | A CLI executable alone does not establish SDK availability; bundle the package tree and dependencies. |
| SDK name is `@earendil-works/pi-coding-agent`; imports include `dist/core/*` and `pi-ai` | offline-settings.mjs | Pin and validate the entire dependency graph. Treat SDK upgrades as application compatibility changes. |
| Non-Unix terminal environment returns an explicit unsupported error | [terminal environment](../../../crates/backend/src/terminal/environment.rs) | Windows feature parity requires real implementation and acceptance. |
| Default session discovery reads HOME | [history index](../../../crates/pi/src/history/index.rs) | Add Windows home discovery and verify the same Pi data root is used throughout. |
| UI persistence has platform branches and environment overrides | [store](../../../crates/backend/src/persistence/store.rs) | Retain existing storage identities; no writes under installation directories. |
| Bridge scripts, localization, syntax assets already have embedded sources | [bridge](../../../crates/pi/src/process/liveness_bridge.rs), [catalog](../../../crates/i18n/src/catalog.rs), [syntax](../../../crates/ui-syntax/src/bundled.rs) | Verify release-mode installed resource behavior, including bridge extraction. |
| GPUI tests use virtual windows | README | Native installation, rendering, focus, clipboard, and terminal acceptance remain necessary. |

GPUI Kit advertises all three desktop platforms, but its versioned README does
not establish minimum OS versions [S6]. Upstream platform support is not evidence
that this application is already portable. Historical composition documentation
also explicitly leaves native/installed-SDK acceptance open; use current source
and the [runtime dependency boundary](../../spec/architecture/runtime-dependency-composition-contract.md)
when implementing discovery.

## Target and artifact matrix

The OS baselines below are initial test targets, not verified minimums. Finalize
them after inspecting the locked GPUI/Node/native dependency requirements and
running on the oldest proposed OS. Raise the baseline if necessary and record it
in release notes rather than promising untested backward compatibility.

| Platform | Initial architecture | Proposed test baseline | First public artifacts | Later |
| --- | --- | --- | --- | --- |
| macOS | Apple Silicon arm64 | macOS 13 or higher, subject to dependency verification | Signed/notarized `.app` in `.dmg` | Separate Intel x86_64 build if demanded and tested; universal bundle only if all runtime/native dependencies support both slices |
| Windows | x86_64 MSVC | Supported Windows 11 release | Authenticode-signed NSIS `.exe`, per-user installation | ARM64 native, enterprise MSI, winget |
| Linux | x86_64 GNU | Ubuntu 24.04 LTS initially | `.deb` and `.AppImage` from the same staged payload | aarch64, RPM, repositories/Flatpak if demand justifies them |

Windows 10 and arbitrary Linux distributions are outside the initial acceptance
matrix. AppImage compatibility still depends on system libraries and graphics;
it is not a universal Linux compatibility guarantee [S5]. Build against the
oldest supported userspace and test additional named distributions before listing
them as supported. Test both X11 and Wayland where the locked renderer supports
them, including a normal GPU session rather than only a headless runner.

Use names such as `Octarium-<version>-macos-arm64.dmg`,
`Octarium-<version>-windows-x86_64-setup.exe`, and
`Octarium-<version>-linux-x86_64.{deb,AppImage}`. Keep the binary name `octarium-ui`;
confirm the public app name, bundle identifier, icon set and publisher identity
before freezing installer identities.

## Runtime payload and discovery

Stage one payload per OS/architecture containing the application, Node, the Pi
package tree with production dependencies, license notices, and a runtime
manifest. Record app version, source commit, Rust toolchain, target triple,
Node version, Pi version, dependency lock hash and payload checksums. The exact
Node version must satisfy the pinned Pi version's engines requirement; current
upstream documentation requires Node 22.19 or newer [S4], which is not a reason
to float the bundled version to latest on every build.

Prefer native builds/assembly for every target, including any transitive Node
native modules and optional tool binaries. A copied macOS node_modules tree is
not a Windows/Linux payload. Audit dependency installation scripts, assets and
native modules before selecting the production install procedure. Do not run
npm installation on the user's first launch.

Proposed installed layouts:

| Platform | Application and private runtime | Mutable state |
| --- | --- | --- |
| macOS | `Octarium.app/Contents/MacOS/octarium-ui`; private runtime in conventional bundle code/resource locations, validated by signing spike | `~/.octarium` owned data; native Pi credentials remain native |
| Windows | `%LOCALAPPDATA%/Programs/Octarium/`, with private `runtime/` payload | `%USERPROFILE%/.octarium` owned data |
| Linux DEB | `/usr/bin/octarium-ui` entry, private payload under `/usr/lib/octarium-ui/`, desktop entry/icons under standard share directories | `~/.octarium` owned data |
| Linux AppImage | Relocatable AppDir with the same logical private runtime | Same `~/.octarium` policy; never write into mounted AppImage |

Resolve payloads relative to the executable/bundle, never cwd. Supply absolute
paths to both the RPC supervisor and offline helper through a shared resolved
runtime value. Recommended selection order: explicit user selection/validated
environment overrides, bundled runtime, then a diagnosed external discovery
fallback for developer/unbundled builds. Report missing or incompatible explicit
overrides; do not silently switch versions after an error. Show effective
Node/Pi/SDK versions and paths in diagnostics.

Replace the single executable-path assumption with an executable plus argv-prefix
launch specification where needed: the bundled CLI should launch as absolute
`node[.exe] <absolute Pi entrypoint> --mode rpc ...`. Resolve the entrypoint from
the pinned package metadata. Preserve the current argv safety contract and RPC
framing. Avoid building a shell command or depending on `pi.cmd` behavior.

Keep the Pi-owned agent/session root compatible with the user's existing Pi
configuration unless a separately specified isolation feature changes it.
Confirm credentials, trust, settings, extensions, sessions and shared CLI use
against the selected runtime. Bundling Pi must not create a second credential
store accidentally. Pi can write session migrations: test with copies of real
history and record whether an older release can still read it. App rollback
alone does not prove data rollback safety.

This standard bundle supplies the agent runtime, not every workspace tool.
Inventory Git, shell, search tools, and extension dependencies from the pinned
Pi package; bundle redistributable required tools or provide actionable setup
diagnostics. Verify shell/PATH behavior from Finder, Start Menu and Linux desktop
launchers. Preserve access to user-installed workspace tools without making the
private Node runtime depend on shell initialization.

## Platform work required before publication

**macOS:** Produce arm64 `.app`, application icon and stable bundle identifier.
Inspect all executable payloads, including Node and native modules, and validate
their code signatures. Apply Developer ID signing, secure timestamps and Hardened
Runtime, then notarize and staple the appropriate distribution containers [S2].
Determine Node JIT entitlements from the selected runtime and validate the actual
bundle; avoid blanket entitlement relaxation. Test Gatekeeper on a downloaded,
quarantined artifact and offline first launch. Do not modify bundle contents
after signing. Intel support requires its own runtime payload and acceptance.

**Windows:** First obtain a native compile/check baseline. Implement terminal
shell selection and ConPTY lifecycle through the PTY boundary; define supported
PowerShell/cmd behavior rather than translating Unix login-shell assumptions.
Fix home/session discovery, validate drive roots, UNC paths and Unicode/spaces,
and implement Node/CLI argv launch. Verify pipe draining, cancellation and process
tree cleanup; use an appropriate Windows ownership mechanism such as Job Objects
if required. Ensure no stray console window on GUI launch. Audit MSVC runtime
DLL dependencies and installer prerequisites. Use a per-user NSIS installer with
shortcuts and stable upgrade/uninstall identity. Sign first-party executables and
installer; inspect bundled third-party executable signatures. Signing does not
guarantee immediate SmartScreen reputation, including with EV certificates [S3].

**Linux:** Establish native build dependencies from the locked GPUI stack and
inspect dynamic dependencies of the installed binary and Node. Declare actual
runtime dependencies in the DEB. Build AppImage on the supported baseline;
exercise execution and extraction modes, graphics initialization, font rendering,
clipboard, IME and terminal behavior. Record any FUSE-related prerequisites or
fallback instructions based on the generated artifact. Add desktop entry,
categories, icons and uninstall behavior. Keep proprietary graphics drivers and
other host-dependent libraries outside the private payload where appropriate [S5].

## CI, release and upgrade policy

1. PR checks: formatting and the relevant Cargo checks from README, native
   platform compile checks, plus runtime resolution/launch/path tests as these
   boundaries are implemented. Reuse the locked dependency cache; prepare caches
   before using README's offline commands in a fresh CI environment.
2. Release candidate: a version tag such as `v0.1.0-beta.1` starts native macOS,
   Windows and Linux jobs for currently enabled targets. Use locked Rust and
   Node/Pi inputs and pinned packaging/action versions. Keep signing credentials
   in protected release jobs, away from untrusted PR execution.
3. Assemble payload, inspect dependencies/licenses, package, sign/notarize as
   applicable, then compute final artifact hashes. Produce `SHA256SUMS`, SBOM,
   runtime manifest and build provenance. Hashes alone are integrity metadata;
   signed distribution/provenance must bind them to the publisher.
4. Upload into a draft/prerelease. Perform installed-artifact smoke checks and
   native acceptance on the named OS matrix. Publish only validated targets;
   label experimental targets explicitly rather than implying parity.
5. Publish release notes with supported OS/architectures, known limitations,
   runtime versions, install/upgrade instructions and data compatibility notes.
   Promote the same tested artifacts, without rebuilding them after acceptance.

Use stable and beta channels with immutable versioned artifacts. Initial upgrade:
notify of a version and direct the user to its official download, then replace via
the installer with the application and child processes closed. An upgrade must
retain UI metadata, drafts, Pi settings, credentials and history; uninstall removes
application files by default and preserves user data. Cleanup of data requires an
explicit user action. Verify launch and retention after a failed/retried upgrade.

Later, evaluate Cargo Packager's updater or platform-specific alternatives after
the installer spike. Require a signed update manifest binding channel, target,
version and artifact hash, authenticated downloads, staging before replacement,
and recovery from interrupted installation. Upgrade app+Node+Pi+SDK together,
reusing the existing session/process shutdown boundary before replacement.
Do not race an in-place bundled Pi update against app updates. DEB/repository
installs should follow their package-manager update path, not self-overwrite
root-owned files. Define downgrade/data migration rules before advertising
automatic rollback.

## Implementation sequence and acceptance

| Step | Scope | Completion evidence |
| --- | --- | --- |
| 1. Compatibility and packaging spike | Native compile matrix; capture exact Node/Pi/SDK cohort; prototype Cargo Packager on all targets; measure package sizes; validate minimum OS and macOS embedded runtime signing | Reproducible internal artifacts plus documented blockers, target floors, dependency inventory and tool selection |
| 2. Runtime foundation | Shared runtime descriptor, bundled discovery, CLI argv prefix, offline reader integration, diagnostic errors, platform path fixes | Clean machine without Node/Pi loads catalog and history; selected runtime is consistent for both offline and live operations |
| 3. macOS beta | Complete bundle/icons, signing, notarization, DMG and first release automation | Downloaded arm64 artifact passes Gatekeeper, Finder launch, provider prompt/abort and install-over-install retention |
| 4. Linux beta | Baseline build, desktop integration, DEB/AppImage dependencies | Both artifacts run installed/from desktop on declared sessions; unsupported environments fail usefully |
| 5. Windows beta | Compile fixes, home resolution, native terminal, process cleanup, signed NSIS | Start Menu launch, Unicode paths, terminal resize/exit, prompt/abort/close and upgrade/uninstall all pass on clean Windows 11 |
| 6. Stable release | Consolidate supported matrix, license notices, provenance and release runbook | Every advertised target passes the same feature/upgrade checklist; no unresolved critical release blockers |
| 7. Distribution expansion | Update installation, Intel/ARM targets, package repositories/stores as justified | Each added mechanism has its own install/update/recovery evidence |

Do not estimate these steps as equivalent effort: Windows portability and nested
runtime signing are the main uncertainties. Step 1 should establish estimates.
Linux and Windows work can proceed independently once the shared runtime payload
contract is stable.

Every public artifact must pass: clean install with no global Node/Pi; ordinary
desktop launch; no-workspace startup; open workspace; offline catalog and history;
authenticated live prompt, stream, abort and resume; bridge-backed extension UI;
terminal start/input/resize/exit; child cleanup on app close; fonts/IME/clipboard;
spaces/non-ASCII paths; persistence/restart; install over previous release;
uninstall preserving user data; and installed runtime identity/signature checks.
Separate network-free startup from network-required provider calls. Virtual GPUI
tests supplement these checks but do not replace native acceptance.

## Items to confirm during the spike

- Publisher accounts, download host/repository visibility, signing credentials
  and stable bundle/installer identities.
- Audience requirements for Intel Macs, Linux ARM64, older OS versions, enterprise
  installation and shared system-wide installs.
- Exact Pi cohort and redistribution notices for Node, Pi, native modules,
  search tools and fonts; compatibility of user extensions and shared CLI data.
- Actual package size, startup latency, GPU requirements and oldest passing OS.

## Primary sources

Repository links above are current-state evidence. The following official sources
inform the proposal; their capabilities must still be tested in this application.

- [S1: Cargo Packager guide](https://docs.crabnebula.dev/packager/) and
  [configuration](https://docs.crabnebula.dev/packager/configuration/): supported
  formats, preview status, resources, signing options and installer modes.
- [S2: Apple notarization](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution)
  ([Markdown](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution.md)):
  Developer ID, executable signatures, timestamps and Hardened Runtime.
- [S3: Microsoft SmartScreen reputation](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation):
  reputation remains distinct from valid signing; EV does not grant a bypass.
- [S4: Pi coding-agent README](https://github.com/badlogic/pi-mono/tree/main/packages/coding-agent):
  package identity, installation options and documented Node requirement.
- [S5: AppImage concepts](https://docs.appimage.org/introduction/concepts.html):
  dependency bundling and oldest-supported-system build guidance.
- [S6: GPUI Kit v0.7.0 README](https://github.com/longbridge/gpui-kit/blob/v0.7.0/README.md):
  upstream desktop platform claims, without a minimum OS guarantee.
