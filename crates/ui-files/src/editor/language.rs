//! Files-only compact language control. The trigger shows the applied syntax;
//! the searchable menu checks the persisted automatic/manual policy.
use std::{cell::RefCell, rc::Rc};

use gpui_kit::{
    AnyElement, App, AppContext as _, Entity, InteractiveElement as _, IntoElement as _,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription,
    Task, TestSupportExt as _, Window,
    component::{
        IndexPath,
        select::{Select, SelectDelegate, SelectEvent, SelectItem, SelectState},
    },
    div, px,
};
use octarium_component::selector::Choice;
use octarium_ui_theme::{self as theme, MaterialTokens};

use super::FileLanguageControl;

#[derive(Clone)]
pub(super) struct Item {
    choice: Choice<Option<String>>,
    applied: SharedString,
}
impl SelectItem for Item {
    type Value = Option<String>;
    fn title(&self) -> SharedString {
        self.choice.label.clone()
    }
    fn value(&self) -> &Self::Value {
        &self.choice.value
    }
    fn display_title(&self) -> Option<AnyElement> {
        Some(
            div()
                .id("file-language-applied")
                .test_support()
                .aria_label(self.applied.clone())
                .min_w_0()
                .truncate()
                .child(self.applied.clone())
                .into_any_element(),
        )
    }
}
pub(super) struct Languages {
    items: Vec<Item>,
    filtered: Vec<usize>,
    manual: Option<String>,
    query: Rc<RefCell<String>>,
}
impl Languages {
    fn new(control: &FileLanguageControl, applied: &str, query: Rc<RefCell<String>>) -> Self {
        let mut this = Self {
            items: control
                .choices
                .iter()
                .cloned()
                .map(|choice| Item {
                    choice,
                    applied: applied.to_owned().into(),
                })
                .collect(),
            filtered: vec![],
            manual: control.selected.clone(),
            query,
        };
        let query = this.query.borrow().clone();
        this.filter(&query);
        this
    }
    fn filter(&mut self, query: &str) {
        *self.query.borrow_mut() = query.to_owned();
        let query = query.to_lowercase();
        self.filtered = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.choice.label.to_lowercase().contains(&query))
            .map(|(i, _)| i)
            .collect();
    }
}
impl SelectDelegate for Languages {
    type Item = Item;
    fn items_count(&self, _: usize) -> usize {
        self.filtered.len()
    }
    fn item(&self, index: IndexPath) -> Option<&Item> {
        self.items.get(*self.filtered.get(index.row)?)
    }
    fn position<T>(&self, value: &T) -> Option<IndexPath>
    where
        Self::Item: SelectItem<Value = T>,
        T: PartialEq,
    {
        self.filtered
            .iter()
            .position(|i| self.items[*i].value() == value)
            .map(|row| IndexPath::default().row(row))
    }
    fn perform_search(&mut self, query: &str, _: &mut Window, _: &mut App) -> Task<()> {
        self.filter(query);
        Task::ready(())
    }
    fn is_item_checked(&self, _: IndexPath, item: &Item, _: &[(IndexPath, Item)], _: &App) -> bool {
        item.choice.value == self.manual
    }
    fn render_item(
        &self,
        _: IndexPath,
        item: &Item,
        checked: bool,
        _: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        use gpui_kit::prelude::FluentBuilder as _;
        Some(
            div()
                .id(item.choice.id.clone())
                .test_support()
                .role(gpui_kit::Role::ListBoxOption)
                .aria_label(item.choice.label.clone())
                .aria_selected(checked)
                .flex()
                .items_center()
                .w_full()
                .gap(theme::spacing::SM)
                .child(div().flex_1().child(item.choice.label.clone()))
                .child(div().w(px(20.)).when(checked, |this| {
                    this.child(
                        div()
                            .id(format!("{}-checked", item.choice.id))
                            .test_support()
                            .child(
                                gpui_kit::component::Icon::new(gpui_kit::assets::IconName::Check)
                                    .size(px(14.)),
                            ),
                    )
                }))
                .text_color(MaterialTokens::current(cx).on_surface)
                .into_any_element(),
        )
    }
}

#[derive(Default)]
pub(super) struct LanguageChooser {
    state: Option<Entity<SelectState<Languages>>>,
    subscription: Option<Subscription>,
    query: Rc<RefCell<String>>,
    choices: Vec<Choice<Option<String>>>,
    manual: Option<Option<String>>,
    applied: String,
}
impl LanguageChooser {
    pub fn render(
        &mut self,
        control: &FileLanguageControl,
        applied: &str,
        window: &mut Window,
        cx: &mut App,
    ) -> Select<Languages> {
        if self.state.is_none() {
            let state = cx.new(|cx| {
                SelectState::new(
                    Languages::new(control, applied, self.query.clone()),
                    None,
                    window,
                    cx,
                )
                .searchable(true)
            });
            let choose = control.choose.clone();
            self.subscription = Some(window.subscribe(&state, cx, move |_, event, window, cx| {
                if let SelectEvent::Confirm(Some(value)) = event {
                    choose(value.clone(), window, cx);
                }
            }));
            self.state = Some(state);
        }
        let state = self.state.as_ref().unwrap();
        let changed = self.manual.as_ref() != Some(&control.selected);
        if self.choices != control.choices || changed || self.applied != applied {
            state.update(cx, |state, cx| {
                state.set_items(
                    Languages::new(control, applied, self.query.clone()),
                    window,
                    cx,
                );
                // Copy/resource refresh must retain an in-progress search.
                if changed || self.query.borrow().is_empty() {
                    state.set_selected_value(&control.selected, window, cx);
                }
                cx.notify();
            });
            self.choices = control.choices.clone();
            self.manual = Some(control.selected.clone());
            self.applied = applied.to_owned();
        }
        let tokens = MaterialTokens::current(cx);
        Select::new(state)
            .id("file-language")
            .appearance(false)
            .accessibility_label(format!("{}: {}", control.copy.label, applied))
            .placeholder(applied.to_owned())
            .w(px(136.))
            .h(px(28.))
            .px(theme::spacing::SM)
            .border_0()
            .rounded(theme::shape::CONTROL)
            .text_color(tokens.on_surface_variant)
            .text_size(theme::typography::LABEL_SMALL.size)
    }
}
