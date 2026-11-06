//! Retained searchable picker for composer setting triggers.
//!
//! The picker owns the popover's open state, search field, grouped result list
//! and trigger focus. Features supply choices, the selected value, an optional
//! loading/error footer and the confirm/open callbacks; catalog, command
//! admission and draft state stay with the feature.
use std::rc::Rc;

use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, Focusable as _,
    InteractiveElement as _, IntoElement, ParentElement as _, Rems, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Task, TestSupportExt as _, Window,
    base::actions::Confirm,
    component::{
        IndexPath, StyledExt as _,
        list::{List, ListDelegate, ListItem, ListState},
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use octarium_ui_theme::{MaterialTokens, shape, spacing, typography};

use crate::{
    controls::setting_trigger,
    overlay::framed_popover,
    search::{PopupSearch, PopupSearchEvent},
};

/// Confirm callback for one chosen value.
pub type PickerConfirm<V> = Rc<dyn Fn(V, &mut Window, &mut App)>;
pub type PickerAction = Rc<dyn Fn(&mut Window, &mut App)>;
/// Open/close notification (the picker owns the state).
pub type PickerOpen = Rc<dyn Fn(bool, &mut Window, &mut App)>;
/// A deferred status surface (loading/error/footer) built per frame.
pub type PickerStatus = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

/// One result row. `checked` is the committed value; `disabled` refuses
/// activation while the row stays visible.
#[derive(Clone, PartialEq)]
pub struct PickerChoice<V: Clone + PartialEq> {
    pub value: V,
    pub id: SharedString,
    pub label: SharedString,
    pub detail: Option<SharedString>,
    /// Optional hover-only explanation; does not reserve a supporting-text row.
    pub tooltip: Option<SharedString>,
    pub aria_label: Option<SharedString>,
    pub group: Option<SharedString>,
    pub checked: bool,
    pub disabled: bool,
}

impl<V: Clone + PartialEq> PickerChoice<V> {
    pub fn new(id: impl Into<SharedString>, value: V, label: impl Into<SharedString>) -> Self {
        Self {
            value,
            id: id.into(),
            label: label.into(),
            detail: None,
            tooltip: None,
            aria_label: None,
            group: None,
            checked: false,
            disabled: false,
        }
    }
}

#[derive(Clone)]
pub struct PickerOptions {
    /// Popover surface identity.
    pub popup_id: SharedString,
    /// Popover content identity (the list/status container).
    pub content_id: SharedString,
    /// Focus wrapper identity around the trigger.
    pub focus_id: SharedString,
    /// Trigger identity.
    pub trigger_id: SharedString,
    pub search_placeholder: SharedString,
    pub empty: SharedString,
    pub searchable: bool,
    /// Maximum trigger width; `None` lets the caller's lane decide.
    pub max_width: Option<Rems>,
    /// Fixed popup width; `None` keeps the shared 24rem reading width.
    pub content_width: Option<Rems>,
    /// Size the result area to its rows, up to the 15rem cap, instead of
    /// reserving the full catalog lane. Useful for short menus such as levels.
    pub fit_content: bool,
}

/// A retained choice picker. Create it with `Picker::new`, call
/// [`Picker::sync`] each render, then [`Picker::element`].
pub struct Picker<V: Clone + PartialEq + 'static> {
    options: PickerOptions,
    open: bool,
    search: Entity<PopupSearch>,
    list: Entity<ListState<PickerDelegate<V>>>,
    trigger_focus: FocusHandle,
    on_open: Option<PickerOpen>,
    _search_events: Subscription,
}

struct PickerDelegate<V: Clone + PartialEq + 'static> {
    choices: Vec<PickerChoice<V>>,
    groups: Vec<(Option<SharedString>, Vec<usize>)>,
    query: String,
    selected: Option<IndexPath>,
    selected_value: Option<V>,
    enabled: bool,
    empty: SharedString,
    on_confirm: PickerConfirm<V>,
    on_cancel: PickerAction,
}

impl<V: Clone + PartialEq + 'static> PickerDelegate<V> {
    fn filter(&mut self) {
        let query = self.query.to_lowercase();
        let mut groups: Vec<(Option<SharedString>, Vec<usize>)> = Vec::new();
        for (index, choice) in self.choices.iter().enumerate() {
            let matches = query.is_empty()
                || choice.label.to_lowercase().contains(&query)
                || choice
                    .detail
                    .as_ref()
                    .is_some_and(|detail| detail.to_lowercase().contains(&query))
                || choice
                    .tooltip
                    .as_ref()
                    .is_some_and(|tooltip| tooltip.to_lowercase().contains(&query))
                || choice
                    .group
                    .as_ref()
                    .is_some_and(|group| group.to_lowercase().contains(&query));
            if !matches {
                continue;
            }
            match groups.iter_mut().find(|(group, _)| group == &choice.group) {
                Some((_, rows)) => rows.push(index),
                None => groups.push((choice.group.clone(), vec![index])),
            }
        }
        self.groups = groups;
    }
}

impl<V: Clone + PartialEq + 'static> ListDelegate for PickerDelegate<V> {
    type Item = ListItem;

    fn perform_search(
        &mut self,
        query: &str,
        _: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> Task<()> {
        self.query = query.to_owned();
        self.filter();
        self.selected = None;
        cx.notify();
        Task::ready(())
    }

    fn sections_count(&self, _: &App) -> usize {
        self.groups.len().max(1)
    }

    fn items_count(&self, section: usize, _: &App) -> usize {
        self.groups.get(section).map_or(0, |group| group.1.len())
    }

    fn render_section_header(
        &mut self,
        section: usize,
        _: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> Option<impl IntoElement> {
        let group = self.groups.get(section)?.0.clone()?;
        Some(
            div()
                .px(spacing::MD)
                .py(spacing::XS)
                .text_size(typography::LABEL_SMALL.size)
                .line_height(typography::LABEL_SMALL.line_height)
                .text_color(MaterialTokens::current(cx).on_surface_variant)
                .child(group),
        )
    }

    fn render_item(
        &mut self,
        index: IndexPath,
        window: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> Option<ListItem> {
        let tokens = MaterialTokens::current(cx);
        let choice = self
            .choices
            .get(*self.groups.get(index.section)?.1.get(index.row)?)?
            .clone();
        let enabled = self.enabled && !choice.disabled;
        // A single-value picker supplies `selected`; grouped independent
        // settings instead supply each row's committed checkmark.
        let checked = self
            .selected_value
            .as_ref()
            .map_or(choice.checked, |value| value == &choice.value);
        let value = choice.value.clone();
        let on_confirm = self.on_confirm.clone();
        let tooltip_id: SharedString = format!("{}-tooltip", choice.id).into();
        Some(
            ListItem::new(choice.id)
                .role(Role::ListBoxOption)
                .aria_label(
                    choice
                        .aria_label
                        .clone()
                        .unwrap_or_else(|| choice.label.clone()),
                )
                .aria_selected(checked)
                .check_icon(gpui_kit::assets::IconName::Check)
                .confirmed(checked)
                .disabled(!enabled)
                .px(spacing::MD)
                .py(spacing::SM)
                .rounded(shape::ROW)
                .when(checked, |row| row.bg(tokens.primary_container))
                .when_some(
                    choice
                        .tooltip
                        .clone()
                        .filter(|text| !text.trim().is_empty()),
                    |row, text| {
                        row.tooltip(move |window, cx| {
                            let id = tooltip_id.clone();
                            let text = text.clone();
                            crate::overlay::tooltip_element(move |window, _| {
                                div()
                                    .id(id.clone())
                                    .test_support()
                                    .aria_label(text.clone())
                                    .max_w(window.rem_size() * 20.)
                                    .child(text.clone())
                            })
                            .build(window, cx)
                        })
                    },
                )
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    if enabled {
                        on_confirm(value.clone(), window, cx);
                    }
                })
                .child(
                    div()
                        .v_flex()
                        .w_full()
                        .min_w_0()
                        .max_w((window.rem_size() * 20.).min(window.viewport_size().width))
                        .child(
                            div()
                                .text_sm()
                                .line_height(typography::BODY_SMALL.line_height)
                                .text_color(if enabled {
                                    tokens.on_surface
                                } else {
                                    tokens.on_surface_variant
                                })
                                .truncate()
                                .child(choice.label.clone()),
                        )
                        .when_some(
                            choice
                                .detail
                                .clone()
                                .filter(|detail| !detail.trim().is_empty()),
                            |item, detail| {
                                item.child(
                                    div()
                                        .text_size(typography::LABEL_SMALL.size)
                                        .line_height(typography::LABEL_SMALL.line_height)
                                        .text_color(tokens.on_surface_variant)
                                        .truncate()
                                        .child(detail),
                                )
                            },
                        ),
                ),
        )
    }

    fn render_empty(
        &mut self,
        _: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> impl IntoElement {
        div()
            .px(spacing::MD)
            .py(spacing::SM)
            .text_sm()
            .line_height(typography::BODY_SMALL.line_height)
            .text_color(MaterialTokens::current(cx).on_surface_variant)
            .child(self.empty.clone())
    }

    fn set_selected_index(
        &mut self,
        index: Option<IndexPath>,
        _: &mut Window,
        _: &mut Context<ListState<Self>>,
    ) {
        self.selected = index;
    }

    fn cancel(&mut self, window: &mut Window, cx: &mut Context<ListState<Self>>) {
        (self.on_cancel)(window, cx);
    }

    fn confirm(&mut self, _: bool, window: &mut Window, cx: &mut Context<ListState<Self>>) {
        if !self.enabled {
            return;
        }
        let value = self
            .selected
            .and_then(|index| self.groups.get(index.section)?.1.get(index.row))
            .and_then(|index| self.choices.get(*index))
            .filter(|choice| !choice.disabled)
            .map(|choice| choice.value.clone());
        if let Some(value) = value {
            (self.on_confirm)(value, window, cx);
        }
    }
}

impl<V: Clone + PartialEq + 'static> Picker<V> {
    pub fn new(
        options: PickerOptions,
        on_confirm: PickerConfirm<V>,
        on_open: Option<PickerOpen>,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        let empty = options.empty.clone();
        let list = cx.new(|cx| {
            ListState::new(
                PickerDelegate::<V> {
                    choices: Vec::new(),
                    groups: Vec::new(),
                    query: String::new(),
                    selected: None,
                    selected_value: None,
                    enabled: true,
                    empty,
                    // Replaced after the picker entity exists so confirm and
                    // cancel can close it before the feature handles the value.
                    on_confirm: Rc::new(|_, _, _| {}),
                    on_cancel: Rc::new(|_, _| {}),
                },
                window,
                cx,
            )
            .searchable(false)
        });
        let target = list.clone();
        let search = cx.new(|cx| {
            PopupSearch::new(
                options.search_placeholder.clone(),
                move |cx| target.read(cx).focus_handle(cx),
                window,
                cx,
            )
        });
        let picker = cx.new(|cx| {
            let search_events = cx.subscribe_in(
                &search,
                window,
                |picker: &mut Self, _, event: &PopupSearchEvent, window, cx| match event {
                    PopupSearchEvent::Query(query) => {
                        picker
                            .list
                            .update(cx, |list, cx| list.set_query(query, window, cx));
                    }
                    PopupSearchEvent::Cancel => picker.apply_open(false, true, window, cx),
                },
            );
            Self {
                options,
                open: false,
                search,
                list: list.clone(),
                trigger_focus: cx.focus_handle(),
                on_open,
                _search_events: search_events,
            }
        });
        let weak = picker.downgrade();
        let owner = on_confirm;
        let close_weak = picker.downgrade();
        list.update(cx, |list, _| {
            list.delegate_mut().on_confirm = Rc::new(move |value, window, cx| {
                let _ = weak.update(cx, |picker, cx| picker.apply_open(false, true, window, cx));
                owner(value, window, cx);
            });
            list.delegate_mut().on_cancel = Rc::new(move |window, cx| {
                let _ =
                    close_weak.update(cx, |picker, cx| picker.apply_open(false, true, window, cx));
            });
        });
        picker
    }

    pub fn open(&self) -> bool {
        self.open
    }

    pub fn trigger_focus(&self) -> FocusHandle {
        self.trigger_focus.clone()
    }

    pub fn search_entity_id(&self) -> gpui_kit::EntityId {
        self.search.entity_id()
    }

    pub fn list_entity_id(&self) -> gpui_kit::EntityId {
        self.list.entity_id()
    }

    pub fn query(&self, cx: &App) -> String {
        self.search.read(cx).query(cx)
    }

    pub fn set_placeholder(&mut self, label: String, window: &mut Window, cx: &mut Context<Self>) {
        self.search
            .update(cx, |field, cx| field.set_placeholder(label, window, cx));
    }

    pub fn set_open(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.apply_open(open, true, window, cx);
    }

    /// Close without moving focus (outside click or a host surface change).
    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.apply_open(false, false, window, cx);
    }

    fn apply_open(
        &mut self,
        open: bool,
        focus_trigger: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.open == open {
            return;
        }
        self.open = open;
        let searchable = self.options.searchable;
        if open {
            self.search.update(cx, |field, cx| {
                field.set_query("", window, cx);
                if searchable {
                    field.focus(window, cx);
                }
            });
            self.list
                .update(cx, |list, cx| list.set_query("", window, cx));
            if !searchable {
                self.list.read(cx).focus_handle(cx).focus(window, cx);
            }
            if let Some(on_open) = &self.on_open {
                on_open(true, window, cx);
            }
        } else {
            // Close may originate inside the search (Escape) or the list
            // (confirm). Clear both after that update returns instead of
            // re-entering the emitting entity.
            let search = self.search.clone();
            let list = self.list.clone();
            window.defer(cx, move |window, cx| {
                search.update(cx, |field, cx| field.set_query("", window, cx));
                list.update(cx, |list, cx| list.set_query("", window, cx));
            });
            if focus_trigger {
                self.trigger_focus.focus(window, cx);
            }
            if let Some(on_open) = &self.on_open {
                on_open(false, window, cx);
            }
        }
        cx.notify();
    }

    /// Refresh the retained rows. Callers may pass the same choices every
    /// frame; the delegate only refilters when something changed.
    pub fn sync(
        &mut self,
        choices: Vec<PickerChoice<V>>,
        selected: Option<V>,
        enabled: bool,
        empty: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let delegate = self.list.read(cx).delegate();
        if delegate.choices == choices
            && delegate.selected_value == selected
            && delegate.enabled == enabled
            && delegate.empty == empty
        {
            return;
        }
        self.list.update(cx, |list, cx| {
            let delegate = list.delegate_mut();
            delegate.choices = choices;
            delegate.selected_value = selected;
            delegate.enabled = enabled;
            delegate.empty = empty;
            delegate.filter();
            list.set_selected_index(None, window, cx);
            cx.notify();
        });
    }

    /// The trigger plus its anchored searchable result surface.
    #[allow(clippy::too_many_arguments)]
    pub fn element(
        &mut self,
        tokens: &MaterialTokens,
        label: SharedString,
        detail: SharedString,
        value: impl IntoElement,
        disabled: bool,
        status: Option<PickerStatus>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let trigger = setting_trigger(
            self.options.trigger_id.clone(),
            tokens,
            cx,
            self.open,
            label.clone(),
            detail,
            disabled,
            value,
        )
        .w_full()
        .min_w_0();
        let trigger = match self.options.max_width {
            Some(width) => trigger.max_w(width),
            None => trigger,
        };
        let search = self.search.clone();
        let list = self.list.clone();
        let status_owner = status;
        let content_id = self.options.content_id.clone();
        let searchable = self.options.searchable;
        let fit_content = self.options.fit_content;
        let viewport = window.viewport_size();
        let popup_width = self.options.content_width.map_or_else(
            || (window.rem_size() * 24.).min((viewport.width - window.rem_size() * 2.).max(px(0.))),
            |width| width.to_pixels(window.rem_size()),
        );
        // A non-searchable picker has no visible search field; track the list
        // instead so opening does not focus an unmounted input.
        let detached_focus = if self.options.searchable {
            search.read(cx).focus_handle(cx)
        } else {
            self.list.read(cx).focus_handle(cx)
        };
        let popover = framed_popover(self.options.popup_id.clone(), cx)
            .p(spacing::XS)
            .anchor(gpui_kit::Anchor::BottomLeft)
            .open(self.open)
            .track_focus(&detached_focus)
            .trigger(trigger)
            .on_open_change(cx.listener(|picker, open, window, cx| {
                let focus_trigger = *open;
                picker.apply_open(*open, focus_trigger, window, cx)
            }))
            .content(move |_, window, cx| {
                let viewport = window.viewport_size();
                let mut content = div()
                    .id(content_id.clone())
                    .test_support()
                    .w(popup_width)
                    .max_h((viewport.height - px(32.)).max(px(96.)))
                    .text_sm()
                    .line_height(typography::BODY_SMALL.line_height)
                    .text_color(MaterialTokens::current(cx).on_surface_variant)
                    .v_flex();
                if searchable {
                    content = content.child(search.clone());
                }
                if let Some(status) = &status_owner {
                    content = content.child(status(window, cx));
                } else {
                    let list_height = if fit_content {
                        let delegate = list.read(cx).delegate();
                        let rows: usize = delegate.groups.iter().map(|(_, rows)| rows.len()).sum();
                        let headers = delegate
                            .groups
                            .iter()
                            .filter(|(group, _)| group.is_some())
                            .count();
                        let rem = window.rem_size();
                        ((rows as f32 * 2.25 + headers as f32 * 1.5) * rem + rem * 0.5)
                            .min(px(240.))
                    } else {
                        px(240.).min((viewport.height - px(96.)).max(px(64.)))
                    };
                    content = content.child(
                        List::new(&list)
                            .px(spacing::XS)
                            .py(spacing::XS)
                            .h(list_height)
                            .scrollbar_visible(!fit_content)
                            .into_any_element(),
                    );
                }
                content
            });
        div()
            .id(self.options.focus_id.clone())
            .role(Role::Button)
            .aria_label(label)
            .aria_expanded(self.open)
            .track_focus(&self.trigger_focus)
            .key_context("Popover")
            .on_action(cx.listener(move |picker, _: &Confirm, window, cx| {
                if disabled {
                    cx.stop_propagation();
                    return;
                }
                let open = picker.open;
                picker.set_open(!open, window, cx);
                cx.stop_propagation();
            }))
            .min_w_0()
            .child(popover)
            .into_any_element()
    }
}
