# TCP TLS remote host

```text
apps/octarium-server/
├── Cargo.toml
└── src/
    ├── main.rs
    ├── config.rs
    ├── identity.rs
    ├── acceptor.rs
    ├── connection.rs
    ├── connection/
    ├── dispatcher.rs
    ├── subscriptions.rs
    └── shutdown.rs
crates/
├── octarium-transport/
│   ├── Cargo.toml
│   └── src/
│       ├── lib.rs
│       ├── connection.rs
│       ├── channel.rs
│       ├── limits.rs
│       ├── tcp.rs
│       └── tcp/
│           ├── tls.rs
│           ├── mux.rs
│           └── data_connection.rs
└── octarium-client/
    ├── Cargo.toml
    └── src/
        ├── lib.rs
        ├── backend.rs
        ├── requests.rs
        ├── events.rs
        └── reconnect.rs
```

Server composes backend and transport; dispatcher maps accepted protocol operations to backend methods. Transport carries framed messages and has no Pi/UI business dependency. Client implements RemoteBackend without exposing socket details to UI features.

Use TLS 1.3 with verified server identity and authenticated application credentials. Negotiate the accepted ALPN/setup contract. TCP control/event channels have bounded queues and control scheduling. Bulk connections bind through short-lived scoped tickets; logical multiplexing does not remove TCP's underlying head-of-line blocking.

Backend drains Pi independently of network subscribers. Server execution survives client disconnect according to the reviewed retention policy. Client owns pending edits/layout and scopes state by BackendId. Initial snapshots/cursors, baseline reconnect/outcome lookup and save revisions implement the protocol's accepted rules in this child; the QUIC child broadens conformance rather than postponing these essentials.

Validate relative workspace paths on the host, including escaping/symlink policy, at every operation. Stage uploads separately, recheck expected revision on commit and clean abandoned data by policy. Keep trusted storage/credential paths separate from projects.

Ship a readiness/version/capability interface usable by later SSH setup. Server shutdown accounts for active executions, event drains, storage flush and stop acknowledgements. No actual deployment occurs during planning.
