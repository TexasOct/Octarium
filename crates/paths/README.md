# octarium-paths

Dependency-free process configuration for Octarium-owned paths. `UserPaths`
captures the environment; it performs no filesystem I/O or migration and does
not relocate agent credentials, native configuration or external workspaces.

Defaults use `$HOME/.octarium` (`USERPROFILE` when HOME is absent):

| Path | Owner |
| --- | --- |
| `ui-metadata.json`, `activation-v1.json`, `generations/` | Store activation and split durable state |
| `client/` | Client preferences, drafts and resources |
| `sessions/` | Agent session storage supplied by the host |
| `run/daemon.sock`, `run/daemon.token` | Local endpoint profile (`octarium-bootstrap`) |
| `logs/` | Application logging |

`OCTARIUM_UI_DATA_DIR` overrides data and the default session/client/runtime
subtrees. `OCTARIUM_SESSION_DIR` overrides session storage separately, and
`OCTARIUM_CLIENT_DATA_DIR` overrides the client directory separately. Explicit
transport socket arguments are handled by `octarium-bootstrap`, and
`OCTARIUM_LOG_DIR` by its existing owner. Old platform directories are left intact;
this package never moves live store generations or shuts down another daemon. Without
a home environment the fallback is relative `.octarium`; logging refuses a relative
default.

Entry: [src/lib.rs](src/lib.rs). Tests inject an environment function rather
than changing process-global environment variables.

```sh
cargo ck -p octarium-paths
cargo ckt -p octarium-paths
cargo nextest run -p octarium-paths --lib
```
