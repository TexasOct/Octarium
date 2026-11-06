# Formal macOS arm64 DMG: setup, draft and acceptance

The formal workflow is implemented for review, not yet credentialed or executed in
GitHub Actions. It creates a **draft only**. Publication requires a release owner
to finish native acceptance and explicitly publish that draft. No release, tag,
credential provisioning or environment configuration was performed by this change.
See the [packaging owner contract](../../../packaging/macos-release.md) and
[research](macos-dmg-research.md); research describes its inspection-time source.

## Channels and source gates

[Internal artifacts](../../../.github/workflows/desktop-artifacts.yml) retain
read-only permissions, PR/manual triggers and ad-hoc macOS packaging without
signing secrets. `Octarium-internal-darwin-arm64` is an internal CI artifact;
`Octarium-<version>-macos-arm64-unsigned.dmg` has only an ad-hoc signature.
Local optional signing remains available but is not formal release acceptance.

[Formal DMG CI](../../../.github/workflows/macos-formal-release.yml) accepts only
pushes of stable `vMAJOR.MINOR.PATCH` tags. Validation requires the exact workspace
Cargo version, desktop version inheritance, event SHA, clean checkout, unchanged
remote tag and ancestry on the repository's default branch. Every job checks out
the validated full commit SHA; the signing and draft jobs recheck the remote tag
and branch ancestry. Both annotated and lightweight tags are understood. PRs,
manual dispatches, prereleases and mismatched versions cannot enter this path.
All actions use fixed commit revisions. Source dependencies use Cargo.lock and the
existing dated Rust nightly; no bundled runtime, Intel, ZIP or updater is added.

The protected signing job has `contents: read` and uses a native `macos-15` arm64
runner. Only the separate protected draft job has `contents: write`; it receives
no Apple credentials. Its artifact download is from this run's named artifact,
with commit-specific naming. It verifies the DMG hash, clean-source provenance,
formal mode, target, expected version, Accepted submission and exact asset set.
`gh release create --verify-tag --draft --latest=false` creates a new draft;
existing releases cause failure, with no overwrite or publish command. Failed
asset upload may leave a partial draft: inspect it manually before any retry.

## Administrator setup (required before any tag push)

Create environments `macos-release` and `macos-release-draft` in repository
Settings → Environments. On **both**, require designated release reviewers,
prevent self-review, disallow administrator bypass, and restrict deployment to
selected tags `v*` (tag rule, not a branch rule). Require approval of the signing
source commit, workflow and helpers before releasing secrets; approval of the
draft job is an additional evidence review. Verify these protections are available
and enforced on the repository's GitHub plan/visibility; do not substitute an
unprotected environment if unavailable. Environments and their protection rules
are administrative settings and cannot be established by this YAML.

Protect the default branch with review and required checks; protect `v*` tags
against unauthorized creation, modification and deletion using repository
rulesets. Limit environment/secret/workflow administration to release owners.
The ancestry check supplements these rules; it does not prove source approval by
itself. Tags carry their own workflow definitions, so environment approval must
also verify the workflow at that commit. Never approve arbitrary tag code.

Set the following **environment secrets only on `macos-release`**, not repository
or organization secrets inherited by PR workflows:

| Secret | Required content |
| --- | --- |
| `OCTARIUM_CERTIFICATE_P12_BASE64` | Base64 PKCS#12 containing the Developer ID Application certificate and private key; exactly one valid signing identity |
| `OCTARIUM_CERTIFICATE_PASSWORD` | Nonempty P12 export password |
| `OCTARIUM_NOTARY_KEY_P8_BASE64` | Base64 App Store Connect team API private key P8 |
| `OCTARIUM_NOTARY_KEY_ID` | API key ID |
| `OCTARIUM_NOTARY_ISSUER_ID` | Team API issuer UUID (individual API keys are not this workflow's contract) |

Set these **environment variables on `macos-release`**:

| Variable | Required content |
| --- | --- |
| `OCTARIUM_SIGN_IDENTITY` | Exact `Developer ID Application: Confirmed Publisher (TEAMID)` certificate name |
| `OCTARIUM_EXPECTED_TEAM_ID` | Confirmed 10-character Apple Team ID matching that certificate |
| `OCTARIUM_BUNDLE_ID` | Confirmed reverse-DNS application identifier; no formal default |

Export the Developer ID Application certificate **with its private key** using
Keychain Access on the certificate owner's Mac. Confirm the publisher, distribution
rights, bundle identifier and final artwork before public release. A Development,
Installer, expired, missing-private-key or wrong-team identity is not acceptable.
Provision a team App Store Connect API key permitted to use notarization. Keep the
P12/P8 outside the checkout, do not paste secrets into shell command arguments or
logs, and do not enable shell tracing. Example setup commands (run intentionally
by an administrator after configuring environment protections):

```sh
# Run in this repository with authenticated gh and local files outside the repo.
base64 -i /secure/path/DeveloperID.p12 | gh secret set OCTARIUM_CERTIFICATE_P12_BASE64 --env macos-release
base64 -i /secure/path/AuthKey_KEYID.p8 | gh secret set OCTARIUM_NOTARY_KEY_P8_BASE64 --env macos-release
gh secret set OCTARIUM_CERTIFICATE_PASSWORD --env macos-release
gh secret set OCTARIUM_NOTARY_KEY_ID --env macos-release
gh secret set OCTARIUM_NOTARY_ISSUER_ID --env macos-release
gh variable set OCTARIUM_SIGN_IDENTITY --env macos-release --body 'Developer ID Application: Confirmed Publisher (TEAMID)'
gh variable set OCTARIUM_EXPECTED_TEAM_ID --env macos-release --body 'TEAMID'
gh variable set OCTARIUM_BUNDLE_ID --env macos-release --body 'your.confirmed.identifier'
```

The placeholder Team ID above must be replaced by the actual ten-character value.
Interactive `gh secret set` prompts avoid values in shell history. Never print or
upload credential files as evidence. The draft environment needs no Apple secrets
or variables. The workflow uses its job-scoped GitHub token for draft creation.

## Credential ownership and strict failures

The helper creates only `$RUNNER_TEMP/octarium-signing-<run-id>-<attempt>` (0700),
with private files restricted by umask 077; an existing path or symlink fails.
It creates/unlocks a random-password temporary keychain, imports P12 granting
codesign/security access (not unrestricted `-A`), sets signing partitions scoped
to that keychain, and requires exactly the configured Developer ID identity.
The original user search list is saved before changing it to the temporary
keychain only, preventing ambient signing identities/profiles from being selected.
A fixed `octarium-ci-notary` profile is stored and authenticated in that keychain
using P8 credentials. P12/P8 files are removed immediately after setup.

The `always()` cleanup attempts search-list restoration and keychain deletion,
then removes the owned directory including any P12/P8 remnants after partial
setup. Cleanup errors fail the job and suppress successful artifact transfer.
Credential command output and argv are withheld on failure; secrets are passed to
the helper via step-scoped environment variables. Apple's security CLI requires
some passwords in subprocess arguments; these never appear in workflow logs.
Use only ephemeral hosted runners: `always()` cannot execute after a machine is
lost or forcibly terminated, so self-hosted persistence is outside this contract.

Formal packaging authenticates the notary profile before building; missing or
wrong credentials, identity/Team/bundle mismatches, an existing fixed stage,
source failures, unavailable toolchains, rejected/malformed/timed-out notary
results, exhausted staple retries, signature/policy failures or hash/provenance
mismatches all fail closed. There is no unsigned/ad-hoc fallback. Notary timeout
is bounded to 30 minutes; staple has three attempts. Notary JSON diagnostics are
uploaded on failure when present; review service logs before sharing them.
No private key, P12, keychain, full stage or loose app is uploaded.

The packaging command is `python3 packaging/distribute.py --formal-release`.
It signs the app inside-out with runtime/timestamps, checks publisher and bundle,
creates/signs the DMG separately, requires Accepted JSON and its log, staples and
validates the DMG ticket, assesses the container, mounts read-only, and verifies
and assesses the contained app. Final hashes/provenance are emitted after gates.
The DMG carries the ticket; there is no loose-app staple or separate ZIP flow.

## Run and review (release owner)

First merge the reviewed workflow, helper, packaging implementation and version
change to the protected default branch. Replace the example version below with
the exact workspace Cargo version; these commands are instructions, not actions
performed during implementation:

```sh
git status --short
git fetch origin
git tag -a v0.1.0 <reviewed-full-commit-sha> -m 'Octarium 0.1.0 macOS candidate'
git push origin refs/tags/v0.1.0
gh run list --workflow macos-formal-release.yml
gh run view <run-id> --log-failed
gh run download <run-id> --name Octarium-formal-macos-arm64-<full-commit-sha> --dir /tmp/octarium-review
cd /tmp/octarium-review
shasum -a 256 -c SHA256SUMS
```

Approve the signing environment only after source review. Then inspect the
successful workflow artifact and provenance before approving the draft job.
Formal artifact name is `Octarium-formal-macos-arm64-<commit>`; the final asset is
`Octarium-<version>-macos-arm64-signed.dmg`, plus hashes, app layout sums, provenance
and notary JSON. The `signed` suffix alone is not notarization evidence. Preserve
review evidence outside the 14-day workflow artifact retention period. Failure
logs have seven-day retention. A rerun uses a fresh hosted runner/stage; it cannot
silently replace an existing draft/release. Resolve partial drafts deliberately.

## Native acceptance checklist (still required)

- [ ] Independent implementation review passes; protected environments/rulesets and exact source/tag/version are verified by administrators.
- [ ] Credentialed CI run actually passes; final provenance records clean expected commit, Team/bundle, target and final installer hash; notary submission ID/log reports Accepted.
- [ ] On the downloaded final DMG run `hdiutil verify`, `codesign --verify --strict --verbose=2`, `xcrun stapler validate`, and `spctl -a -t open --context context:primary-signature -v` with the DMG path; check expected Developer ID/Team via `codesign -dv --verbose=4`.
- [ ] Mount read-only, verify `Octarium.app` with `codesign --verify --deep --strict`, inspect bundle/version/publisher and `spctl -a -t execute -v`; inspect the Applications link and no-runtime layout; detach.
- [ ] Browser-download the final candidate to preserve quarantine on a clean Mac; test Finder mount, drag-copy to Applications, unmount and first launch. Repeat offline with a fresh VM snapshot without prior ticket cache to test the outer DMG stapled-ticket behavior; record OS, architecture, quarantine state and results.
- [ ] Test supported/oldest macOS separately (declared floor remains provisional), artwork/publisher UI, GUI PATH and missing prerequisite diagnostics; user-managed Node/Pi >1.2.0, catalog/history, real provider RPC, plugins, abort/close/child cleanup and upgrade state retention.
- [ ] Confirm redistribution rights/notices and release notes. A human explicitly publishes the reviewed draft only after these gates; this workflow contains no public-publish step.

Mocked tests and local ad-hoc artifacts establish none of the credentialed,
Gatekeeper, quarantine/offline, Finder or GUI acceptance items above. This change
has not run remote CI and makes no real signing/notarization success claim.

## Tool and configuration evidence

The implementation checked the official [GitHub Apple-signing guide](https://docs.github.com/en/actions/how-tos/deploy/deploy-to-third-party-platforms/sign-xcode-applications)
for P12 import/partition-list and always-cleanup semantics, [environment reference](https://docs.github.com/en/actions/reference/workflows-and-actions/deployments-and-environments)
for tag restrictions/reviewers/self-review, and [secret guidance](https://docs.github.com/en/actions/security-for-github-actions/security-guides/using-secrets-in-github-actions)
for step-scoped secret environments and avoiding logged command arguments.
Apple [custom notarization workflow](https://developer.apple.com/documentation/security/customizing-the-notarization-workflow)
and [TN2206](https://developer.apple.com/library/archive/technotes/tn2206/_index.html)
support Developer ID DMG signing and container ticket/assessment order. Host
`security help import`, `security help set-key-partition-list`,
`xcrun notarytool store-credentials --help`, `history --help` and
`gh release create --help` were read. Upload/download action revision tags were
checked against their official GitHub remotes. Syntax validation uses actionlint;
it does not execute environments, authenticate Apple or establish runner success.

## Integration review disposition

The independent review's P1 (`codesign -R` treated the publisher requirement as a
file path) has been corrected with the literal `=` prefix. The packaging suite
now includes exact app/DMG argument checks and a native macOS acceptance/rejection
regression using Apple system code; all 16 packaging and 7 CI helper tests pass.
Independent focused re-review passed after the correction, closing the reproduced
P1. The reviewer reran the exact argument and native CLI regressions and found no
new P0/P1/P2 in the fix's direct scope. This replaces the earlier REWORK verdict
for the code change; it does not accept the credentialed release path.
See [durable integration evidence](implementation.md#formal-macos-integration-review-correction).
Credentialed successful publisher verification, signing/notarization, remote CI,
Gatekeeper and quarantined/offline Finder acceptance remain unchecked above.
