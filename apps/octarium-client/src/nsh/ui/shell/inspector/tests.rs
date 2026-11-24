use std::{cell::RefCell, rc::Rc};

use nsh_core::{Checked, element::Root};
use octarium_domain::settings::locale::SupportedLocale;
use octarium_i18n::I18n;

use super::*;
use crate::nsh::{ui::shell::menu::tests::MenuHarness, window::pane::projection::Pane};

#[component]
fn InspectorFixture() -> impl IntoElement {
    let state = ViewState::fixture_unavailable();
    let pane = Pane::new(&state);
    let layout = Layout::new(&state, &pane);
    let copy = signal_with(
        Rc::new(RefCell::new(I18n::new(SupportedLocale::EnUs))),
        SignalEquals::Never,
    );
    inspector(state, layout, copy.read_only()).h(px(400.0))
}

#[test]
fn inspector_git_uses_the_shared_custom_menu_and_shows_the_active_page() {
    let mut app = MenuHarness::without_motion(&Root::new::<InspectorFixture>(|| ()), 1440.0, 600.0);
    app.press("Panel options");
    assert!(app.has_menu());
    let items = app.menu_items();
    assert_eq!(items.len(), 1);
    let caption = items.into_iter().next().unwrap();
    let git = app.labels[&caption];
    assert_eq!(app.image_count(git), 2);
    assert_eq!(app.accessibility[&git].state.checked, Some(Checked::False));
    app.press(&caption);
    assert!(!app.has_menu());
    app.press("Panel options");
    let git = app.labels[&caption];
    assert_eq!(app.accessibility[&git].state.checked, Some(Checked::True));
    assert_eq!(app.vertical_scrolls.len(), 1);
}

#[test]
fn inspector_overlay_exposes_close_button_that_dismisses_drawer() {
    thread_local! {
        static OPEN: RefCell<Option<bool>> = const { RefCell::new(None) };
    }
    #[component]
    fn OverlayFixture() -> impl IntoElement {
        let state = ViewState::fixture_unavailable();
        let pane = Pane::new(&state);
        let layout = Layout::new(&state, &pane);
        let copy = signal_with(
            Rc::new(RefCell::new(I18n::new(SupportedLocale::EnUs))),
            SignalEquals::Never,
        );
        let open = layout.inspector_open();
        effect(move || {
            OPEN.with(|slot| *slot.borrow_mut() = Some(open.get()));
        });
        let open_state = state.clone();
        let open_layout = layout.clone();
        view()
            .w_full()
            .h_full()
            .child(
                nsh_base::button()
                    .accessibility_label("Open overlay")
                    .on_press(move || {
                        open_layout.show_auxiliary(&open_state, AuxiliaryPage::Files)
                    }),
            )
            .child(inspector(state, layout, copy.read_only()).h(px(400.0)))
    }
    let mut app = MenuHarness::without_motion(&Root::new::<OverlayFixture>(|| ()), 420.0, 600.0);
    app.press("Open overlay");
    assert_eq!(OPEN.with(|slot| *slot.borrow()), Some(true));
    app.press("Hide tools panel");
    assert_eq!(OPEN.with(|slot| *slot.borrow()), Some(false));
}
