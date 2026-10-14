//! Language selection uses the same retained Kit Select as other value controls.
use super::selection_guard::{Activation, ControlId, probe};
use crate::domain::settings::locale::LocalePreference;
use crate::ui::{
    app::AppView,
    components::selector::{Choice, Selector, select},
};
use gpui_kit::{
    Context, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _, Styled as _,
    Window, div,
};
use std::{cell::RefCell, rc::Rc};

#[derive(Default)]
pub(super) struct MenuState {
    selector: Selector<LocalePreference>,
    prior_focus: Option<FocusHandle>,
}
impl MenuState {
    pub(super) fn reset(&mut self) {
        *self = Self::default();
    }
    #[cfg(test)]
    pub(super) fn is_open(&self, cx: &gpui_kit::App) -> bool {
        self.selector.is_open(cx)
    }
    #[cfg(test)]
    pub(super) fn menu_handle(
        &self,
    ) -> Option<
        gpui_kit::WeakEntity<
            gpui_kit::component::select::SelectState<
                crate::ui::components::selector::Choices<LocalePreference>,
            >,
        >,
    > {
        self.selector.state.as_ref().map(|state| state.downgrade())
    }
}

pub(super) fn render(
    state: Rc<RefCell<MenuState>>,
    label: String,
    entries: [(LocalePreference, String); 3],
    selected: LocalePreference,
    window: &mut Window,
    cx: &mut Context<AppView>,
) -> impl IntoElement + use<> {
    let weak = cx.weak_entity();
    let choose: crate::ui::components::selector::Choose<LocalePreference> = Rc::new({
        let weak = weak.clone();
        move |choice, window, cx| {
            let weak = weak.clone();
            window.defer(cx, move |window, cx| {
                let _ = weak.update(cx, |view, cx| {
                    view.select_locale(choice, window, cx);
                    let menu = view.locale.menu.borrow();
                    menu.selector.close(window, cx);
                    if let Some(focus) = &menu.prior_focus {
                        focus.focus(window, cx);
                    }
                });
            });
        }
    });
    let owner = cx.entity_id();
    state.borrow_mut().selector.row_wrapper = Some(Rc::new({
        let choose = choose.clone();
        move |index, item, row| {
            let choose = choose.clone();
            let value = item.value;
            let activation: Activation = Rc::new(move |_, window, cx| choose(value, window, cx));
            probe(ControlId::Choice(owner, index), row, Some(activation)).into_any_element()
        }
    }));
    let choices = entries
        .into_iter()
        .enumerate()
        .map(|(index, (value, label))| Choice::new(format!("locale-choice-{index}"), value, label))
        .collect();
    let selector =
        state
            .borrow_mut()
            .selector
            .sync(choices, Some(selected), false, choose, window, cx);
    let keyboard = weak.clone();
    let outside = weak.clone();
    let activation: Activation = Rc::new(move |_, window, cx| {
        let _ = weak.update(cx, |view, cx| {
            let mut menu = view.locale.menu.borrow_mut();
            if menu.selector.is_open(cx) {
                menu.selector.close(window, cx);
                if let Some(focus) = &menu.prior_focus {
                    focus.focus(window, cx);
                }
            } else {
                menu.prior_focus = window.focused(cx);
                menu.selector.open(window, cx);
            }
        });
    });
    probe(
        ControlId::Trigger(owner),
        div()
            .w_full()
            .h(gpui_kit::px(40.))
            .on_key_down(move |event, window, cx| {
                if event.keystroke.key == "space" {
                    let _ = keyboard.update(cx, |view, cx| {
                        let menu = view.locale.menu.borrow();
                        if !menu.selector.is_open(cx) {
                            menu.selector.open(window, cx);
                            cx.stop_propagation();
                        }
                    });
                }
            })
            .on_action(|_: &gpui_kit::base::actions::Confirm, _, cx| cx.stop_propagation())
            .child(select("locale-selector", &selector, label, cx)),
        Some(activation),
    )
    .on_outside_press(move |window, cx| {
        let _ = outside.update(cx, |view, cx| {
            view.locale.menu.borrow().selector.close(window, cx)
        });
    })
}
