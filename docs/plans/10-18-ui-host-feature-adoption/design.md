# C3 Design

Use the [parent design](../10-18-ui-host-framework/design.md),
[codec rules](../10-18-ui-host-framework/research/codec-compatibility.md) and
[target tree](../10-18-ui-host-framework/implement.md#target-file-tree).

Own Files/Subagents `host.rs`, the thin Files `panel.rs`, necessary retained
surface/panel exports, Application `hosting.rs`/`hosting/*` and final Workspace
scope/actions integration. Preserve C1/C2's public contract; an actual contract
change first updates the parent design/tree and affected child plans.

Files wraps the existing RetainedEditor entity. Its feature policy handles dirty
decisions; the host captures only request/instance identity. Subagents maps its
overview and exact observed child to separate keys. Its existing read/steer
owner remains authoritative; closing a child view neither stops the child nor
cancels accepted steering. Sidebars/Settings use their existing containers.

Application binds each registration/factory/policy to the original resource and
workspace. Feature adapters never import Application to discover current scope.
Workspace configures generic Dock presentation and group actions; it retains no
parallel registry/restore tree. Canonical persistence stays with its writer.

Follow every retirement condition in the parent migration map. Retain legacy
wire adapters as data compatibility, not as another live hosting implementation.
