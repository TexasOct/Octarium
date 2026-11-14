//! Full-window Settings projections. Pages, native inputs and their drafts stay
//! mounted; category/filter/breakpoint changes affect visibility only.
use nsh_core::{
    element::{Composition, input},
    prelude::*,
};
use octarium_ui_theme::{
    design::{breakpoint, weight},
    style::{self, ColorRole, ModernStyled, dimension, space, typography},
};

use super::{
    copy::{Copy, MessageId as T},
    panel::SettingsPanel,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Page {
    Appearance,
    Fonts,
    Syntax,
    Language,
}
impl Page {
    const INTERFACE: [Self; 3] = [Self::Appearance, Self::Fonts, Self::Syntax];
    const PREFERENCES: [Self; 1] = [Self::Language];
    pub(super) fn caption(self) -> T {
        match self {
            Self::Appearance => T::SettingsAppearance,
            Self::Fonts => T::SettingsFonts,
            Self::Syntax => T::SettingsCodeHighlighting,
            Self::Language => T::LocaleAccessibility,
        }
    }
}
fn compact() -> bool {
    window().width.0 <= breakpoint::COMPACT
}
fn matches(copy: Copy, page: Page, query: &str) -> bool {
    matches_caption(&copy.text(page.caption()), query)
}
fn matches_caption(caption: &str, query: &str) -> bool {
    caption
        .to_lowercase()
        .contains(&query.trim().to_lowercase())
}

#[cfg(test)]
mod tests;

pub(super) fn sidebar(panel: SettingsPanel) -> impl IntoElement {
    let copy = panel.copy;
    let search = panel.search;
    let search_composing = panel.search_composing;
    let composing = panel.composing;
    let picker_open = panel.font_picker_open;
    let syntax_picker_open = panel.syntax_picker_open;
    let blocked = panel.interaction_blocked();
    let open = panel.is_open();
    view()
        .flex_col()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .h(px(dimension::PANE_HEADER))
                .flex_none()
                .pl(px(dimension::SIDEBAR_HEADING_INSET_LEFT))
                .pr(px(dimension::SIDEBAR_HEADING_INSET_RIGHT))
                .child(
                    text(move || copy.text(T::SettingsTitle))
                        .modern_type(typography::SIDEBAR_HEADING)
                        .font_weight(weight::STRONG)
                        .letter_spacing(px(typography::SIDEBAR_HEADING_TRACKING))
                        .text_color(style::color(ColorRole::Quiet)),
                ),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(dimension::SETTINGS_SEARCH_GAP))
                .mx(px(dimension::SETTINGS_SEARCH_MARGIN_X))
                .mt(px(dimension::SETTINGS_SEARCH_MARGIN_TOP))
                .mb(px(dimension::SETTINGS_SEARCH_MARGIN_BOTTOM))
                .modern_search_field()
                .focus_within(|s| s.border_color(style::color(ColorRole::Accent)))
                .child(
                    style::icon("search")
                        .w(px(dimension::ICON))
                        .h(px(dimension::ICON))
                        .text_color(style::color(ColorRole::Quiet)),
                )
                .child(
                    input()
                        .label(move || copy.text(T::SettingsSearchLabel))
                        .placeholder(move || copy.text(T::SettingsSearch))
                        .value(move || search.get())
                        .on_change(move |value: &str| search.set(value.to_owned()))
                        .on_composition_change(move |event: &Composition| {
                            search_composing.set(event.composing)
                        })
                        .disabled(move || {
                            composing.get() || picker_open.get() || syntax_picker_open.get()
                        })
                        .flex_1()
                        .min_w(px(0.0))
                        .p(px(0.0))
                        .modern_type(typography::SETTINGS_SEARCH)
                        .bg(transparent_black())
                        .border(px(0.0)),
                ),
        )
        .child(
            scroll().flex_1().min_h(px(0.0)).child(
                view()
                    .flex_col()
                    .px(px(dimension::SETTINGS_NAV_INSET_X))
                    .py(px(dimension::SETTINGS_NAV_INSET_Y))
                    .child(group(panel.clone(), &Page::INTERFACE, T::SettingsInterface))
                    .child(group(
                        panel.clone(),
                        &Page::PREFERENCES,
                        T::SettingsPreferences,
                    ))
                    .child(
                        text(move || copy.text(T::SettingsSearchEmpty))
                            .modern_type(typography::SETTINGS_NOTE)
                            .text_color(style::color(ColorRole::Muted))
                            .p(px(space::LG))
                            .style_when(
                                move || {
                                    Page::INTERFACE
                                        .into_iter()
                                        .chain(Page::PREFERENCES)
                                        .any(|page| matches(copy, page, &search.get()))
                                },
                                |s| s.hidden(),
                            ),
                    ),
            ),
        )
        .child(
            view()
                .py(px(dimension::SIDEBAR_FOOTER_INSET_Y))
                .mx(px(dimension::SIDEBAR_FOOTER_INSET_X))
                .child(
                    style::label_action("chevron-left")
                        .w_full()
                        .justify_start()
                        .modern_type(typography::SIDEBAR_FOOTER)
                        .px(px(dimension::SIDEBAR_FOOTER_BUTTON_INSET_X))
                        .py(px(dimension::SIDEBAR_FOOTER_INSET_Y))
                        .accessibility_label(move || Some(copy.text(T::SettingsReturn).into()))
                        .disabled(move || blocked.get())
                        .on_press(move || {
                            if !blocked.get() {
                                open.set(false);
                            }
                        })
                        .child(text(move || copy.text(T::SettingsReturn))),
                ),
        )
}
fn group(panel: SettingsPanel, items: &'static [Page], caption: T) -> impl IntoElement {
    let copy = panel.copy;
    let search = panel.search;
    let page = panel.page;
    let detail = panel.detail;
    let blocked = panel.interaction_blocked();
    let mut group = view()
        .flex_col()
        .style_when(
            move || !items.iter().any(|item| matches(copy, *item, &search.get())),
            |s| s.hidden(),
        )
        .child(
            text(move || copy.text(caption))
                .modern_type(typography::SETTINGS_NAV_LABEL)
                .font_weight(weight::MEDIUM)
                .text_color(style::color(ColorRole::Quiet))
                .px(px(dimension::SETTINGS_NAV_ROW_INSET_X))
                .pt(px(space::LG))
                .pb(px(space::SM)),
        );
    for &item in items {
        group = group.child(
            style::settings_nav()
                .w_full()
                .justify_start()
                .modern_type(typography::SETTINGS_NAV)
                .px(px(dimension::SETTINGS_NAV_ROW_INSET_X))
                .py(px(dimension::SETTINGS_NAV_ROW_INSET_Y))
                .mb(px(dimension::SETTINGS_NAV_ROW_GAP))
                .selected(move || page.get() == item)
                .style_when(move || !matches(copy, item, &search.get()), |s| s.hidden())
                .disabled(move || blocked.get())
                .accessibility_label(move || Some(copy.text(item.caption()).into()))
                .on_press(move || {
                    if !blocked.get() {
                        page.set(item);
                        detail.set(true);
                    }
                })
                .child(text(move || copy.text(item.caption()))),
        );
    }
    group
}

pub(super) fn page(panel: SettingsPanel) -> impl IntoElement {
    let page = panel.page;
    let feedback = panel.feedback;
    let copy = panel.copy;
    let reset = panel.clone();
    let save = panel.clone();
    let blocked = panel.interaction_blocked();
    scroll()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .modern_card()
        .style_when(compact, |s| s.border(px(0.0)).rounded(px(0.0)))
        .child(
            view()
                .flex_col()
                .w_full()
                .max_w(px(dimension::SETTINGS_READING))
                .mx(auto())
                .px(px(dimension::SETTINGS_INSET_X))
                .py(px(dimension::SETTINGS_INSET_Y))
                .style_when(
                    || window().width.0 <= breakpoint::DENSE,
                    |s| {
                        s.px(px(dimension::SETTINGS_INSET_DENSE_X))
                            .py(px(dimension::SETTINGS_INSET_DENSE_Y))
                    },
                )
                .style_when(compact, |s| {
                    s.px(px(dimension::SETTINGS_INSET_COMPACT_X))
                        .py(px(dimension::SETTINGS_INSET_COMPACT_Y))
                })
                .child(
                    text(move || feedback.get().surface.unwrap_or_default())
                        .modern_type(typography::SETTINGS_NOTE)
                        .text_color(style::color(ColorRole::Danger)),
                )
                .child(
                    view()
                        .flex_col()
                        .style_when(move || page.get() != Page::Appearance, |s| s.hidden())
                        .child(panel.appearance())
                        .child(
                            view()
                                .flex_col()
                                .mt(px(dimension::SETTINGS_GROUP_GAP))
                                .child(
                                    text(move || copy.text(T::SettingsThemeColors))
                                        .modern_type(typography::SETTINGS_TITLE)
                                        .font_weight(weight::EMPHASIS)
                                        .mb(px(dimension::SETTINGS_SECTION_GAP)),
                                )
                                .child(super::preset::category(panel.clone())),
                        ),
                )
                .child(
                    view()
                        .flex_col()
                        .style_when(move || page.get() != Page::Fonts, |s| s.hidden())
                        .child(super::fonts::category(panel.clone())),
                )
                .child(
                    view()
                        .flex_col()
                        .style_when(move || page.get() != Page::Syntax, |s| s.hidden())
                        .child(super::syntax::category(panel.clone())),
                )
                .child(
                    view()
                        .flex_col()
                        .style_when(move || page.get() != Page::Language, |s| s.hidden())
                        .child(super::locale::category(panel)),
                )
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap(px(space::SM))
                        .mt(px(dimension::SETTINGS_GROUP_GAP))
                        .pt(px(dimension::SETTINGS_RESET_INSET_TOP))
                        .child(
                            text(move || copy.text(T::SettingsImmediate))
                                .modern_type(typography::SETTINGS_NOTE)
                                .text_color(style::color(ColorRole::Muted))
                                .flex_1()
                                .min_w(px(dimension::CONTROL_HEIGHT * 3.0)),
                        )
                        .child(
                            style::label_action("undo-2")
                                .accessibility_label(move || {
                                    Some(copy.text(T::SettingsReset).into())
                                })
                                .disabled(move || blocked.get())
                                .on_press(move || {
                                    if !blocked.get() {
                                        reset.reset_page();
                                    }
                                })
                                .child(text(move || copy.text(T::SettingsReset))),
                        )
                        .child(
                            style::label_action("check")
                                .accessibility_label(move || {
                                    Some(copy.text(T::SettingsSave).into())
                                })
                                .disabled(move || blocked.get() || !feedback.get().can_save())
                                .on_press(move || save.save())
                                .child(text(move || copy.text(T::SettingsSave))),
                        ),
                ),
        )
}
