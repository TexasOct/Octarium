//! The production request binding, not a second implementation of drawer policy.
use nsh_core::{EventKind, EventPayload, Point};

use super::*;

#[component]
fn SettingsFixture() -> impl IntoElement {
    let state = ViewState::fixture_unavailable();
    let pane = Pane::new(&state);
    let layout = Layout::new(&state, &pane);
    let settings = SettingsPanel::new(Err("isolated navigation fixture".into()));
    settings.is_open().set(true);
    let measure = layout.clone();
    let drawer = layout.navigation_overlay_open;
    let compact = layout.compact;
    bind_settings_navigation(&settings, &layout);
    view()
        .w_full()
        .h_full()
        .on_layout(move |bounds: &Bounds<Points>| measure.measured(bounds))
        .child(
            view()
                .optional_label(Some("Open directory".into()))
                .h(px(30.0))
                .on_press(move || drawer.set(true)),
        )
        .child(
            view()
                .optional_label(Some("Directory is open".into()))
                .h(px(1.0))
                .style_when(move || !drawer.get(), |s| s.hidden()),
        )
        .child(
            view()
                .relative()
                .flex_row()
                .flex_1()
                .min_h(px(0.0))
                .child(
                    view()
                        .w(px(195.0))
                        .min_h(px(0.0))
                        .style_when(
                            move || compact.get(),
                            |s| s.absolute().top(px(0.0)).bottom(px(0.0)).left(px(0.0)),
                        )
                        .child(settings.sidebar()),
                )
                .child(settings.page()),
        )
}

fn drawer_open(ui: &MenuHarness) -> bool {
    ui.core
        .measure(ui.labels["Directory is open"])
        .unwrap()
        .frame
        .size
        .height
        .0
        > 0.0
}

#[test]
fn compact_settings_directory_closes_on_repeated_activation_but_not_on_scrollspy_or_resize() {
    let mut ui = MenuHarness::new(&Root::new::<SettingsFixture>(|| ()), 500.0, 780.0);
    ui.core.set_content_culling(false);
    ui.settle();
    ui.press("Open directory");
    assert!(drawer_open(&ui));
    ui.press("Appearance · Theme");
    assert!(!drawer_open(&ui));
    ui.press("Open directory");
    ui.press("Appearance · Theme");
    assert!(
        !drawer_open(&ui),
        "repeated section activation must also dismiss the drawer"
    );
    ui.press("Open directory");
    let inherited = ui
        .labels
        .iter()
        .find(|(label, _)| label.starts_with("Unified font:"))
        .unwrap()
        .1;
    let mut scroll = *inherited;
    while ui.core.scroll_listener(scroll).is_none() {
        scroll = ui.parents[&scroll];
    }
    let offset = Point::new(px(0.0), px(400.0));
    ui.core.set_scroll_offset(scroll, offset, 100);
    ui.core
        .component_event(scroll, EventKind::Scroll, &EventPayload::Scroll(offset));
    ui.settle();
    assert!(drawer_open(&ui), "scrollspy must not dismiss the directory");
    ui.core
        .set_viewport(nsh_core::Size::new(px(480.0), px(780.0)));
    ui.settle();
    assert!(
        drawer_open(&ui),
        "resize must not replay a previous activation"
    );
}

#[test]
fn desktop_settings_activation_does_not_apply_the_compact_drawer_dismissal() {
    let mut ui = MenuHarness::new(&Root::new::<SettingsFixture>(|| ()), 1180.0, 780.0);
    ui.press("Open directory");
    ui.press("Appearance · Theme");
    assert!(drawer_open(&ui));
}
