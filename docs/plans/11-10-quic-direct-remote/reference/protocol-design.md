# Remote application protocol

> Migrated from the deleted `10-04-define-remote-protocol` task. Historical design
> reference; the active contract is
> [task 01](../tasks/01-protocol-contract.md).

```text
crates/octarium-protocol/
├── Cargo.toml
├── proto/
│   └── v1/                        # if Protobuf is selected
│       ├── control.proto
│       ├── sessions.proto
│       ├── files.proto
│       └── workspace.proto
├── src/
│   ├── lib.rs
│   ├── frame.rs
│   ├── codec.rs
│   ├── version.rs
│   └── mapping.rs
└── tests/
    └── fixtures/
```

Proposed frames contain a bounded length, message kind/flags, application channel identity and payload. Requests carry stable operation IDs; events carry backend/resource identity, server epoch and sequence; snapshots carry a replay handoff cursor. Transport stream IDs are not business identity.

Proposed setup is TLS/QUIC handshake with ALPN octarium/1, bounded Hello capability/limit negotiation, authentication and Ready. Execution/file requests before Ready are rejected. Trust validation is not bypassed by switching transport.

Define request acceptance versus completed side effects, scoped deduplication/outcome retention and recovery after crashes. Publish unknown outcomes when proof is missing. Define snapshot/replay barriers so subscription setup cannot lose intervening events. Bound every subscriber and signal resync on lag.

Files use workspace-scoped contained references and server revisions. Bulk staging is separate from commit, which checks the expected revision. Define transfer cancellation/expiry and data-channel binding to authenticated identity. Direct Pi RPC remains hidden behind the backend adapter.

QUIC streams provide byte order within one stream only. Both transports use application message framing; no cross-stream event order is inferred. Disable application early data in the initial protocol profile.

The active contract is [task 01](../tasks/01-protocol-contract.md); normative
decisions are in [protocol-decisions.md](protocol-decisions.md). Set concrete encoding/limits/trust/recovery/file contracts in this design before review; those values cannot be invented by a transport implementation.
