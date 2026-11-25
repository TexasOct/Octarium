# octarium-supervisor

Local daemon process management, independent of business wire and UI lifetimes.

**Layer**: L5 entry. Depends only on `octarium-daemon-manager`.

```sh
octarium-supervisor --deployment <private-directory>
```

## Boundaries

- One supervisor per deployment directory; state is published as JSON there.
- Only owned `Child` handles authorize stop/kill; PID files are diagnostics.
- Restart is bounded (3 starts per 60 s window) and records the reason when it stops.
- It does not authenticate business clients, manage remote hosts or update binaries.

Behavior: [运行时与生命周期](../../docs/architecture/runtime.md).

## Verify

```sh
cargo nextest run -p octarium-daemon-manager --lib
```
