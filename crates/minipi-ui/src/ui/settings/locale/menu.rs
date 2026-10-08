//! Controlled locale popover; PopupMenu retains keyboard and focus behavior.

use super::selection_guard::{Activation, ControlId, probe};
use crate::domain::settings::locale::LocalePreference;
use crate::ui::app::AppView;
use gpui_kit::base::Popover;
use gpui_kit::component::button::Button;
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::{
    Context, DismissEvent, Entity, Focusable as _, InteractiveElement as _, IntoElement,
    MouseButton, ParentElement as _, SharedString, Styled as _, WeakEntity, div,
};
use std::{cell::RefCell, rc::Rc};

#[derive(Default)]
pub(super) struct MenuState {
    open: bool,
    menu: Option<Entity<PopupMenu>>,
}

#[cfg(test)]
impl MenuState {
    pub(super) fn menu_handle(&self) -> Option<WeakEntity<PopupMenu>> {
        self.menu.as_ref().map(Entity::downgrade)
    }
}

pub(super) fn render(
    state: Rc<RefCell<MenuState>>,
    trigger: Button,
    entries: [(LocalePreference, String); 3],
    selected: LocalePreference,
    cx: &mut Context<AppView>,
) -> impl IntoElement + use<> {
    let weak = cx.weak_entity();
    let owner = cx.entity().entity_id();
    let open = state.borrow().open;
    let toggle: Activation = {
        let weak = weak.clone();
        Rc::new(move |_, window, cx| {
            let _ = weak.update(cx, |view, cx| {
                let mut state = view.locale.menu.borrow_mut();
                if state.open == open {
                    state.open = !open;
                    if !state.open {
                        state.menu = None;
                    }
                    window.refresh();
                    cx.notify();
                }
            });
        })
    };
    let click = toggle.clone();
    let change = weak.clone();
    Popover::new("locale-popover")
        .open(open)
        .overlay_closable(false)
        .trigger_with(move |_, _, _| {
            probe(
                ControlId::Trigger(owner),
                trigger
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(move |event, window, cx| click(event, window, cx)),
                Some(toggle),
            )
            .into_any_element()
        })
        .on_open_change(move |open, _, cx| {
            let _ = change.update(cx, |view, cx| {
                let mut state = view.locale.menu.borrow_mut();
                state.open = *open;
                if !state.open {
                    state.menu = None;
                }
                cx.notify();
            });
        })
        .content(move |_, window, cx| {
            let existing = state.borrow().menu.clone();
            let menu = existing.unwrap_or_else(|| {
                let menu = PopupMenu::build(window, cx, |menu, _, cx| {
                    let menu_id = cx.entity().entity_id();
                    let menu_weak = cx.weak_entity();
                    entries
                        .iter()
                        .enumerate()
                        .fold(menu, |menu, (index, (choice, label))| {
                            let handler = choose(weak.clone(), *choice);
                            let activation: Activation = {
                                let handler = handler.clone();
                                let menu = menu_weak.clone();
                                Rc::new(move |event, window, cx| {
                                    if let Some(menu) = menu.upgrade()
                                        && menu.focus_handle(cx).contains_focused(window, cx)
                                    {
                                        handler(event, window, cx);
                                        window.dispatch_action(
                                            Box::new(gpui_kit::base::actions::Cancel),
                                            cx,
                                        );
                                    }
                                })
                            };
                            // The item factory clones this label every render, so
                            // keep it cheap to clone.
                            let label: SharedString = label.into();
                            menu.item(
                                PopupMenuItem::element(move |_, _| {
                                    probe(
                                        ControlId::Choice(menu_id, index),
                                        div().flex_1().self_stretch().flex().items_center().child(
                                            gpui_kit::Text::new(
                                                "locale-choice-label".into(),
                                                label.clone(),
                                            ),
                                        ),
                                        Some(activation.clone()),
                                    )
                                })
                                .checked(*choice == selected)
                                .on_click(move |event, window, cx| handler(event, window, cx)),
                            )
                        })
                });
                let popup = cx.weak_entity();
                let weak = weak.clone();
                window
                    .subscribe(&menu, cx, move |_, _: &DismissEvent, window, cx| {
                        let _ = popup.update(cx, |state, cx| state.dismiss(window, cx));
                        let _ = weak.update(cx, |view, cx| {
                            let mut state = view.locale.menu.borrow_mut();
                            state.open = false;
                            state.menu = None;
                            cx.notify();
                        });
                        window.refresh();
                    })
                    .detach();
                state.borrow_mut().menu = Some(menu.clone());
                menu.focus_handle(cx).focus(window, cx);
                menu
            });
            probe(ControlId::Menu(menu.entity_id()), menu, None)
        })
}

fn choose(weak: WeakEntity<AppView>, choice: LocalePreference) -> Activation {
    Rc::new(move |_, window, cx| {
        let _ = weak.update(cx, |view, cx| view.select_locale(choice, window, cx));
    })
}
