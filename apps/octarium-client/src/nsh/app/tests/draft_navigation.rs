//! Actual retained shell wrappers and sidebar action after the compact-drawer merge.
use super::*;

#[component]
fn DraftNavigationFixture() -> impl IntoElement {
    let state = ViewState::fixture_unavailable();
    state.model.update(|model| {
        model.selected = Some(octarium_api::WorkspaceKey {
            backend: octarium_api::BackendId::parse("draft-navigation").unwrap(),
            workspace: octarium_domain::workspace::WorkspaceId::new(),
        });
    });
    let pane = Pane::new(&state);
    let layout = Layout::new(&state, &pane);
    let measure = layout.clone();
    let drawer = layout.navigation_overlay_open;
    let copy = signal_with(
        Rc::new(RefCell::new(octarium_i18n::I18n::new(
            SupportedLocale::EnUs,
        ))),
        SignalEquals::Never,
    );
    let settings_open = signal(false);
    let page = state.page;
    let composing = state.file_composing;
    view()
        .w_full()
        .h_full()
        .on_layout(move |bounds: &Bounds<Points>| measure.measured(bounds))
        .child(
            nsh_base::button()
                .accessibility_label("Show navigation")
                .on_press(move || drawer.set(true)),
        )
        .child(
            nsh_base::button()
                .accessibility_label("Show workspace")
                .on_press(move || page.set(crate::nsh::window::Page::Workspace)),
        )
        .child(
            nsh_base::button()
                .accessibility_label("Show settings")
                .on_press(move || settings_open.set(true)),
        )
        .child(
            nsh_base::button()
                .accessibility_label("Hide settings")
                .on_press(move || settings_open.set(false)),
        )
        .child(
            nsh_base::button()
                .accessibility_label("Pin native input")
                .on_press(move || composing.set(true)),
        )
        .child(
            nsh_base::button()
                .accessibility_label("Unpin native input")
                .on_press(move || composing.set(false)),
        )
        .child(
            view()
                .optional_label(Some("Navigation is open".into()))
                .h(px(1.0))
                .style_when(move || !drawer.get(), |s| s.hidden()),
        )
        .child(
            view()
                .relative()
                .flex_row()
                .flex_1()
                .min_h(px(0.0))
                .child(sidebar::navigation(
                    state.clone(),
                    layout.clone(),
                    settings_open,
                    copy.read_only(),
                ))
                .child(
                    workspace_area(&state, &layout, settings_open)
                        .optional_label(Some("Retained workspace".into())),
                )
                .child(
                    draft_area(&state, settings_open)
                        .optional_label(Some("Retained draft".into()))
                        .child(crate::nsh::ui::pages::workspace_draft::page(
                            state,
                            copy.read_only(),
                            computed(|| None),
                        )),
                ),
        )
}

fn open_draft(ui: &mut MenuHarness) {
    let label = octarium_i18n::I18n::new(SupportedLocale::EnUs)
        .tr(octarium_i18n::message::MessageId::WorkspaceDraftOpen, &[]);
    ui.press(&label);
}

fn width(ui: &MenuHarness, label: &str) -> f32 {
    ui.core
        .measure(ui.labels[label])
        .unwrap()
        .frame
        .size
        .width
        .0
}

#[test]
fn retained_draft_wrapper_never_competes_with_workspace_or_settings() {
    let mut ui = MenuHarness::new(&Root::new::<DraftNavigationFixture>(|| ()), 1500.0, 900.0);
    let workspace = ui.labels["Retained workspace"];
    let draft = ui.labels["Retained draft"];
    assert!(width(&ui, "Retained workspace") > 900.0);
    assert_eq!(width(&ui, "Retained draft"), 0.0);
    open_draft(&mut ui);
    assert_eq!(width(&ui, "Retained workspace"), 0.0);
    assert!(width(&ui, "Retained draft") > 900.0);
    ui.press("Show settings");
    assert_eq!(width(&ui, "Retained workspace"), 0.0);
    assert_eq!(width(&ui, "Retained draft"), 0.0);
    ui.press("Hide settings");
    assert!(width(&ui, "Retained draft") > 900.0);
    ui.press("Show workspace");
    assert!(width(&ui, "Retained workspace") > 900.0);
    assert_eq!(width(&ui, "Retained draft"), 0.0);
    assert_eq!(ui.labels["Retained workspace"], workspace);
    assert_eq!(ui.labels["Retained draft"], draft);
}

#[test]
fn compact_draft_action_dismisses_navigation_only_after_admitted_navigation() {
    let mut ui = MenuHarness::new(&Root::new::<DraftNavigationFixture>(|| ()), 500.0, 900.0);
    ui.press("Show navigation");
    assert!(
        ui.core
            .measure(ui.labels["Navigation is open"])
            .unwrap()
            .frame
            .size
            .height
            .0
            > 0.0
    );
    ui.press("Pin native input");
    open_draft(&mut ui);
    assert!(
        ui.core
            .measure(ui.labels["Navigation is open"])
            .unwrap()
            .frame
            .size
            .height
            .0
            > 0.0
    );
    assert_eq!(width(&ui, "Retained draft"), 0.0);
    ui.press("Unpin native input");
    open_draft(&mut ui);
    assert_eq!(
        ui.core
            .measure(ui.labels["Navigation is open"])
            .unwrap()
            .frame
            .size
            .height
            .0,
        0.0
    );
    assert!(width(&ui, "Retained draft") > 480.0);
    assert_eq!(width(&ui, "Retained workspace"), 0.0);
    ui.press("Show navigation");
    open_draft(&mut ui);
    assert_eq!(
        ui.core
            .measure(ui.labels["Navigation is open"])
            .unwrap()
            .frame
            .size
            .height
            .0,
        0.0,
        "repeated activation also dismisses the compact drawer"
    );
}

#[test]
fn actual_draft_editor_pins_navigation_until_ime_commit_and_stays_mounted() {
    use nsh_core::{EventKind, EventPayload};
    use octarium_ui_sessions::composer::{
        binding::Proposal,
        macos,
        protocol::{EditorEvent, EditorSnapshot, EventKind as EditorKind, Selection},
    };

    let mut ui = MenuHarness::new(&Root::new::<DraftNavigationFixture>(|| ()), 500.0, 900.0);
    open_draft(&mut ui);
    let native_ids = |ui: &MenuHarness| {
        ui.components
            .iter()
            .filter_map(|(&id, name)| (name == macos::NAME).then_some(id))
            .collect::<Vec<_>>()
    };
    let [id] = native_ids(&ui)[..] else {
        panic!("the page must mount exactly one native editor");
    };
    let proposal: Proposal =
        serde_json::from_value(ui.component_props[&id]["proposal"].clone()).unwrap();
    let mut event = EditorEvent {
        kind: EditorKind::Adopted,
        request_id: Some(proposal.request.request_id),
        authority_request: Some(proposal.authority_request),
        source: Some(proposal.source),
        current: EditorSnapshot {
            text: proposal.request.text,
            selection: proposal.request.selection.unwrap(),
            editable: true,
        },
        marked: false,
    };
    let emit = |ui: &mut MenuHarness, event: &EditorEvent| {
        assert!(ui.core.component_event(
            id,
            EventKind::NativeEvent,
            &EventPayload::Native {
                name: "editor".into(),
                data: serde_json::to_value(event).unwrap(),
            },
        ));
        ui.settle();
    };
    emit(&mut ui, &event);
    ui.press("Show navigation");
    event.kind = EditorKind::Changed;
    event.current.text = "中😀".into();
    event.current.selection = Selection { anchor: 3, head: 3 };
    event.marked = true;
    emit(&mut ui, &event);
    let drawer_height = |ui: &MenuHarness| {
        ui.core
            .measure(ui.labels["Navigation is open"])
            .unwrap()
            .frame
            .size
            .height
            .0
    };
    open_draft(&mut ui);
    assert!(drawer_height(&ui) > 0.0);
    event.marked = false;
    emit(&mut ui, &event);
    open_draft(&mut ui);
    assert_eq!(drawer_height(&ui), 0.0);

    ui.press("Show workspace");
    assert_eq!(width(&ui, "Retained draft"), 0.0);
    open_draft(&mut ui);
    assert!(width(&ui, "Retained draft") > 480.0);
    assert_eq!(native_ids(&ui), [id]);
    assert!(!ui.updates.contains(&(id, "delete")));
}
