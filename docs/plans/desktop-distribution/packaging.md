# Internal macOS and Linux artifacts

Current implementation scope: **Octarium only** for macOS arm64 and Linux x86_64.
The latest user requirement supersedes both the original bundled-runtime proposal
and the intermediate proposal retaining pinned Pi/SDK: Node, Pi CLI/SDK and plugins
are user managed. Nothing installs, pins, downloads or upgrades those components
at application launch. Windows is excluded. These are internal acceptance artifacts,
not public releases or a claim of native Linux acceptance.

Users must install their own compatible Node and Pi agent **strictly newer than
1.2.0**, including the matching SDK and dependencies. Node must satisfy that Pi
installation's `engines.node` requirement. Plugins, authentication, trust, history
and workspace tools remain under their existing owners. GUI launches have a
restricted PATH: use the runtime owner's documented absolute overrides
`OCTARIUM_NODE_PATH`, `OCTARIUM_PI_PATH`, `OCTARIUM_PI_SDK_PATH` (`PI_PACKAGE_DIR` alias)
when discovery cannot find the installation. Set those in the GUI launch environment,
not only an interactive shell profile. Do not point CLI and SDK at different Pi
installations. A clean machine without Node/Pi can install/open the UI, but agent
features require those prerequisites; no offline bundled agent is supplied.
The shared lazy runtime resolver discovers one coherent user CLI/SDK installation,
enforces SemVer precedence strictly >1.2.0 (including newer prereleases), checks
Node against the selected Pi's engines and validates declared earendil dependency
ranges. It imports the helper's required SDK exports without constructing sessions
or loading user extensions. A bounded CLI `--help` probe in temporary HOME/cwd
requires advertised `--mode rpc` and `--session-dir` options. This is a compatibility
criterion, not proof of a real provider conversation. It does not require exact
pi-ai cohort equality. Explicit invalid selections fail without fallback; neither
macOS app layout nor stale historical runtime payloads select bundled components.
See [implementation evidence](implementation.md) for tests and remaining acceptance.

## Build and artifact layout

Install Rust/Cargo, Python >=3.11, native GPUI build dependencies and platform tools.
From the repository root, on **the actual target OS/architecture**:

```sh
python3 -m unittest discover -s packaging -p 'test_*.py' -v
python3 packaging/distribute.py
```

The command builds `octarium-ui`, `octarium-daemon` and `octarium-supervisor`
from their explicit packages with `--profile dist --locked`, uses Cargo-reported
artifact paths, derives the version from Cargo.toml, and stages only named inputs. No home
folders, credentials, sessions, external Pi or plugins are copied. Outputs are fixed
under `target/distribution/octarium-only/{darwin-arm64,linux-x64}`. Existing stage
directories cause failure; archive or remove that **specific generated directory**
before rebuilding. No environment variable controls a deletion target.
`build-provenance.json` records commit/dirty state, Rust version and Cargo.lock hash;
`SHA256SUMS` hashes completed installers, and layout checksums describe staged files.
Cargo dependency license metadata and available upstream notice files are shipped
under app Resources/licenses or /usr/share/doc/octarium-ui/licenses. The inventory
includes workspace/development graph entries and is not an exact linked-binary SBOM.
This repository has no top-level LICENSE; confirm project redistribution rights
and dependency notice completeness before public publication.
Integrity hashes alone do not authenticate a publisher. Native packaging is repeatable
from locked Rust sources but installers are not promised byte-for-byte reproducible
(signatures, filesystem metadata and DMG/AppImage tools can include timestamps).

macOS produces `Octarium.app` and `Octarium-<version>-macos-arm64-unsigned.dmg`.
Its executables are `Contents/MacOS/octarium-ui`, `octarium-daemon` and
`octarium-supervisor`; there is **no bundled agent runtime directory**.
All three executables participate in signing and layout verification.
The unsigned label means an ad-hoc signature for internal use, not Developer ID
or Gatekeeper approval. Bundle identifier `dev.octarium.ui` is provisional; the app
currently uses the platform's generic app icon. The declared macOS 13 floor is a
candidate, not oldest-OS validation. A signing identity and final publisher/icon
must be confirmed before public distribution.

Linux produces `Octarium-<version>-linux-x86_64.deb` and `.AppImage`. DEB installs the
three executables at `/usr/lib/octarium-ui/{octarium-ui,octarium-daemon,octarium-supervisor}`, a relative UI symlink at
`/usr/bin/octarium-ui`, desktop entry and scalable icon under `/usr/share`. AppImage
uses the same private executable location inside a relocatable AppDir; AppRun
preserves argv, spaces and the desktop process environment. Neither format supplies
Node/Pi. `dpkg-shlibdeps` derives linked dependencies from the actual native build;
explicit graphics/font dependencies cover common dynamically loaded libraries.
`ldd.txt` records link inspection of all three executables and missing libraries
fail the build; `dpkg-shlibdeps` includes each companion. AppImage
currently relies on the Ubuntu 24.04 graphics/library baseline rather than bundling
a cross-distribution system library set. Test each advertised distribution separately.

The workflow lists Ubuntu build packages; install the same packages locally.
Use `dpkg -i` (or `apt install ./file.deb`) for DEB. For AppImage, `chmod +x` and
execute it; where FUSE is unavailable use `--appimage-extract-and-run`, or extract
with `--appimage-extract` then run `squashfs-root/AppRun`. Verify in a normal desktop
session, not only a headless runner. No native Linux execution was performed on
the macOS implementation host.

## Signing, installation and upgrades

To use existing credentials in the macOS keychain, set `OCTARIUM_SIGN_IDENTITY` to
a Developer ID Application identity. The script signs Mach-O files from the inside
out with Hardened Runtime and secure timestamps, then signs the app. There is no
embedded Node/JIT entitlement. Set `OCTARIUM_NOTARY_PROFILE` to an existing
`notarytool` keychain profile to submit the DMG, wait for success and staple it.
No credentials are checked in. The separate protected formal CI provisions temporary
credentials; see the [formal macOS release runbook](macos-release.md). Signed-but-not-notarized builds
are labeled `signed`; do not infer notarization from the name. This optional path
requires separate credentialed native acceptance and Gatekeeper/quarantine testing.

Mount the DMG and drag Octarium to Applications. Close Octarium and its agent processes
before replacing the app; install a newer DEB via the package manager, or replace
the AppImage file. These manual upgrades replace Octarium only. Node/Pi/plugin
upgrades remain the user's responsibility. Existing UI metadata, drafts, Pi config,
credentials and sessions retain their existing locations. Uninstall removes app
files; deleting user state requires a separate explicit action. Verify upgrades
using copied history because a user-selected Pi may migrate session data.

## CI and acceptance limits

The separate [formal macOS arm64 workflow](macos-release.md) requires protected
environments, exact tag/Cargo/source gates and mandatory Developer ID signing and
notarization. It creates only a draft release for human/native acceptance. Its
implementation and syntax checks do not establish a credentialed CI run.

`.github/workflows/desktop-artifacts.yml` builds on native macOS arm64 and Ubuntu
24.04 x86_64, runs layout tests, extracts Linux installers and verifies their layout,
then uploads internal workflow artifacts. It has read-only repository permissions,
no signing secrets, no tag/release publishing, no deployment and no Windows job.
GitHub artifact downloads must preserve/re-establish AppImage executable permission.

Smoke tests reject bundled runtimes, node_modules, known auth/history paths and
escaping symlinks; accept relative Linux launch symlinks; and exercise DEB/AppDir
staging with mocked native tools. They do not validate graphics, GUI PATH discovery,
real provider calls or Linux package dependencies on an actual host. Before public
use, complete Finder/Linux desktop launch, missing prerequisite diagnostics,
user-installed Node/Pi >1.2.0 catalog/history/live RPC, plugins, terminal, abort/close,
child cleanup, Unicode paths, clipboard/IME, upgrade retention and uninstall checks.

The initial pinned-runtime spike under `target/distribution/darwin-arm64` is obsolete
and is excluded from all current artifact paths/uploads; do not distribute it.

On the implementation host (macOS 27.0 arm64), the locked release build and
Octarium-only app/DMG assembly passed. The DMG was mounted read-only; installed app
layout, ad-hoc signature and image/artifact checksums passed. Five packaging tests,
Python compilation and Ruff E/F/I checks passed. This does not establish GUI agent
behavior, macOS 13 compatibility, signing/notarization or native Linux acceptance.

## Tool evidence

Native tools were chosen over Cargo Packager's preview/configuration abstraction
for explicit no-runtime layout, dependency inspection and nested signing. No Cargo
Packager schema is assumed. Configuration was checked against official sources:

- [Cargo Packager configuration](https://docs.crabnebula.dev/packager/configuration/).
- [appimagetool README](https://github.com/AppImage/appimagetool): explicit AppDir,
  `--runtime-file` and `--no-appstream`; defaults otherwise download latest runtime.
- [type2-runtime](https://github.com/AppImage/type2-runtime/releases): both tool and
  runtime downloads are SHA256-pinned in the script. Mutable `continuous` URLs may
  fail closed after upstream replacement; update verified hashes deliberately.
- [Apple notarization](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution),
  and host `codesign`, `hdiutil`, `xcrun notarytool` help/manuals.
- [GitHub runner reference](https://docs.github.com/en/actions/reference/runners/github-hosted-runners):
  `macos-15` is arm64, `ubuntu-24.04` is x86_64.
- [GPUI upstream Linux setup](https://github.com/zed-industries/zed/blob/main/script/linux)
  for build libraries; native dependency acceptance remains required.
