# octarium-daemon-manager

Background-only lifecycle entrypoint for one local deployment. Business
authentication belongs to the injected connector; this crate never executes workspace
or agent operations.

**Layer**: L0/L1. Used by the client (to request lifecycle) and by the supervisor (to
serve it).

## Entry points

| Module | Owns |
| --- | --- |
| `local/` | deployment directory validation, lock, JSON state files, launch |
| `supervisor.rs` | `serve_local`: one supervisor per deployment, owned `Child` handles |
| `model.rs` | `ManagementSnapshot`, `RuntimeState`, `ChangeIntent`/`ChangePlan`, errors |

## Boundaries

- Only owned `Child` handles authorize process control. PID records are diagnostics.
- Restart is bounded: at most 3 starts in a 60 second window, with stderr capture for
  diagnosis; past the bound it stays stopped and records why.
- Deployment files must be regular, single-link, user-owned and not writable by others;
  ancestor directories are validated before creation.
- `DaemonManager::connect` delegates to the injected connector; this crate opens no
  business connection.
- No remote management, no automatic updates, not a login service.

Behavior: [运行时与生命周期](../../docs/architecture/runtime.md).

## Verify

```sh
cargo nextest run -p octarium-daemon-manager --lib
```
