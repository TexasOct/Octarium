# QUIC implementation selection

Status: proposed by the [QUIC-direct plan](README.md); versions checked against the
local crates.io index on 2026-11-10. The selection is the frozen planning baseline
in [contracts.md](contracts.md); revalidate versions and advisories before
production rollout. This page records the selection, not a promise that a version
will never change.

## Decision

Use:

| Piece | Selection | Why |
| --- | --- | --- |
| QUIC transport | `quinn` 0.11.12 (`quinn-proto` 0.11.19) | Pure Rust, Tokio-native, first-class rustls integration, per-stream API |
| TLS | `rustls` 0.23.45 with the `ring` provider | Pure Rust, custom verifiers, exporter, client auth, no C toolchain |
| Runtime | `tokio` 1.53.1 | Already the workspace lock's Tokio (NSH); quinn supports it |
| QUIC version | v1 (RFC 9000) | v2 is not a feature upgrade and is not in quinn 0.11's supported list; see [D12](decisions.md#d12-quic-v1-baseline-quic-v2-is-not-required) |
| Certificates | `rcgen` 0.14.10, `x509-parser` 0.18.1 | P-256 keypair/CSR generation and SPKI extraction |
| Client key store | `security-framework` 3.7.0 (macOS) | Keychain access without putting private keys in project data |

The QUIC-specific code stays inside `crates/octarium-quic`. `octarium-transport` does
not gain a QUIC or Tokio dependency, so the local daemon does not link the network
stack.

## Workspace fit

The workspace already resolves `rustls` 0.23.45 with `ring` 0.17.14 and Tokio 1.53.1
through NSH's WebSocket path. Adding quinn reuses those exact versions; it introduces
no second TLS provider and no second Tokio version. Tokio is deliberately kept at
1.53.1 instead of upgrading to 1.54.1 for QUIC alone. The dependency spike should
confirm that quinn 0.11.12 is satisfied by this lock rather than forcing an unrelated
runtime upgrade.

## Why quinn

The design needs these APIs, and quinn exposes each directly:

| Requirement | quinn surface |
| --- | --- |
| Custom SPKI pin / certificate verifier | rustls `ClientConfig::dangerous().with_custom_certificate_verifier` |
| Optional client authentication | rustls `WebPkiClientVerifier::builder(...).allow_unauthenticated()` |
| Client certificate fingerprint | `Connection::peer_identity()` downcast to `Vec<rustls::pki_types::CertificateDer>` |
| Pairing proof binding | `Connection::export_keying_material(output, label, context)` |
| Request/subscription/bulk streams | `Connection::open_bi` / `accept_bi`, `SendStream`/`RecvStream`, `finish`/`reset`/`stop` |
| Connection close reason | `Connection::close(VarInt, &[u8])`, `close_reason()` |
| Flow control | `TransportConfig` send/receive windows and stream limits; `set_*` on a live connection |
| Connection migration | `ServerConfig::migration(false)` in v1; reconnect + cursor resync |
| Observability | `Connection::stats()`, `rtt()`, optional `qlog` feature |
| 0-RTT control | `Connecting::into_0rtt` is opt-in; we never call it |

The rustls integration is not a side project: quinn's `rustls-ring` feature and
`quinn-proto`'s rustls provider are part of the default build. That matters because
our identity model is custom (SPKI pin, client CA, optional client auth, exporter),
not "trust the public Web PKI".

## Rejected alternatives

| Candidate | Version at review | Why not |
| --- | --- | --- |
| `quiche` (Cloudflare) | 0.30.0, BSD-2-Clause, Rust 1.88 | BoringSSL through `boring`/`boring-sys` (C/C++ build). Its raw-QUIC API is lower-level (sans-IO event loop), and custom identity work would be BoringSSL-specific. The reviewed 0.30.0 release exposes QUIC v1 only; it is not a v2 escape hatch. |
| `s2n-quic` (AWS) | 1.91.0, Apache-2.0, Rust 1.95 | Default TLS is s2n-tls (C); the rustls provider is `s2n-quic-rustls` 0.91.0, published as an internal crate. Raises the workspace MSRV to 1.95 and moves custom verifier/exporter work onto a less direct provider. Not worth it for a desktop client. |
| `neqo` (Mozilla) | not a stable standalone crates.io dependency | NSS/C dependency and Firefox-internal API surface; no independent release cadence for our use. |
| `tquic` (Tencent) | 1.6.0 | Less production evidence in this ecosystem, and the TLS/identity integration is not as well documented for our custom pin/mTLS/exporter requirements. |
| quinn + `h3` | — | HTTP/3 adds request/response, QPACK and HTTP semantics we do not need. We already have an application frame/schema contract. |
| `quinn-proto` directly | 0.11.19 | Sans-IO state machine; we would rebuild the endpoint, UDP IO and runtime integration that `quinn` already provides. |

## Dependency shape

Selected feature flags (exact versions pinned by the workspace manifest and lockfile):

```toml
quinn = { version = "=0.11.12", default-features = false, features = [
    "runtime-tokio",
    "rustls-ring",
    "log",
] }
rustls = { version = "=0.23.45", default-features = false, features = [
    "ring",
    "std",
    "logging",
] }
tokio = { version = "=1.53.1", features = [
    "rt-multi-thread",
    "net",
    "time",
    "sync",
    "macros",
    "signal",
] }
rcgen = "=0.14.10"
x509-parser = "=0.18.1"
```

Notes:

- `quinn` default features also enable `platform-verifier` and `bloom`; they are
  disabled. We do not want the OS trust store in the pinned path, and the token
  bloom filter is not needed for a user-scoped host.
- `qlog` is an optional diagnostic feature, not a default. Qlog may contain
  connection metadata, so enable it only for an explicit diagnostic capture.
- `ring` avoids a CMake/NASM/BoringSSL build and keeps macOS/Linux packaging simple.
  If FIPS or post-quantum TLS becomes a requirement, switch the rustls provider to
  `aws-lc-rs`; the quinn API stays the same.
- `security-framework` belongs to the client setup/keychain module, not to
  `octarium-quic`.

## Verification checklist

The selection is accepted only after a small dependency spike proves:

- [x] A custom `ServerCertVerifier` accepts exactly the enrolled SPKI; a renewed
  certificate with the same key is accepted, a changed key is rejected.
- [x] `WebPkiClientVerifier` with `allow_unauthenticated` accepts the enrollment
  connection without a client certificate and the normal connection with one.
- [x] `Connection::peer_identity()` returns the client chain on mTLS and `None`
  without a certificate.
- [x] `export_keying_material` produces identical bytes on both sides; a wrong pairing
  code fails the proof.
- [ ] Stream open/accept, half-close, reset and stop-sending map to the request,
  subscription and cancellation rules. (Open/accept, independent request/subscription
  streams and framing are verified; reset/stop policy remains.)
- [ ] `into_0rtt` is never called and rustls `enable_early_data` is false; a packet
  capture shows no 0-RTT application data.
- [ ] `ServerConfig::migration` is set to `false`; a path change exercises reconnect
  and cursor resync rather than in-place migration.
- [ ] `Connection::stats()` and the optional qlog feature provide the diagnostics the
  design promises.
- [ ] The selected versions build on macOS (client) and Linux (server) without a C/C++
  toolchain beyond the ring assembly.
- [ ] Licenses and advisories are reviewed; run the repository's chosen dependency
  audit (or add one if none exists).

Checked items are covered by `crates/quic/src/tests.rs` (loopback, 2026-11-10).

## What would change this decision

- QUIC v2 becomes a hard product requirement. None of the Rust stacks reviewed here
  is confirmed to expose v2 in its reviewed version; re-evaluate the ecosystem when
  that changes instead of assuming a version number implies support.
- FIPS or post-quantum TLS becomes required. Keep quinn, switch rustls to
  `aws-lc-rs` (or the provider that satisfies the requirement).
- quinn 0.12 introduces a breaking API or a security issue that cannot be patched on
  0.11. Re-run the spike before upgrading; the QUIC-specific code is behind
  `octarium-quic` so the application protocol is unaffected.
