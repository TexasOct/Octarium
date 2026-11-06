# Adding a retained page

A page supplies its existing `Render + Focusable` entity. Register its persisted
kind once in application composition, then open a `PanelRegistration` with small
presentation values. No framework dispatch branch or domain business-enum member
is needed for this future kind. The
framework owns the Kit adapter, Material dock, exact close admission and live
layout. Page code does not implement Kit `Panel`, `PanelHandle` or `EventEmitter`.

This example has an interactive counter, an optional restore factory,
and a clean view-only close policy bound to its original owning entity. Rustdoc
checks its types; the public registration test exercises a corresponding sample
through ordinary Root, real virtual pointer input, capture, canonical validation,
accepted close and factory reopening. Compilation alone does not prove those
interactions or production feature adoption:

```rust,no_run
use std::sync::Arc;
use gpui_kit::{
    App, AppContext as _, Context, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Window, div,
};
use gpui_kit::component::button::Button;
use octarium_ui_framework::{
    CloseResolution, DockActions, DockHost, PanelKey, PanelKind,
    PanelPresentation, PanelRegistration, PanelRegistry, RestoreOutcome,
};

const KIND: &str = "example.counter.v1";

struct CounterPage { focus: FocusHandle, value: u64 }
impl Focusable for CounterPage {
    fn focus_handle(&self, _: &App) -> FocusHandle { self.focus.clone() }
}
impl Render for CounterPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().track_focus(&self.focus).child(
            Button::new("increment").label(self.value.to_string()).on_click(
                cx.listener(|this, _, _, cx| { this.value += 1; cx.notify(); }),
            ),
        )
    }
}
fn counter(cx: &mut App) -> gpui_kit::Entity<CounterPage> {
    cx.new(|cx| CounterPage { focus: cx.focus_handle(), value: 0 })
}

struct CounterHost { host: DockHost }
impl CounterHost {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Result<Self, String> {
        let mut registry = PanelRegistry::default();
        let kind = PanelKind::new(KIND)?;
        registry.register_kind(
            kind.clone(), "Counter",
            |scope, value| PanelKey::new(
                scope, PanelKind::new(KIND)?,
                value["id"].as_str().ok_or("missing counter identity")?,
            ),
            |key| Ok(serde_json::json!({"kind":KIND,"id":key.id()})),
        )?;

        // Optional: capture the actual feature's acquisition context here.
        // This example acquires only an ordinary UI entity.
        registry.register_factory(&kind, |request, _, cx| {
            let page = counter(cx);
            RestoreOutcome::Ready(PanelRegistration::new(
                request.key().clone(), request.saved_leaf().clone(), page,
                PanelPresentation::new("Counter"), cx,
            ))
        })?;

        let key = PanelKey::new(registry.scope(), kind, "main")?;
        let mut host = DockHost::new(
            "counter-dock", registry, DockActions::default(), window, cx,
        );
        let owner = cx.entity().downgrade();
        host.set_close_sink(Arc::new(move |request, window, cx| {
            // Resolve the original request through its original host owner.
            // A retired UI owner needs no replacement operation.
            let _ = owner.update(cx, |owner, cx| {
                owner.host.resolve_close(
                    &request, CloseResolution::Accepted, window, cx,
                );
            });
        }), cx);

        let page = counter(cx);
        let identity = host.registry().encode_key(&key)?;
        host.open(PanelRegistration::new(
            key, identity, page, PanelPresentation::new("Counter"), cx,
        ), window, cx)?;
        Ok(Self { host })
    }
}
impl Render for CounterHost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.host.mount()
    }
}
```

The application mounts `CounterHost` under an ordinary `gpui_kit::component::Root`
after `gpui_kit::init(cx)` and the application's theme/plugin initialization.
`host.mount()` is Dock content, not a replacement Root or a window constructor.
Use the application's existing window and shutdown owner; this example introduces
no user-facing secondary-window workflow. Window construction and final main
assembly are separate migration work until their delivery is integrated.

The counter state stays in its original entity across tab selection, split
movement and remount. Durable drafts and extra feature view state belong to the
feature's store. The shared payload schema remains `kind` plus optional `id` and
`path`; resource-specific state does not enter that envelope.

For header creation actions, construct `DockAction` values bound to the original
owner/scope and pass them in `DockActions`. The callback receives its original
tab-group target. Check `host.has_target(target, cx)` before the owner's resource
admission, then use `host.open_at(registration, target, window, cx)` for a new
page. An already-open key selects its retained location. A retired target refuses
new insertion. `DockActions::set_actions` / `set_labels` and
`PanelPresentation::update` / `set_close_label` refresh labels and callbacks;
follow them with `host.refresh_presentation(cx)` without replacing content.

For restoration, call `host.restore(saved, canonical_validate, window, cx)` with
the original owner's full workspace/resource validator. Full duplicate/shape
preflight runs before a factory acquires anything. The pure kind codec is an
identity translation; neither keys nor restore requests grant backend authority.
Factories may return `Pending` and retain the original `RestoreRequest` in their
own admitted job. Deliver the ready registration with `complete_restore` using
that same request. A refused result returns the registration intact to its owner.
Handle every `RestoreReport::rejected` result and `admission_errors` entry rather
than dropping an admitted feature outcome. `Unavailable(reason)` is a settled
attempt; `restore_failures` exposes reasons, and `retry_restore` starts a fresh
correlated attempt without duplicating pending work.

Dirty or resource-owning pages keep their own close choices, exact generation
stop/release acknowledgements and final cleanup. Retain the original
`CloseRequest` while pending; resolve it as cancelled, refused or accepted after
the matching owner operation. Frame removal never implies stopping a child agent
or abandoning an accepted background operation. Unknown saved leaves retain their
raw values and exact mounted identities, including equal-JSON peers.

Replacing the layout can detach a page while retaining its registration for
later remount. If the original owner instead settles that resource's retirement,
call `host.retire_detached(&registration, cx)` with the original registration.
The host refuses mounted pages and stale or replaced registrations; this call
does not stop a runtime. An unavailable slot awaiting a close decision also
refuses admission through `open`/`open_at` until that decision settles.

Presentation hooks and underlying panel lifecycle notifications run at the
Window effect boundary after framework mutation leases. They retain their
original callback/entity and deliver final inactive state on removal. Titles are
read synchronously without holding a presentation lock. The public `material_actions`, `presentation_lifecycle` and
`restore_compatibility` tests cover the optional paths above; the public sample is
`tests/public_registration.rs::ordinary_page::sample_opens_captures_and_reopens_via_registered_factory`.
Execute these tests against the source being delivered before reporting a pass.
TestPlatform controls do not establish native chrome, OS input or compositor
appearance; record those checks separately.
