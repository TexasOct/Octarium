//! Search advertised Model choices without replacing Menu's focus or scroll owner.
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

use nsh_core::{
    element::{Composition, input},
    prelude::*,
};
use octarium_api::snapshots::SettingChoice;
use octarium_i18n::message::MessageId;
use octarium_ui_theme::style::{self, ColorRole, ModernStyled, dimension, typography};

use super::super::{Translations, tr};

type Row = (ElementRef, Rc<dyn Fn() -> bool>);

#[derive(Clone)]
pub(super) struct ModelSearch {
    query: Signal<String>,
    focused: Signal<bool>,
    composing: Signal<bool>,
    rows: Rc<RefCell<BTreeMap<usize, Row>>>,
}

impl ModelSearch {
    pub(super) fn new() -> Self {
        let search = Self {
            query: signal(String::new()),
            focused: signal(false),
            composing: signal(false),
            rows: Rc::new(RefCell::new(BTreeMap::new())),
        };
        let focused = search.focused;
        let composing = search.composing;
        let rows = search.rows.clone();
        effect(move || {
            if !focused.get() || composing.get() {
                return;
            }
            let down = rows.clone();
            on_key_with(
                "down",
                KeyOptions {
                    when: nsh_core::keymap::When::Always,
                    ..Default::default()
                },
                move |_| {
                    let target = down
                        .borrow()
                        .values()
                        .find(|(_, allowed)| allowed())
                        .map(|(element, _)| *element);
                    if let Some(element) = target {
                        element.focus();
                    }
                },
            );
            let up = rows.clone();
            on_key_with(
                "up",
                KeyOptions {
                    when: nsh_core::keymap::When::Always,
                    ..Default::default()
                },
                move |_| {
                    let target = up
                        .borrow()
                        .values()
                        .rev()
                        .find(|(_, allowed)| allowed())
                        .map(|(element, _)| *element);
                    if let Some(element) = target {
                        element.focus();
                    }
                },
            );
        });
        search
    }

    pub(super) fn matches(&self, choice: &SettingChoice) -> bool {
        let query = self.query.get().trim().to_lowercase();
        query.is_empty()
            || [&choice.id, &choice.label]
                .into_iter()
                .any(|value| value.to_lowercase().contains(&query))
            || choice
                .group
                .as_ref()
                .is_some_and(|value| value.to_lowercase().contains(&query))
    }

    pub(super) fn register(
        &self,
        order: usize,
        element: ElementRef,
        allowed: impl Fn() -> bool + 'static,
    ) {
        self.rows
            .borrow_mut()
            .insert(order, (element, Rc::new(allowed)));
        let rows = self.rows.clone();
        cleanup(move || {
            let mut rows = rows.borrow_mut();
            if rows
                .get(&order)
                .is_some_and(|(current, _)| *current == element)
            {
                rows.remove(&order);
            }
        });
    }

    pub(super) fn input(&self, copy: Translations) -> impl IntoElement {
        let query = self.query;
        let focused = self.focused;
        let composing = self.composing;
        view()
            .flex_row()
            .items_center()
            .gap(px(dimension::PICKER_SEARCH_GAP))
            .mx(px(dimension::PICKER_SEARCH_MARGIN_X))
            .mt(px(dimension::PICKER_SEARCH_MARGIN_TOP))
            .mb(px(dimension::PICKER_SEARCH_MARGIN_BOTTOM))
            .px(px(dimension::PICKER_SEARCH_INSET_X))
            .py(px(dimension::PICKER_SEARCH_INSET_Y))
            .rounded(px(style::shape::PICKER_SEARCH))
            .bg(style::color(ColorRole::Inset))
            .border(px(dimension::BORDER))
            .border_color(AdaptiveColor::TRANSPARENT)
            .style_when(
                move || focused.get(),
                |style| style.border_color(style::color(ColorRole::InputBorder)),
            )
            .child(
                style::icon("search")
                    .w(px(dimension::PICKER_SEARCH_ICON))
                    .h(px(dimension::PICKER_SEARCH_ICON))
                    .text_color(style::color(ColorRole::Quiet)),
            )
            .child(
                input()
                    .label(move || tr(copy, MessageId::SessionModelSearch, &[]))
                    .placeholder(move || tr(copy, MessageId::SessionModelSearch, &[]))
                    .value(move || query.get())
                    // Native committed changes precede Composition(false); keep them.
                    .on_change(move |value: &str| query.set(value.to_owned()))
                    .on_composition_change(move |event: &Composition| {
                        composing.set(event.composing)
                    })
                    .on_focus(move || focused.set(true))
                    .on_blur(move || focused.set(false))
                    .flex_1()
                    .min_w(px(0.0))
                    .bg(AdaptiveColor::TRANSPARENT)
                    .modern_type(typography::PICKER_SEARCH)
                    .text_color(style::color(ColorRole::Text)),
            )
    }

    pub(super) fn footer(copy: Translations) -> impl IntoElement {
        text(move || tr(copy, MessageId::SessionModelKeys, &[]))
            .modern_type(typography::PICKER_HINT)
            .text_color(style::color(ColorRole::Quiet))
            .mt(px(dimension::PICKER_HINT_MARGIN_TOP))
            .px(px(dimension::PICKER_HINT_INSET_X))
            .pt(px(dimension::PICKER_HINT_INSET_TOP))
            .pb(px(dimension::PICKER_HINT_INSET_BOTTOM))
            .border_t(px(dimension::BORDER))
            .border_color(style::color(ColorRole::SoftBorder))
    }
}
