//! Retained Kit Select controls. Feature owners supply authoritative values and commands.
use crate::theme::{self, MaterialTokens};
use gpui_kit::component::select::{Select, SelectDelegate, SelectEvent, SelectItem, SelectState};
use gpui_kit::component::{Icon, IconName, IndexPath, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, Entity, FocusHandle, Focusable as _, InteractiveElement as _,
    IntoElement, ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Task, TestSupportExt as _, Window, div, px,
};
use std::{cell::RefCell, rc::Rc};

#[derive(Default)]
struct SelectTriggers(Vec<(gpui_kit::WindowId, gpui_kit::WeakFocusHandle, CloseSelector)>);
impl gpui_kit::Global for SelectTriggers {}
type CloseSelector = Rc<dyn Fn(&mut Window, &mut App)>;

/// Inputs receive the same pointer press that dismisses a Kit Select popup.
/// The Kit's popup otherwise consumes that press before the destination can focus.
pub(in crate::ui) fn dismiss_before_input(window: &mut Window, cx: &mut App) {
    if !cx.has_global::<SelectTriggers>() {
        return;
    }
    let triggers = cx.global_mut::<SelectTriggers>();
    triggers.0.retain(|(_, focus, _)| focus.upgrade().is_some());
    let handles = triggers
        .0
        .iter()
        .filter(|(id, _, _)| *id == window.window_handle().window_id())
        .map(|(_, _, close)| close.clone())
        .collect::<Vec<_>>();
    for close in handles {
        close(window, cx);
    }
    cx.propagate();
}

pub(in crate::ui) type Choose<V> = Rc<dyn Fn(V, &mut Window, &mut App)>;
pub(in crate::ui) type RowWrapper<V> = Rc<dyn Fn(usize, &Choice<V>, AnyElement) -> AnyElement>;

#[derive(Clone, PartialEq)]
pub(in crate::ui) struct Choice<V: Clone + PartialEq> {
    pub value: V,
    pub label: SharedString,
    pub id: SharedString,
    pub group: Option<String>,
    pub detail: Option<String>,
    pub disabled: bool,
    pub checked: bool,
}

impl<V: Clone + PartialEq> Choice<V> {
    pub fn new(id: impl Into<SharedString>, value: V, label: impl Into<SharedString>) -> Self {
        Self {
            value,
            label: label.into(),
            id: id.into(),
            group: None,
            detail: None,
            disabled: false,
            checked: false,
        }
    }
}

impl<V: Clone + PartialEq> SelectItem for Choice<V> {
    type Value = V;
    fn title(&self) -> SharedString {
        self.label.clone()
    }
    fn value(&self) -> &V {
        &self.value
    }
    fn disabled(&self) -> bool {
        self.disabled
    }
    fn matches(&self, query: &str) -> bool {
        let query = query.to_lowercase();
        self.label.to_lowercase().contains(&query)
            || self
                .group
                .as_ref()
                .is_some_and(|s| s.to_lowercase().contains(&query))
            || self
                .detail
                .as_ref()
                .is_some_and(|s| s.to_lowercase().contains(&query))
    }
}

pub(in crate::ui) struct Choices<V: Clone + PartialEq> {
    items: Vec<Choice<V>>,
    groups: Vec<(Option<String>, Vec<usize>)>,
    wrapper: Option<RowWrapper<V>>,
    query: Rc<RefCell<String>>,
}
impl<V: Clone + PartialEq> Choices<V> {
    fn new(items: Vec<Choice<V>>, query: Rc<RefCell<String>>) -> Self {
        let current_query = query.borrow().clone();
        let mut this = Self {
            items,
            groups: vec![],
            wrapper: None,
            query,
        };
        this.filter(&current_query);
        this
    }
    fn filter(&mut self, query: &str) {
        *self.query.borrow_mut() = query.to_owned();
        self.groups.clear();
        for (index, item) in self
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.matches(query))
        {
            if let Some((_, rows)) = self
                .groups
                .iter_mut()
                .find(|(group, _)| group == &item.group)
            {
                rows.push(index);
            } else {
                self.groups.push((item.group.clone(), vec![index]));
            }
        }
    }
}
impl<V: Clone + PartialEq + 'static> SelectDelegate for Choices<V> {
    type Item = Choice<V>;
    fn sections_count(&self, _: &App) -> usize {
        self.groups.len().max(1)
    }
    fn items_count(&self, section: usize) -> usize {
        self.groups.get(section).map_or(0, |(_, rows)| rows.len())
    }
    fn item(&self, ix: IndexPath) -> Option<&Self::Item> {
        self.items.get(*self.groups.get(ix.section)?.1.get(ix.row)?)
    }
    fn position<T>(&self, value: &T) -> Option<IndexPath>
    where
        Self::Item: SelectItem<Value = T>,
        T: PartialEq,
    {
        for (section, (_, rows)) in self.groups.iter().enumerate() {
            if let Some(row) = rows
                .iter()
                .position(|&index| self.items[index].value() == value)
            {
                return Some(IndexPath::default().section(section).row(row));
            }
        }
        None
    }
    fn perform_search(&mut self, query: &str, _: &mut Window, _: &mut App) -> Task<()> {
        self.filter(query);
        Task::ready(())
    }
    fn is_item_checked(
        &self,
        _: IndexPath,
        item: &Self::Item,
        _: &[(IndexPath, Self::Item)],
        _: &App,
    ) -> bool {
        item.checked
    }
    fn render_section_header(
        &self,
        section: usize,
        _: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        let title = self.groups.get(section)?.0.as_ref()?;
        Some(
            div()
                .px(theme::spacing::SM)
                .py(theme::spacing::XS)
                .text_size(theme::typography::LABEL_SMALL.size)
                .text_color(MaterialTokens::current(cx).on_surface_variant)
                .child(title.clone())
                .into_any_element(),
        )
    }
    fn render_item(
        &self,
        ix: IndexPath,
        item: &Self::Item,
        checked: bool,
        _: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        let tokens = MaterialTokens::current(cx);
        let row = div()
            .id(item.id.clone())
            .test_support()
            .w_full()
            .min_w_0()
            .h_flex()
            .role(gpui_kit::Role::ListBoxOption)
            .aria_label(item.label.clone())
            .aria_selected(checked)
            .gap(theme::spacing::SM)
            .child(
                div()
                    .id(format!("{}-label", item.id))
                    .test_support()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .aria_label(item.label.clone())
                    .child(div().truncate().child(item.label.clone()))
                    .when_some(item.detail.clone(), |this, detail| {
                        this.child(
                            div()
                                .text_size(theme::typography::LABEL_SMALL.size)
                                .text_color(tokens.on_surface_variant)
                                .truncate()
                                .child(detail),
                        )
                    }),
            )
            .child(
                div()
                    .id(format!("{}-marker", item.id))
                    .test_support()
                    .w(px(20.))
                    .flex_none()
                    .when(checked, |this| {
                        this.child(
                            div()
                                .id(format!("{}-checked", item.id))
                                .test_support()
                                .child(Icon::new(IconName::Check).size(px(14.))),
                        )
                    }),
            )
            .into_any_element();
        Some(if let Some(wrapper) = &self.wrapper {
            wrapper(ix.row, item, row)
        } else {
            row
        })
    }
}

/// Stable state, refreshed only when the feature's choices or committed value change.
/// Programmatic synchronization never invokes the feature command callback.
pub(in crate::ui) struct Selector<V: Clone + PartialEq + 'static> {
    pub state: Option<Entity<SelectState<Choices<V>>>>,
    entries: Vec<Choice<V>>,
    selected: Option<V>,
    projected: Option<V>,
    query: Rc<RefCell<String>>,
    pending_selection_sync: bool,
    subscription: Option<Subscription>,
    trigger_focus: Option<FocusHandle>,
    pub row_wrapper: Option<RowWrapper<V>>,
}
impl<V: Clone + PartialEq + 'static> Default for Selector<V> {
    fn default() -> Self {
        Self {
            state: None,
            entries: vec![],
            selected: None,
            projected: None,
            query: Rc::default(),
            pending_selection_sync: false,
            subscription: None,
            trigger_focus: None,
            row_wrapper: None,
        }
    }
}
impl<V: Clone + PartialEq + 'static> Selector<V> {
    pub fn sync(
        &mut self,
        mut entries: Vec<Choice<V>>,
        selected: Option<V>,
        searchable: bool,
        choose: Choose<V>,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<SelectState<Choices<V>>> {
        for item in &mut entries {
            item.checked = selected.as_ref() == Some(&item.value);
        }
        if self.state.is_none() {
            let state = cx.new(|cx| {
                SelectState::new(
                    Choices::<V>::new(vec![], self.query.clone()),
                    None,
                    window,
                    cx,
                )
                .searchable(searchable)
            });
            self.trigger_focus = Some(state.focus_handle(cx));
            if !cx.has_global::<SelectTriggers>() {
                cx.set_global(SelectTriggers::default());
            }
            let weak = state.downgrade();
            let trigger = self.trigger_focus.as_ref().unwrap().downgrade();
            let triggers = cx.global_mut::<SelectTriggers>();
            triggers.0.retain(|(_, focus, _)| focus.upgrade().is_some());
            triggers.0.push((
                window.window_handle().window_id(),
                trigger.clone(),
                Rc::new(move |window, cx| {
                    let Some(state) = weak.upgrade() else {
                        return;
                    };
                    let Some(trigger) = trigger.upgrade() else {
                        return;
                    };
                    if state.focus_handle(cx) != trigger {
                        trigger.dispatch_action(&gpui_kit::base::actions::Cancel, window, cx);
                    }
                }),
            ));
            self.subscription = Some(window.subscribe(&state, cx, move |_, event, window, cx| {
                if let SelectEvent::Confirm(Some(value)) = event {
                    choose(value.clone(), window, cx);
                }
            }));
            self.state = Some(state);
        }
        let state = self.state.as_ref().unwrap();
        let selection_changed =
            self.selected != selected || state.read(cx).selected_value() != self.projected.as_ref();
        let query_empty = self.query.borrow().is_empty();
        if self.entries != entries
            || selection_changed
            || (self.pending_selection_sync && query_empty)
        {
            self.entries = entries.clone();
            self.selected = selected.clone();
            let wrapper = self.row_wrapper.clone();
            let reset_selection = selection_changed || query_empty;
            let query = self.query.clone();
            state.update(cx, |state, cx| {
                let mut choices = Choices::new(entries, query);
                choices.wrapper = wrapper;
                state.set_items(choices, window, cx);
                // Catalog refreshes and eligibility changes keep the active
                // query. Kit's value setter clears it, so defer reprojection
                // until dismissal unless the authoritative value changed.
                if reset_selection {
                    if let Some(value) = selected {
                        state.set_selected_value(&value, window, cx);
                    } else {
                        state.set_selected_index(None, window, cx);
                    }
                }
                cx.notify();
            });
            self.projected = state.read(cx).selected_value().cloned();
            self.pending_selection_sync = !reset_selection;
        }
        state.clone()
    }
    pub fn is_open(&self, cx: &App) -> bool {
        self.state
            .as_ref()
            .zip(self.trigger_focus.as_ref())
            .is_some_and(|(state, trigger)| state.focus_handle(cx) != *trigger)
    }
    pub fn close(&self, window: &mut Window, cx: &mut App) {
        if self.is_open(cx) {
            let content = self.state.as_ref().unwrap().focus_handle(cx);
            let previous = window
                .focused(cx)
                .filter(|focus| !content.contains(focus, window));
            // Dispatch synchronously at the semantic root. Window::dispatch_action
            // defers, and the old popup could otherwise consume the destination click.
            self.trigger_focus.as_ref().unwrap().dispatch_action(
                &gpui_kit::base::actions::Cancel,
                window,
                cx,
            );
            if let Some(previous) = previous {
                previous.focus(window, cx);
            }
        }
    }
    pub fn open(&self, window: &mut Window, cx: &mut App) {
        if let Some(focus) = &self.trigger_focus {
            focus.focus(window, cx);
            focus.dispatch_action(
                &gpui_kit::base::actions::Confirm { secondary: false },
                window,
                cx,
            );
        }
    }
}

pub(in crate::ui) fn select<D: SelectDelegate + 'static>(
    id: impl Into<gpui_kit::ElementId>,
    state: &Entity<SelectState<D>>,
    label: impl Into<SharedString>,
    cx: &App,
) -> Select<D> {
    let tokens = MaterialTokens::current(cx);
    Select::new(state)
        .id(id)
        .accessibility_label(label)
        .w_full()
        .min_w_0()
        .h(px(40.))
        .rounded(theme::shape::CONTROL)
        .px(px(12.))
        .bg(tokens.surface_container_low)
        .text_color(tokens.on_surface)
        .border_color(tokens.outline_variant)
}
