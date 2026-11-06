# SSH setup execution plan

## Start gate

Require accepted server artifacts/readiness/identity and resolve all PRD deployment decisions. Refresh host/credential contracts and review this child. No real-host install is implied by task creation.

## Work packages

Use the parent's [ownership contract](../10-04-workspace-remote-refactor/research/parallel-work-map.md). Require full TCP child acceptance plus its distributable artifact/identity/readiness evidence. Resolve deployment choices during planning before this child's implementation approval; S0-C codifies the reviewed contract. TCP tunnel setup does not require Q3-G.

| ID | Depends on | Owner and write scope | Gate |
| --- | --- | --- | --- |
| S0-C | T3-G | I: SSH profile/probe/install/enrollment/tunnel interfaces, credential-store binding and deployment contract | Reviewed host/architecture/artifact trust, first-contact UX, user-service fallback, credential revocation and active-session upgrade/rollback policy |
| S1-H | S0-C | SSH access worker: octarium-ssh profile.rs/probe.rs/diagnostics.rs and trust/probe fixtures | Actual isolated OpenSSH agent/profile/ProxyJump, known/new/changed host identity and prerequisite probe; no forwarded/copied private keys |
| S1-I | S0-C | Installer worker: octarium-ssh install.rs and installer/service fixtures using frozen probe/artifact doubles | Verified pinned staging, separate binary/config/data/log paths, user-service activation, interrupted transfer/upgrade and rollback with data/session outcomes preserved |
| S2-E | S1-H, S1-I | Enrollment/tunnel worker: octarium-ssh credentials.rs/tunnel.rs and composed SSH TCP tests | Actual verified SSH install/enrollment/readiness and loopback TCP/TLS identity; tunnel teardown/port conflict/reconnect; secrets absent from logs/command text/metadata |
| S3-I | S2-E | I: SSH public facade/desktop connection_profiles registration, credential-store binding and setup flow | Actual desktop setup/tunnel actions report trust/prerequisite/install/upgrade failures and preserve LocalBackend/direct profiles; concrete deployment preview available |
| S4-G | S3-I | I: isolated-host SSH acceptance and child evidence | All AC-S1-AC-S6 with actual OpenSSH/service behavior; SSH TCP tunnel accepted independently; QUIC integration deferred to F0-G |

S1-H and S1-I run concurrently after S0-C freezes the probe/install contract. S1-I first uses isolated contract doubles; real verified-host install integration waits for S2-E. Use separate host/data/service/port leases for tests. S2-E consumes both access/probe and installer, so it waits for both. S3-I serializes desktop registration with Q2-I while core SSH work can continue alongside QUIC.

The SSH branch does not change shared TCP auth, readiness or server lifetime policy. A needed shared change returns to I for affected-consumer review and verification. S4-G never claims direct-QUIC evidence without Q3-G; combined setup-to-QUIC acceptance belongs to F0-G. TCP forwarding stays distinct from native UDP reachability.

Keep a concrete destination/artifact/action preview before any separately authorized real-host install. On failure, restore only this child's source edits and prior binary activation according to accepted policy; preserve remote config/data and observable active-execution outcomes. Successful test doubles/unit tests do not substitute for actual OpenSSH install/tunnel/service evidence.

## Planned checks

```bash
cargo check -p octarium-ssh --all-targets --locked
cargo test -p octarium-ssh --all-targets --locked
cargo test --workspace --all-targets --locked
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
```

Unit tests do not establish real OpenSSH trust/tunnel/service behavior; collect isolated SSH integration evidence. Verify no private key forwarding/copying, secret logging or unreviewed root/system changes. Failed deployment restores the previous activation without erasing config/data; active-session failure handling must remain observable.
