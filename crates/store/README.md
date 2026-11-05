# minipi-store

[Core index](../../docs/code-index/core/README.md)

Local state layer of the backend: UI metadata and draft persistence, workspace
registry state, and contained workspace filesystem access. The three modules
are mutually dependent and move together; nothing here knows about GPUI,
sessions, agents or the desktop.

| Entry | Purpose |
| --- | --- |
| [Cargo.toml](Cargo.toml) | Package `minipi-store`; API, domain, protocol, logging and filesystem dependencies |
| [src/lib.rs](src/lib.rs) | Public module declarations |
| [persistence](src/persistence.rs) | Split metadata store, drafts, activation/migration, client preference coordination |
| [workspaces](src/workspaces.rs) | Workspace registry, mounts, dock snapshot adapter, restore and switch |
| [files](src/files.rs) | Workspace file service, resources, editor I/O, image previews and structure watch |

## Module routes

| Source | Responsibility | Contract route |
| --- | --- | --- |
| [persistence](src/persistence.rs) | Metadata generations, legacy migration, drafts and preference receipts | [Client preference](../../docs/spec/workspace/client-preference-persistence-contract.md) |
| [workspaces](src/workspaces.rs) | Registry admission/removal and dock snapshot validation | [Dock snapshot](../../docs/spec/workspace/workspace-dock-snapshot-contract.md), [switch](../../docs/spec/workspace/workspace-switch-contract.md) |
| [files](src/files.rs) | Contained reads/writes, revisions and watcher events | [File admission](../../docs/spec/architecture/pi-rpc-gui-contract.md) |

## Rules

`minipi-store` must not depend on `minipi-backend`: consumers alias the modules
internally (`pub(crate) use minipi_store::persistence;`) and use the
`minipi-store` paths directly; there is no public facade. Workspace state is
owned by the local backend, so a module here may call another module in this
crate, never back into backend orchestration.

## Checks

Scoped commands run from the repository root:

```sh
cargo ck -p minipi-store
cargo ckt -p minipi-store
cargo nextest run -p minipi-store --lib
```
