use gpui_kit::{
    AppContext as _, BoxShadow, Context, Entity, Focusable as _, InteractiveElement, IntoElement,
    ParentElement, Render, StatefulInteractiveElement, Styled, Subscription, TestSupportExt,
    Window,
    assets::IconName,
    base::input::EditorState,
    component::{
        Icon, Sizable as _, StyledExt as _, WindowExt,
        button::ButtonVariants,
        input::{InputEvent, InputState},
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use octarium_component::selector::Selector;
use octarium_domain::settings::{
    appearance::AppearancePreference,
    locale::{LocalePreference, SupportedLocale},
};
use octarium_i18n::{I18n, message::MessageId};
use octarium_ui_syntax::{EditorSyntax, SyntaxAppearance, SyntaxResources};
use octarium_ui_theme::{self as theme, MaterialTokens};

use crate::{PreferenceChange, SettingsIntent, SettingsState};
mod appearance;
mod fonts;
mod locale;
mod syntax;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SettingsPage {
    #[default]
    Appearance,
    Syntax,
    Fonts,
    Language,
}

/// Retained leaf entity; the application consumes typed changes from its sink.
type PreferenceSink = Box<dyn FnMut(PreferenceChange, &mut Window, &mut Context<SettingsView>)>;

pub struct SettingsView {
    state: SettingsState,
    page: SettingsPage,
    content_scroll: gpui_kit::ScrollHandle,
    fonts: [Selector<Option<String>>; 4],
    locale_selector: Selector<LocalePreference>,
    names: Option<Vec<String>>,
    i18n: I18n,
    open: bool,
    prior_focus: Option<gpui_kit::FocusHandle>,
    resources: Option<Entity<SyntaxResources>>,
    resource_observer: Option<Subscription>,
    syntax_selectors: [Selector<Option<String>>; 2],
    preview: Option<(Entity<EditorState>, EditorSyntax)>,
    preview_key: Option<(SyntaxAppearance, u64, u64)>,
    preview_observer: Option<Subscription>,
    navigation_focus: Option<[gpui_kit::FocusHandle; 6]>,
    expanded: [bool; 2],
    search: Option<Entity<InputState>>,
    search_observer: Option<Subscription>,
    sink: PreferenceSink,
}

impl SettingsView {
    pub fn new(
        sink: impl FnMut(PreferenceChange, &mut Window, &mut Context<Self>) + 'static,
    ) -> Self {
        Self {
            state: SettingsState::default(),
            page: SettingsPage::default(),
            content_scroll: gpui_kit::ScrollHandle::new(),
            fonts: Default::default(),
            locale_selector: Default::default(),
            names: None,
            i18n: I18n::new(SupportedLocale::EnUs),
            open: false,
            prior_focus: None,
            resources: None,
            resource_observer: None,
            syntax_selectors: Default::default(),
            preview: None,
            preview_key: None,
            preview_observer: None,
            navigation_focus: None,
            expanded: [true; 2],
            search: None,
            search_observer: None,
            sink: Box::new(sink),
        }
    }

    pub fn set_resources(&mut self, resources: Entity<SyntaxResources>, cx: &mut Context<Self>) {
        if self
            .resources
            .as_ref()
            .is_some_and(|current| current.entity_id() == resources.entity_id())
        {
            return;
        }
        if let Some((_, binding)) = self.preview.take() {
            binding.close();
        }
        self.preview_key = None;
        self.preview_observer = None;
        self.resource_observer = Some(cx.observe(&resources, |_, _, cx| cx.notify()));
        self.resources = Some(resources);
        cx.notify();
    }

    pub fn adopt_preferences(
        &mut self,
        preferences: crate::SettingsPreferences,
        cx: &mut Context<Self>,
    ) {
        self.state.adopt(preferences);
        cx.notify();
    }

    pub fn preferences(&self) -> &crate::SettingsPreferences {
        self.state.preferences()
    }

    /// App owns close admission; retain pending choices while mutations are frozen.
    pub fn set_closing(&mut self, closing: bool, cx: &mut Context<Self>) {
        self.state.set_closing(closing);
        cx.notify();
    }

    pub fn save_failed(&mut self, error: String, cx: &mut Context<Self>) {
        self.state.save_failed(error);
        cx.notify();
    }

    pub fn set_locale(&mut self, locale: SupportedLocale, cx: &mut Context<Self>) {
        self.i18n.set_locale(locale);
        cx.notify();
    }

    pub fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.open || window.has_active_dialog(cx) {
            return;
        }
        self.open = true;
        // Each host-opened session starts at the first category; the previous
        // session's page does not leak into the next one.
        self.page = SettingsPage::default();
        self.content_scroll = gpui_kit::ScrollHandle::new();
        self.expanded = [true; 2];
        self.search = None;
        self.search_observer = None;
        self.prior_focus = window.focused(cx);
        let entity = cx.entity();
        let weak = cx.weak_entity();
        window.open_dialog(cx, move |dialog, _, cx| {
            let content_owner = entity.clone();
            let title = entity.update(cx, |view, _| view.i18n.tr(MessageId::SettingsTitle, &[]));
            let reset_label =
                entity.update(cx, |view, _| view.i18n.tr(MessageId::SettingsReset, &[]));
            let done_label =
                entity.update(cx, |view, _| view.i18n.tr(MessageId::SettingsDone, &[]));
            let close = weak.clone();
            let reset = weak.clone();
            let done = weak.clone();
            octarium_component::dialog::surface(dialog, cx)
                .title(title)
                .w(theme::sizing::SETTINGS_WIDTH)
                .h(theme::sizing::SETTINGS_HEIGHT)
                .overlay_closable(true)
                .content(move |content, _, _| {
                    content
                        .p_0()
                        .min_h_0()
                        .h_0()
                        .overflow_hidden()
                        .child(content_owner.clone())
                })
                // Reset and Done live in the dialog footer, so they keep their
                // place while the category page scrolls.
                .footer(
                    div()
                        .id("settings-footer")
                        .test_support()
                        .h_flex()
                        .items_center()
                        .gap(theme::spacing::LG)
                        .pt_3()
                        .border_t_1()
                        .border_color(MaterialTokens::current(cx).outline_variant)
                        .child(
                            octarium_component::controls::button("settings-reset")
                                .ghost()
                                .label(reset_label)
                                .on_click(move |_, window, cx| {
                                    let _ =
                                        reset.update(cx, |view, cx| view.reset_page(window, cx));
                                }),
                        )
                        .child(div().flex_1())
                        .child(
                            octarium_component::controls::button("settings-done")
                                .primary()
                                .label(done_label)
                                .on_click(move |_, window, cx| {
                                    let _ = done.update(cx, |view, cx| view.finish(window, cx));
                                    window.close_dialog(cx);
                                }),
                        ),
                )
                .on_close(move |_, window, cx| {
                    let _ = close.update(cx, |view, cx| view.finish(window, cx));
                })
        });
    }

    /// Appearance labels select a reset scope and jump within the shared list.
    fn navigate(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.page = match index {
            0 | 2 => SettingsPage::Appearance,
            1 | 5 => SettingsPage::Language,
            3 => SettingsPage::Syntax,
            4 => SettingsPage::Fonts,
            _ => return,
        };
        self.expanded[usize::from(self.page == SettingsPage::Language)] = true;
        match self.page {
            SettingsPage::Appearance | SettingsPage::Language => {
                self.content_scroll.set_offset(Default::default());
            }
            SettingsPage::Syntax => self.content_scroll.scroll_to_top_of_item(1),
            SettingsPage::Fonts => self.content_scroll.scroll_to_top_of_item(2),
        }
        if let Some(focus) = &self.navigation_focus {
            focus[index].focus(window, cx);
        }
        window.refresh();
        cx.notify();
    }

    fn matches_search(&mut self, page: SettingsPage, query: &str) -> bool {
        let keys: &[MessageId] = match page {
            SettingsPage::Appearance => &[
                MessageId::SettingsThemeColors,
                MessageId::SettingsAppearanceHint,
                MessageId::AppearanceHeading,
                MessageId::AppearanceColorHeading,
                MessageId::AppearanceLight,
                MessageId::AppearanceDark,
                MessageId::AppearanceSystem,
                MessageId::ThemePresetTeal,
                MessageId::ThemePresetCyan,
                MessageId::ThemePresetBlue,
                MessageId::ThemePresetIndigo,
                MessageId::ThemePresetViolet,
                MessageId::ThemePresetRose,
                MessageId::ThemePresetAmber,
                MessageId::ThemePresetGreen,
            ],
            SettingsPage::Syntax => &[
                MessageId::SettingsCodeHighlighting,
                MessageId::SettingsSyntaxHint,
                MessageId::SyntaxLightTheme,
                MessageId::SyntaxDarkTheme,
                MessageId::SettingsSyntaxResources,
                MessageId::SettingsSyntaxImport,
                MessageId::SettingsSyntaxReload,
            ],
            SettingsPage::Fonts => &[
                MessageId::SettingsFonts,
                MessageId::SettingsFontsHint,
                MessageId::SettingsFontUnified,
                MessageId::SettingsFontUi,
                MessageId::SettingsFontTerminal,
                MessageId::SettingsFontFile,
                MessageId::SettingsFontSystem,
                MessageId::SettingsFontInherit,
            ],
            SettingsPage::Language => &[
                MessageId::LocaleAccessibility,
                MessageId::SettingsLanguageHint,
                MessageId::LocaleSystemDefault,
                MessageId::LocaleEnglish,
                MessageId::LocaleChinese,
            ],
        };
        query.is_empty()
            || keys
                .iter()
                .any(|key| self.i18n.tr(*key, &[]).to_lowercase().contains(query))
    }

    fn select(&mut self, intent: SettingsIntent, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(change) = self.state.select(intent) {
            (self.sink)(change, window, cx);
            cx.notify();
        }
    }

    /// "Reset page" clears only the current leaf's choices.
    fn reset_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.page {
            SettingsPage::Appearance => {
                self.select(
                    SettingsIntent::Appearance(AppearancePreference::System),
                    window,
                    cx,
                );
                self.select(
                    SettingsIntent::ThemePreset(
                        octarium_domain::settings::appearance::ThemePreset::default(),
                    ),
                    window,
                    cx,
                );
            }
            SettingsPage::Fonts => self.select(SettingsIntent::ResetFonts, window, cx),
            SettingsPage::Language => {
                self.select(SettingsIntent::Locale(LocalePreference::System), window, cx)
            }
            SettingsPage::Syntax => {
                self.select(
                    SettingsIntent::SyntaxTheme {
                        dark: false,
                        id: None,
                    },
                    window,
                    cx,
                );
                self.select(
                    SettingsIntent::SyntaxTheme {
                        dark: true,
                        id: None,
                    },
                    window,
                    cx,
                );
            }
        }
    }

    /// Done and dismissal both end the session: the retained page, popup identity
    /// and syntax preview are dropped and focus returns to the control that
    /// opened the dialog. Callers close the dialog itself.
    fn finish(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open = false;
        self.reset_controls();
        if let Some(focus) = self.prior_focus.take() {
            focus.focus(window, cx);
        }
        cx.notify();
    }

    /// Closing drops popup/selector identity and the retained syntax preview.
    fn reset_controls(&mut self) {
        self.fonts = Default::default();
        locale::reset(self);
        self.syntax_selectors = Default::default();
        if let Some((_, binding)) = self.preview.take() {
            binding.close();
        }
        self.preview_key = None;
        self.preview_observer = None;
    }
}

#[cfg(test)]
impl SettingsView {
    /// The resolved language this view paints; the host supplies it through `set_locale`.
    pub fn resolved_locale(&self) -> SupportedLocale {
        self.i18n.locale()
    }
}

impl Drop for SettingsView {
    fn drop(&mut self) {
        self.reset_controls();
    }
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = MaterialTokens::current(cx);
        // Below 600 px the rail stacks above the page; the
        // dialog itself keeps shrinking with the viewport.
        let narrow = window.viewport_size().width < px(600.);
        // Explicit focus handles carry their own tab-stop metadata. Each level
        // exposes only its selected tab to Tab; arrows move selection and focus.
        let focus = self
            .navigation_focus
            .get_or_insert_with(|| std::array::from_fn(|_| cx.focus_handle()))
            .clone();
        let search_label = self.i18n.tr(MessageId::SettingsSearch, &[]);
        if self.search.is_none() {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder(search_label.clone()));
            self.search_observer = Some(cx.subscribe(&input, |view, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    view.expanded = [true; 2];
                    cx.notify();
                }
            }));
            self.search = Some(input);
        }
        let search = self.search.as_ref().unwrap().clone();
        search.update(cx, |input, cx| {
            input.set_placeholder(search_label.clone(), window, cx)
        });
        let query = search.read(cx).value().trim().to_lowercase();
        let search_focused = search.read(cx).focus_handle(cx).is_focused(window);
        let mut nav = div()
            .id("settings-categories")
            .test_support()
            .v_flex()
            .gap(theme::spacing::XS)
            .p(if narrow {
                theme::spacing::XS
            } else {
                theme::spacing::MD
            })
            .bg(tokens.surface_container_low)
            .border_color(tokens.outline_variant)
            .flex_none()
            .when(narrow, |nav| {
                nav.w_full()
                    .border_b_1()
                    .max_h(px(if window.viewport_size().height < px(400.) {
                        80.
                    } else {
                        140.
                    }))
                    .overflow_y_scroll()
            })
            .when(!narrow, |nav| {
                nav.w(px(210.)).h_full().border_r_1().overflow_y_scroll()
            })
            .child(
                div()
                    .id("settings-search")
                    .test_support()
                    .aria_label(search_label)
                    .w_full()
                    .min_w_0()
                    .mb(px(if narrow { 0. } else { 8. }))
                    .rounded(theme::shape::INPUT)
                    .bg(tokens.surface_container)
                    .hover(|field| field.bg(tokens.hover))
                    .child(
                        Styled::h(
                            octarium_component::input::input(&search)
                                .small()
                                .appearance(false),
                            px(if narrow { 32. } else { 36. }),
                        )
                        .px(px(10.))
                        .rounded(theme::shape::INPUT)
                        .border_1()
                        .border_color(if search_focused {
                            tokens.primary
                        } else {
                            tokens.outline_variant.alpha(0.)
                        })
                        .text_color(tokens.on_surface)
                        .prefix(
                            Icon::new(IconName::Search)
                                .size(px(13.))
                                .text_color(tokens.on_surface_variant),
                        )
                        .cleanable(true),
                    ),
            );
        let mut groups = div()
            .w_full()
            .min_w_0()
            .gap(px(4.))
            .when(narrow, |groups| groups.h_flex().items_start())
            .when(!narrow, |groups| groups.v_flex());
        let mut any_matches = false;
        for (index, key, icon) in [
            (0, MessageId::SettingsAppearance, IconName::Palette),
            (1, MessageId::LocaleAccessibility, IconName::Globe),
        ] {
            let category_index = index;
            let leaves: &[SettingsPage] = if index == 0 {
                &[
                    SettingsPage::Appearance,
                    SettingsPage::Syntax,
                    SettingsPage::Fonts,
                ]
            } else {
                &[SettingsPage::Language]
            };
            if !leaves.iter().any(|leaf| self.matches_search(*leaf, &query)) {
                continue;
            }
            any_matches = true;
            let label = self.i18n.tr(key, &[]);
            let selected = (self.page == SettingsPage::Language) == (index == 1);
            let category = div()
                .id(format!("settings-page-{index}"))
                .test_support()
                .role(gpui_kit::Role::Tab)
                .aria_label(label.clone())
                .aria_selected(selected)
                .track_focus(&focus[index].clone().tab_index(0).tab_stop(selected))
                .tab_index(0)
                .tab_stop(selected)
                .h_flex()
                .items_center()
                .h(px(if narrow { 28. } else { 44. }))
                .px(px(12.))
                .rounded(theme::shape::CONTROL)
                .text_color(tokens.on_surface)
                .hover(|tab| tab.bg(tokens.hover))
                .when(
                    focus[index].is_focused(window) && window.last_input_was_keyboard(),
                    |tab| {
                        tab.shadow(vec![
                            BoxShadow::new(px(0.), px(0.), tokens.primary)
                                .spread_radius(px(1.))
                                .inset(),
                        ])
                    },
                )
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .id(format!("settings-page-{index}-content"))
                        .test_support()
                        .h_flex()
                        .w_full()
                        .min_w_0()
                        .items_center()
                        .gap(px(12.))
                        .child(Icon::new(icon).size(px(18.)))
                        .child(
                            div()
                                .id(format!("settings-page-{index}-label"))
                                .test_support()
                                .min_w_0()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_size(px(13.))
                                .font_medium()
                                .child(label),
                        ),
                )
                .on_click(cx.listener(move |view, _, window, cx| {
                    view.navigate(index, window, cx);
                }))
                .on_key_down(cx.listener(
                    move |view, event: &gpui_kit::KeyDownEvent, window, cx| {
                        let next = match event.keystroke.key.as_str() {
                            "right" | "down" | "left" | "up" => 1 - index,
                            "home" => 0,
                            "end" => 1,
                            "enter" | "space" => index,
                            _ => return,
                        };
                        view.navigate(next, window, cx);
                        cx.stop_propagation();
                    },
                ));
            let expanded = self.expanded[index];
            let toggle_label = self.i18n.tr(
                if expanded {
                    MessageId::SettingsCollapse
                } else {
                    MessageId::SettingsExpand
                },
                &[],
            );
            let mut group = div()
                .v_flex()
                .min_w_0()
                .when(narrow, |group| group.flex_1())
                .child(
                    div().h_flex().items_center().child(category).child(
                        octarium_component::controls::button(format!("settings-toggle-{index}"))
                            .ghost()
                            .icon(if expanded {
                                IconName::ChevronDown
                            } else {
                                IconName::ChevronRight
                            })
                            .accessibility_label(toggle_label)
                            .on_click(cx.listener(move |view, _, _, cx| {
                                view.expanded[index] = !view.expanded[index];
                                cx.notify();
                            })),
                    ),
                );
            if !expanded {
                groups = groups.child(group);
                continue;
            }
            let mut sections = div()
                .id(if index == 0 {
                    "settings-appearance-children"
                } else {
                    "settings-language-children"
                })
                .test_support()
                .role(gpui_kit::Role::TabList)
                .v_flex()
                .w_full()
                .min_w_0()
                .gap(px(2.));
            for (index, key, leaf) in [
                (2, MessageId::SettingsThemeColors, SettingsPage::Appearance),
                (3, MessageId::SettingsCodeHighlighting, SettingsPage::Syntax),
                (4, MessageId::SettingsFonts, SettingsPage::Fonts),
                (5, MessageId::LocaleAccessibility, SettingsPage::Language),
            ] {
                if (index == 5) != (category_index == 1) || !self.matches_search(leaf, &query) {
                    continue;
                }
                let selected = self.page == leaf;
                let label = self.i18n.tr(key, &[]);
                sections =
                    sections.child(
                        div()
                            .id(if index == 5 {
                                "settings-language-leaf".to_owned()
                            } else {
                                format!("settings-section-{}", index - 2)
                            })
                            .test_support()
                            .role(gpui_kit::Role::Tab)
                            .aria_label(label.clone())
                            .aria_selected(selected)
                            .track_focus(&focus[index].clone().tab_index(0).tab_stop(selected))
                            .tab_index(0)
                            .tab_stop(selected)
                            .w_full()
                            .min_w_0()
                            .pl(px(30.))
                            .pr(px(8.))
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .py(px(if narrow { 2. } else { 6. }))
                            .rounded(theme::shape::CONTROL)
                            .text_size(px(if narrow { 12. } else { 13. }))
                            .when(narrow, |tab| tab.line_height(px(14.)))
                            .text_color(tokens.on_surface_variant)
                            .hover(|tab| tab.bg(tokens.hover))
                            .when(
                                focus[index].is_focused(window) && window.last_input_was_keyboard(),
                                |tab| {
                                    tab.shadow(vec![
                                        BoxShadow::new(px(0.), px(0.), tokens.primary)
                                            .spread_radius(px(1.))
                                            .inset(),
                                    ])
                                },
                            )
                            .child(label)
                            .on_click(cx.listener(move |view, _, window, cx| {
                                view.navigate(index, window, cx)
                            }))
                            .on_key_down(cx.listener(
                                move |view, event: &gpui_kit::KeyDownEvent, window, cx| {
                                    let query = view
                                        .search
                                        .as_ref()
                                        .map(|search| search.read(cx).value().trim().to_lowercase())
                                        .unwrap_or_default();
                                    let visible: Vec<usize> = [
                                        (2, SettingsPage::Appearance),
                                        (3, SettingsPage::Syntax),
                                        (4, SettingsPage::Fonts),
                                        (5, SettingsPage::Language),
                                    ]
                                    .into_iter()
                                    .filter(|(candidate, leaf)| {
                                        (*candidate == 5) == (index == 5)
                                            && view.matches_search(*leaf, &query)
                                    })
                                    .map(|(candidate, _)| candidate)
                                    .collect();
                                    let Some(position) =
                                        visible.iter().position(|candidate| *candidate == index)
                                    else {
                                        return;
                                    };
                                    let next = match event.keystroke.key.as_str() {
                                        "right" | "down" => visible[(position + 1) % visible.len()],
                                        "left" | "up" => {
                                            visible[(position + visible.len() - 1) % visible.len()]
                                        }
                                        "home" => visible[0],
                                        "end" => *visible.last().unwrap(),
                                        "enter" | "space" => index,
                                        _ => return,
                                    };
                                    view.navigate(next, window, cx);
                                    cx.stop_propagation();
                                },
                            )),
                    );
            }
            group = group.child(sections);
            groups = groups.child(group);
        }
        nav = nav.child(groups);
        if !any_matches {
            let empty = self.i18n.tr(MessageId::SettingsSearchEmpty, &[]);
            nav = nav.child(
                div()
                    .id("settings-search-empty")
                    .test_support()
                    .aria_label(empty.clone())
                    .p(theme::spacing::SM)
                    .text_color(tokens.on_surface_variant)
                    .child(empty),
            );
        }
        let mut page = div()
            .id("settings-content")
            .test_support()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .v_flex()
            .bg(tokens.surface)
            .overflow_y_scroll()
            .track_scroll(&self.content_scroll)
            .p(px(if narrow { 12. } else { 24. }));
        let category_title = self.i18n.tr(
            if self.page == SettingsPage::Language {
                MessageId::LocaleAccessibility
            } else {
                MessageId::SettingsAppearance
            },
            &[],
        );
        let mut category_heading = Some(
            div()
                .id("settings-category-title")
                .test_support()
                .role(gpui_kit::Role::Heading)
                .aria_label(category_title.clone())
                .text_size(theme::typography::TITLE_MEDIUM.size)
                .font_semibold()
                .pb(theme::spacing::MD)
                .mb(theme::spacing::MD)
                .border_b_1()
                .border_color(tokens.outline_variant)
                .child(category_title),
        );
        if self.page == SettingsPage::Language {
            page = page.children(category_heading.take());
            page = page.child(locale::page(self, window, cx));
        } else {
            // Direct scroll children are stable anchors. Every appearance leaf
            // stays mounted, including its retained selectors and code preview.
            for (index, title_key) in [
                MessageId::SettingsThemeColors,
                MessageId::SettingsCodeHighlighting,
                MessageId::SettingsFonts,
            ]
            .into_iter()
            .enumerate()
            {
                let title = self.i18n.tr(title_key, &[]);
                let mut section = div()
                    .id(format!("settings-anchor-{index}"))
                    .test_support()
                    .v_flex()
                    .flex_none()
                    .w_full()
                    .min_w_0()
                    .when(index < 2, |section| {
                        section
                            .mb(theme::spacing::XL)
                            .pb(theme::spacing::XL)
                            .border_b_1()
                            .border_color(tokens.outline_variant)
                    })
                    .when(index == 2, |section| {
                        // Leave room for the last heading to reach the top too;
                        // otherwise the scroll limit exposes the preceding leaf.
                        section.min_h(gpui_kit::relative(1.))
                    });
                if index == 0 {
                    section = section.children(category_heading.take());
                }
                if index != 1 {
                    section = section.child(
                        div()
                            .id(if index == 0 {
                                "settings-leaf-title"
                            } else {
                                "settings-fonts-title"
                            })
                            .test_support()
                            .role(gpui_kit::Role::Heading)
                            .aria_label(title.clone())
                            .text_size(theme::typography::TITLE_MEDIUM.size)
                            .font_semibold()
                            .mb(theme::spacing::SM)
                            .child(title),
                    );
                }
                section = section.child(match index {
                    0 => appearance::page(self, window, cx).into_any_element(),
                    1 => syntax::page(self, window, cx).into_any_element(),
                    _ => fonts::page(self, window, cx).into_any_element(),
                });
                page = page.child(section);
            }
        }
        if let Some(error) = &self.state.error {
            page = page.child(error.clone());
        }
        div()
            .id("settings-dialog-body")
            .test_support()
            .w_full()
            .flex_1()
            .min_h_0()
            .h_full()
            .when(narrow, |body| body.v_flex())
            // A stock row centers its children, which would let the scrolling
            // page take its content height instead of the dialog body.
            .when(!narrow, |body| body.h_flex().items_stretch())
            .child(nav)
            .child(div().v_flex().flex_1().min_w_0().min_h_0().child(page))
    }
}
