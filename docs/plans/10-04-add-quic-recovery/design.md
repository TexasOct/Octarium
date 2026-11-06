# QUIC transport and recovery conformance

```text
crates/octarium-transport/
├── src/
│   ├── quic.rs
│   └── quic/
│       ├── endpoint.rs
│       └── streams.rs
└── tests/
    ├── conformance.rs
    └── recovery.rs
crates/octarium-client/src/reconnect.rs
apps/octarium-server/src/acceptor.rs
```

Use the same application frame/message/schema as TCP. A control stream owns setup, bounded requests use bidirectional streams, subscriptions use server event streams, and file transfers use independent streams. Keep application channel/operation identity separate from native stream IDs.

QUIC's TLS 1.3 handshake provides transport protection; there is no extra TLS record layer around QUIC. Disable application early data initially. Peer/application identity validation remains identical to TCP.

Apply event epoch/sequence and snapshot barriers across streams. Reconnect restores application state through protocol cursors/outcomes, not assumptions about a resumed network connection. Slow subscriptions receive resync/termination under policy while backend continues draining execution.

Share conformance scenarios with TCP for stop/cancel, epochs/replay, retries, unknown outcomes, revisions/uploads and shutdown. Add UDP blockage, stream resets, reordered completion, flow/stream exhaustion and control-vs-bulk cases. Fallback only for configured reachability conditions, never trust/auth/protocol rejection.

Keep QUIC implementation/library versions a child-review decision based on authoritative installed/upstream docs. No library installation is part of planning.
