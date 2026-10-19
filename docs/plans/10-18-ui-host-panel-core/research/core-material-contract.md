# Parent implementation decision: generic Material assembly

The main session continues the existing exclusive framework source/Cargo lease.
This is the reviewed generic Material layer in `dock/skin.rs`, not consumer or
Window source work. Original Workspace Material assembly stays untouched for its
unmigrated callers under D4; no compatibility facade connects it to framework.

- Reuse the existing Material tokens, tab spacing, drag/drop, scrolling, content
  frame, resize handle and advanced Panel controls. Delegate actual docking,
  zoom, drop indicators and interaction machinery to locked Kit 0.7.0.
- Public `DockAction` callbacks receive their original UI NodeId target and are
  bound by the caller to original owner/resource scope. `DockActions` retains
  optional primary/menu actions and replaceable localized generic labels. There
  are no Session/Terminal creation variants or App/Workspace imports in framework.
- `has_target` supplies UI liveness preflight before the owner's resource
  admission, and `open_at` inserts a genuinely new page at that same current tab
  group. Duplicate opens select their retained location. Retired/foreign targets
  cannot mutate the host, and saved-slot adoption keeps the saved location.
- `DockHost::new` owns ordinary Area/Material construction and returns the same
  retained host used by the advanced `from_area` path. Root/Window construction
  remains C2, and normal pages still only implement Render/Focusable.
- Tab close buttons and Material menu close share one private captured control:
  original exact target, original weak protocol and caller close label. No new
  pending map, reconstructed close key, or Kit unconditional ClosePanel action.
- Clone action configuration before calling any injected/panel code. Forward
  activation/added/removed/zoom lifecycle through the actual public
  `Window::defer` effect boundary before invoking feature/presentation hooks;
  never call them while the framework's Area mutation lease is held. Preserve
  original entity, callback scope, order and real test assertions across the
  effect settlement boundary. Factories already run outside Area leases.
- Use the shared neutral payload syntax validator independently of codec quality.
  Ignore its legacy projection for availability; a registered future kind stays
  registered. Preserve valid >512-byte file paths while enforcing the actual
  future persisted `id` limit. This closes the direct-open path as well as restore.

Before independent core review, verify a normal Material-mounted page, owner-
bound primary/menu actions and refreshed labels, actual menu/title close routing,
immediate owner resolution and lifecycle hooks that safely update their owning
entity. Add a compiling public adding-a-page example and architecture/dependency
evidence. Then freeze final sources/gates for the fresh checker. This decision
does not accept complete core, real consumer adoption, C1 or native Desktop.
