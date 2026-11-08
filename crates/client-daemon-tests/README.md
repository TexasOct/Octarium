# octarium-client-daemon-tests

Unpublished integration suite for the public daemon/client boundary. Neither
application imports the other for tests. App-internal unit tests stay with their
owner; reusable lower-level mocks stay in `octarium-test-support`.

## Module routes

| Entry | Responsibility |
| --- | --- |
| `src/lib.rs` | Package marker; no production API |
| `tests/support/binaries.rs` | Validated runtime daemon artifact path |
| `tests/support/process.rs` | Exact child ownership, bounded stderr and kill/reap cleanup |
| `tests/handshake.rs`, `tests/lifecycle.rs` | Authentication, store lock, epochs and shutdown |
| `tests/roundtrip.rs`, `tests/workspace_client.rs` | Typed IPC, registry, acquisition and observation lifecycle |
| `tests/backend_events.rs` | Events, permission/recovery grants, cancellation and payload bounds |
| `tests/files.rs`, `tests/git.rs`, `tests/pty.rs` | Files/watch/image chunks, disposable Git and physical PTY controls |
| `tests/client_startup.rs` | Production remote startup, client persistence, validation and registry removal |
| `tests/client_ui.rs`, `tests/client_ui/fixture.rs` | Remote file/image surfaces, discovery, capture and client writer retirement |
| `tests/management.rs` | Ignored isolated supervisor/daemon lifecycle controls |
| `tests/installed_pi.rs` | Ignored installed-provider control, separately authorized |

Fixtures own temporary directories and only their own processes. A file adapter
must retain its workspace observation for the entire operation. Session discovery
fixtures seed durable native/local bindings rather than assuming provider IDs are
client IDs. No local execution compatibility path is enabled in the client.

## Tests and checks

Run from the workspace root:

```sh
cargo ck -p octarium-client-daemon-tests
cargo ckt -p octarium-client-daemon-tests --features ui-tests
python3 scripts/test_client_daemon.py
python3 scripts/test_client_daemon.py --features ui-tests
python3 scripts/test_client_daemon.py --test management --run-ignored only
```

The runner builds daemon and supervisor, obtains their executable paths from
Cargo JSON and exports `OCTARIUM_TEST_DAEMON` / `OCTARIUM_TEST_SUPERVISOR`. This
works with `CARGO_TARGET_DIR`; it never assumes `target/debug`. Direct process-test
invocations must supply those absolute artifact paths themselves. There is no
nested Cargo build inside a test and no fallback to an installed daemon.

Default features are empty. `ui-tests` enables GPUI-backed startup/surface tests
and the client-parser PTY replay control. Headless controls remain GPUI-free.
All default tests use offline fixtures; ignored installed-provider tests require
separate operator approval and are not part of offline validation.

A leading `--` runs any command with the same artifact environment, for example:

```sh
python3 scripts/test_client_daemon.py -- cargo test --workspace --all-targets --locked --offline -- --test-threads=1
```

See the [daemon](../../apps/octarium-daemon/README.md),
[client](../../apps/octarium-client/README.md),
[test organization contract](../../docs/spec/engineering/testing-guidelines.md)
and [root validation commands](../../README.md).
