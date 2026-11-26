use nsh_core::{
    ApproxTextEngine, Core, Points, Size,
    element::{IntoElement, Root, component},
};

use crate::nsh::ui::shell::layout::{AuxiliaryPage, Layout, escape_admitted};

thread_local! {
    static TEST: std::cell::RefCell<Option<Box<dyn FnOnce()>>> = Default::default();
    static PANIC: std::cell::RefCell<Option<Box<dyn std::any::Any + Send>>> = Default::default();
}

#[component]
fn LayoutFixture() -> impl IntoElement {
    if let Some(test) = TEST.with(|slot| slot.borrow_mut().take())
        && let Err(payload) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(test))
    {
        PANIC.with(|slot| *slot.borrow_mut() = Some(payload));
    }
    nsh_core::prelude::view()
}

fn run(test: impl FnOnce() + 'static) {
    TEST.with(|slot| *slot.borrow_mut() = Some(Box::new(test)));
    let mut core = Core::new(ApproxTextEngine, Size::new(Points(1600.0), Points(900.0)));
    core.set_components(nsh_base::registry());
    core.mount_root(&Root::new::<LayoutFixture>(|| ()));
    core.commit();
    // Component panic isolation must not turn an assertion failure into a pass.
    if let Some(payload) = PANIC.with(|slot| slot.borrow_mut().take()) {
        std::panic::resume_unwind(payload);
    }
}

fn run_checked(test: impl FnOnce() + 'static) {
    run(test);
}

fn fixture(width: f32) -> (crate::nsh::ui::shell::layout::ViewState, Layout) {
    let state = crate::nsh::ui::shell::layout::ViewState::fixture_unavailable();
    state.split_leaf(octarium_ui_surface::dock::tiling::Axis::Horizontal);
    let pane = crate::nsh::ui::shell::layout::Pane::new(&state.for_leaf(0));
    let layout = Layout::at_size(&state, &pane, width, 900.0);
    (state, layout)
}

#[component]
fn OverlayCustody() -> impl IntoElement {
    use nsh_core::prelude::*;
    let occlusion = octarium_ui_theme::occlusion::Occlusion::install();
    let other = octarium_ui_theme::occlusion::Lease::new();
    let (state, layout) = fixture(500.0);
    let navigation = layout.clone();
    let navigation_state = state.clone();
    let tools = layout.clone();
    let tools_state = state.clone();
    let dismiss = layout.clone();
    let other_open = other.clone();
    view()
        .optional_label(move || Some(format!("blocked:{}", occlusion.blocked()).into()))
        .child(
            nsh_base::button()
                .accessibility_label("Navigation")
                .on_press(move || navigation.toggle_navigation(&navigation_state)),
        )
        .child(
            nsh_base::button()
                .accessibility_label("Tools")
                .on_press(move || tools.show_auxiliary(&tools_state, AuxiliaryPage::Git)),
        )
        .child(
            nsh_base::button()
                .accessibility_label("Dismiss")
                .on_press(move || dismiss.dismiss_overlay(&state)),
        )
        .child(
            nsh_base::button()
                .accessibility_label("Wide")
                .on_press(move || layout.size.set((1600.0, 900.0))),
        )
        .child(
            nsh_base::button()
                .accessibility_label("Other open")
                .on_press(move || other_open.set(true)),
        )
        .child(
            nsh_base::button()
                .accessibility_label("Other close")
                .on_press(move || other.set(false)),
        )
}

#[test]
fn narrow_drawers_occlude_native_hosts_until_dismissed_or_docked() {
    use crate::nsh::ui::shell::menu::tests::MenuHarness;
    let mut app = MenuHarness::new(&Root::new::<OverlayCustody>(|| ()), 500.0, 900.0);
    assert!(app.labels.contains_key("blocked:false"));
    app.press("Navigation");
    assert!(app.labels.contains_key("blocked:true"));
    app.press("Tools");
    assert!(app.labels.contains_key("blocked:true"));
    app.press("Dismiss");
    assert!(app.labels.contains_key("blocked:false"));
    app.press("Tools");
    app.press("Other open");
    app.press("Wide");
    assert!(
        app.labels.contains_key("blocked:true"),
        "another overlay retains its own lease"
    );
    app.press("Other close");
    assert!(
        app.labels.contains_key("blocked:false"),
        "docked tools must not hide the terminal"
    );
}

#[test]
fn editable_escape_is_present_only_for_one_dismissible_layer_and_clear_pins() {
    assert!(escape_admitted(false, false, false, false, true));
    assert!(!escape_admitted(false, false, false, false, false));
    assert!(!escape_admitted(true, false, false, false, true));
    assert!(!escape_admitted(false, true, false, false, true));
    assert!(!escape_admitted(false, false, true, false, true));
    assert!(!escape_admitted(false, false, false, true, true));
}

#[test]
fn shell_installs_editable_binding_dynamically_without_global_ime_swallow() {
    let source = include_str!("../../../app/bindings.rs");
    assert!(source.contains("if escape_layout.escape_enabled(&escape_state)"));
    assert!(source.contains("When::Always"));
    assert!(source.contains("repeat: false"));
    assert!(source.contains("pass_through: false"));
    assert!(source.contains("dismiss_overlay(&state)"));
}

#[test]
fn opening_narrow_overlay_does_not_reopen_closed_wide_inspector() {
    run_checked(|| {
        let (state, layout) = fixture(1600.);
        layout.close_auxiliary(&state);
        layout.size.set((1000., 900.));
        layout.show_auxiliary(&state, AuxiliaryPage::Git);
        assert!(layout.inspector_open().get());
        layout.size.set((1600., 900.));
        assert!(!layout.inspector_open().get());
    });
}

#[test]
fn docked_tools_selection_does_not_reopen_a_dismissed_narrow_drawer() {
    run_checked(|| {
        let (state, layout) = fixture(1000.0);
        layout.show_auxiliary(&state, AuxiliaryPage::Subagents);
        assert!(layout.inspector_open().get());
        layout.close_auxiliary(&state);
        assert!(!layout.inspector_open().get());
        layout.size.set((1200.0, 900.0));
        layout.close_auxiliary(&state);
        layout.show_auxiliary(&state, AuxiliaryPage::Subagents);
        assert!(layout.inspector_open().get());
        layout.size.set((1000.0, 900.0));
        assert!(!layout.inspector_open().get());
        assert!(layout.subagents_visible.get());
    });
}

#[test]
fn compact_navigation_can_close_and_reopen_and_respects_both_input_hosts() {
    run(|| {
        let (state, layout) = fixture(500.0);
        assert!(!layout.navigation_visible.get());
        layout.toggle_navigation(&state);
        assert!(layout.navigation_visible.get());
        layout.dismiss_overlay(&state);
        assert!(!layout.navigation_visible.get());
        layout.toggle_navigation(&state);
        assert!(layout.navigation_visible.get());
        let composer = crate::nsh::window::session::hosts::tests::fixture_session(
            &state,
            octarium_ui_surface::dock::tiling::LeafId(1),
        )
        .composer;
        composer.composing().set(true);
        layout.toggle_navigation(&state);
        assert!(layout.navigation_visible.get());
        assert!(!layout.escape_enabled(&state));
        composer.composing().set(false);
        layout.toggle_navigation(&state);
        assert!(!layout.navigation_visible.get());
    });
}

#[test]
fn third_leaf_and_all_native_pins_block_drawers_and_settings_guard() {
    run(|| {
        let (state, layout) = fixture(500.0);
        let third = state
            .for_leaf(1)
            .split_leaf(octarium_ui_surface::dock::tiling::Axis::Vertical)
            .unwrap();
        for pin in [
            crate::nsh::window::session::hosts::tests::fixture_session(&state, third)
                .composer
                .composing(),
            state.file_composing,
            state.terminal_composing,
        ] {
            pin.set(true);
            // Titlebar settings/theme entry uses this exact shared admission guard.
            assert!(state.navigation_blocked());
            layout.toggle_navigation(&state);
            layout.show_auxiliary(&state, AuxiliaryPage::Git);
            assert!(!layout.navigation_visible.get());
            assert!(!layout.inspector_open().get());
            assert!(!layout.escape_enabled(&state));
            pin.set(false);
        }
        let titlebar = include_str!("../titlebar.rs");
        assert!(titlebar.contains("computed(move || guarded.navigation_blocked())"));
        assert!(titlebar.contains("if !blocked.get()"));
        layout.toggle_navigation(&state);
        assert!(layout.navigation_visible.get());
    });
}
#[test]
fn close_confirmation_has_escape_priority_and_pending_cannot_be_dismissed() {
    run(|| {
        let (state, layout) = fixture(500.0);
        layout.toggle_navigation(&state);
        let pane = crate::nsh::ui::shell::layout::Pane::new(&state.for_leaf(0));
        let confirm =
            crate::nsh::window::closing::policy::CloseRequirement::Confirm(Default::default());
        pane.close_leaf_with(confirm.clone());
        assert!(layout.escape_enabled(&state));
        layout.dismiss_overlay(&state);
        assert!(state.closes.get().requests.is_empty());
        assert!(layout.navigation_visible.get());
        pane.close_leaf_with(confirm);
        let id = state.closes.get().requests[0].id;
        // Queue admission models an in-flight resource result without structural close.
        state.closes.update(|q| {
            q.confirm(id);
        });
        assert!(!layout.escape_enabled(&state));
        layout.dismiss_overlay(&state);
        assert_eq!(state.closes.get().requests.len(), 1);
        assert!(layout.navigation_visible.get());
    });
}
#[test]
fn narrowing_only_projects_saved_drawer_widths() {
    run(|| {
        let (_, layout) = fixture(1600.0);
        layout
            .navigation_resize
            .set(super::ResizeState::with_width(350.0));
        layout
            .inspector_resize
            .set(super::ResizeState::with_width(460.0));
        assert_eq!(layout.navigation_width.get(), 350.0);
        assert_eq!(layout.inspector_width.get(), 460.0);
        layout.size.set((1081.0, 900.0));
        assert!(layout.navigation_width.get() < 350.0);
        assert!(layout.inspector_width.get() < 460.0);
        layout.size.set((1600.0, 900.0));
        assert_eq!(layout.navigation_width.get(), 350.0);
        assert_eq!(layout.inspector_width.get(), 460.0);
    });
}

#[test]
fn paused_sessions_list_has_no_mount_data_projection_or_navigation_entry() {
    let modules = include_str!("../../../ui.rs");
    assert!(!modules.lines().any(|line| {
        line.trim_start()
            .starts_with("pub(crate) mod conversations;")
    }));
    for app in [
        include_str!("../../../app.rs"),
        include_str!("../../../app/surfaces.rs"),
    ] {
        assert!(!app.contains(".child(conversations("));
        assert!(!app.contains("list_page_active"));
    }
    let sidebar = include_str!("../sidebar.rs");
    assert!(!sidebar.contains("toggle_session_list"));
    assert!(!sidebar.contains("open_conversations"));
    run_checked(|| {
        let (state, layout) = fixture(1600.0);
        let widths = (layout.navigation_width.get(), layout.inspector_width.get());
        layout.open_session(&state);
        layout.back(&state);
        assert_eq!(
            (layout.navigation_width.get(), layout.inspector_width.get()),
            widths,
            "desktop navigation reserves no Sessions-list column"
        );
        assert!(!layout.focus_overlay_open());
    });
}

#[test]
fn compact_back_returns_directly_to_workspace_without_closing_the_session() {
    run_checked(|| {
        let (state, layout) = fixture(500.0);
        let workspace = octarium_api::WorkspaceKey {
            backend: octarium_api::BackendId::parse("list-tests").unwrap(),
            workspace: octarium_domain::workspace::WorkspaceId::parse("workspace").unwrap(),
        };
        state
            .model
            .update(|model| model.selected = Some(workspace.clone()));
        state.selected.set(Some(octarium_api::SessionKey {
            workspace: workspace.clone(),
            session: octarium_domain::SessionId::new("session"),
        }));
        assert_eq!(
            layout.compact_page.get(),
            crate::nsh::ui::shell::layout::CompactPage::Workspaces
        );
        layout.open_session(&state);
        assert_eq!(
            layout.compact_page.get(),
            crate::nsh::ui::shell::layout::CompactPage::Session
        );
        layout.back(&state);
        assert_eq!(
            layout.compact_page.get(),
            crate::nsh::ui::shell::layout::CompactPage::Workspaces
        );
        assert!(layout.navigation_overlay_open.get());
        assert!(
            state.selected.get().is_some(),
            "Back never closes the session"
        );
    });
}

#[test]
fn entering_compact_projects_the_current_session_without_closing_it() {
    run_checked(|| {
        let (state, layout) = fixture(1600.0);
        let workspace = octarium_api::WorkspaceKey {
            backend: octarium_api::BackendId::parse("list-tests").unwrap(),
            workspace: octarium_domain::workspace::WorkspaceId::parse("workspace").unwrap(),
        };
        let key = octarium_api::SessionKey {
            workspace: workspace.clone(),
            session: octarium_domain::SessionId::new("session"),
        };
        state.model.update(|model| model.selected = Some(workspace));
        state.active().selected.set(Some(key.clone()));
        let bounds = |width| {
            nsh_core::Bounds::new(
                nsh_core::Point {
                    x: Points(0.0),
                    y: Points(0.0),
                },
                Size::new(Points(width), Points(900.0)),
            )
        };
        layout.measured(&bounds(500.0));
        assert_eq!(layout.compact_page.get(), super::CompactPage::Session);
        assert_eq!(state.active().selected.get(), Some(key));
        layout.back(&state);
        assert_eq!(layout.compact_page.get(), super::CompactPage::Workspaces);
        assert!(layout.navigation_overlay_open.get());
        // Measurements within Compact must preserve the user's Back navigation.
        layout.measured(&bounds(480.0));
        assert_eq!(layout.compact_page.get(), super::CompactPage::Workspaces);
    });
}

#[test]
fn composition_blocks_workspace_and_session_navigation() {
    run_checked(|| {
        let (state, layout) = fixture(500.0);
        let composer = crate::nsh::window::session::hosts::tests::fixture_session(
            &state,
            octarium_ui_surface::dock::tiling::LeafId(1),
        )
        .composer;
        layout.open_session(&state);
        let page = layout.compact_page.get_untracked();
        composer.composing().set(true);
        layout.open_session(&state);
        layout.back(&state);
        assert_eq!(layout.compact_page.get_untracked(), page);
        composer.composing().set(false);
        layout.back(&state);
        assert_ne!(layout.compact_page.get_untracked(), page);
    });
}

#[test]
fn compact_details_take_the_window_and_return_through_the_titlebar() {
    run_checked(|| {
        let (state, layout) = fixture(500.0);
        // The drawer keeps its 24pt gutter; the detail takes the window.
        assert_eq!(layout.navigation_width.get(), 316.0);
        assert_eq!(layout.inspector_width.get(), 500.0);
        assert!(!layout.compact_detail().get());
        layout.show_auxiliary(&state, AuxiliaryPage::Git);
        assert!(layout.compact_detail().get());
        assert!(layout.inspector_open().get());
        layout.close_auxiliary(&state);
        assert!(!layout.compact_detail().get());
        assert!(!layout.inspector_open().get());
        // A wide window keeps the docked inspector and its own titlebar.
        let (wide, wide_layout) = fixture(1600.0);
        wide_layout.show_auxiliary(&wide, AuxiliaryPage::Git);
        assert!(wide_layout.inspector_open().get());
        assert!(!wide_layout.compact_detail().get());
    });
}
