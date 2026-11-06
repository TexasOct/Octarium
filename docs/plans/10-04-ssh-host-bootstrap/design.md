# SSH-assisted host bootstrap

```text
crates/octarium-ssh/
├── Cargo.toml
└── src/
    ├── lib.rs
    ├── profile.rs
    ├── probe.rs
    ├── install.rs
    ├── credentials.rs
    ├── tunnel.rs
    └── diagnostics.rs
apps/octarium-desktop/src/connection_profiles.rs
```

Use the installed OpenSSH client and its local agent/profile/ProxyJump behavior. Verify known host keys, require an explicit trust decision for first contact, and stop on changed identity. Do not forward the agent or export its private keys.

Probe the remote host before transfer. Stage a pinned server release verified against the accepted trusted artifact manifest, install versioned binaries under the user and activate atomically. Separate persistent data/config/log paths from binaries and retain rollback state. A service manager/fallback and active-session upgrade policy must be fixed before implementation.

Use fixed helpers and structured stdin; OpenSSH remote arguments can become shell text, so do not concatenate user paths/tokens into a remote command. Retrieve readiness/version/capabilities, enroll server TLS identity and scoped application credentials over the verified connection, and use the desktop credential facility. SSH login does not grant authorization to an arbitrary direct application connection.

`SshTunnel` binds the local forward to loopback and connects to server-loopback TCP + TLS. TLS validates the enrolled server identity even when the socket address is localhost. `Direct` connects to an explicitly reachable TCP/QUIC endpoint after setup. Ordinary SSH forwarding is TCP; native QUIC requires UDP access and is not tunneled by this design.

Use isolated test hosts for setup/upgrade/failure evidence. Planning creates no installation and contacts no real host. Future real installation must have a concrete reviewed destination/artifact/action preview and appropriate authorization.
