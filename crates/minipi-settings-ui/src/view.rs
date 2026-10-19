use crate::{PreferenceChange, SettingsIntent, SettingsState};
use gpui_kit::StatefulInteractiveElement;
use gpui_kit::assets::IconName;
use gpui_kit::base::input::EditorState;
use gpui_kit::component::Icon;
use gpui_kit::component::Selectable;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::WindowExt;
use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariants};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Context, InteractiveElement, IntoElement, ParentElement, Render, Styled, TestSupportExt,
    Window, div, px,
};
use gpui_kit::{Entity, Subscription};
use minipi_domain::settings::appearance::AppearancePreference;
use minipi_domain::settings::locale::{LocalePreference, SupportedLocale};
use minipi_i18n::{I18n, message::MessageId};
use minipi_ui::components::selector::Selector;
use minipi_ui::syntax::{EditorSyntax, SyntaxAppearance, SyntaxResources};
use minipi_ui::theme::{self, MaterialTokens};
mod appearance;
mod fonts;
mod locale;
#[cfg(test)]
mod ported_tests;
#[cfg(test)]
#[path = "retained_tests.rs"]
mod retained_tests;
mod syntax;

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
    sink: PreferenceSink,
}

impl SettingsView {
    pub fn new(
        sink: impl FnMut(PreferenceChange, &mut Window, &mut Context<Self>) + 'static,
    ) -> Self {
        Self {
            state: SettingsState::default(),
            page: SettingsPage::default(),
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
            minipi_ui::components::dialog::surface(dialog, cx)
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
                        .gap(px(16.))
                        .child(
                            Button::new("settings-reset")
                                .ghost()
                                .label(reset_label)
                                .on_click(move |_, window, cx| {
                                    let _ =
                                        reset.update(cx, |view, cx| view.reset_page(window, cx));
                                }),
                        )
                        .child(div().flex_1())
                        .child(
                            Button::new("settings-done")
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

    fn select(&mut self, intent: SettingsIntent, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(change) = self.state.select(intent) {
            (self.sink)(change, window, cx);
            cx.notify();
        }
    }

    /// "Reset page" clears only the current category's choices.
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
                        minipi_domain::settings::appearance::ThemePreset::default(),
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
        // Below 600 px the rail becomes a compact row above the page; the
        // dialog itself keeps shrinking with the viewport.
        let narrow = window.viewport_size().width < px(600.);
        let mut nav = div()
            .id("settings-categories")
            .test_support()
            .role(gpui_kit::Role::TabList)
            .gap(px(4.))
            .p(px(12.))
            .bg(tokens.surface_container_low)
            .when(narrow, |nav| nav.h_flex().w_full())
            .when(!narrow, |nav| nav.v_flex().w(px(176.)).flex_none())
            .on_key_down(
                cx.listener(|view, event: &gpui_kit::KeyDownEvent, window, cx| {
                    let pages = [
                        SettingsPage::Appearance,
                        SettingsPage::Syntax,
                        SettingsPage::Fonts,
                        SettingsPage::Language,
                    ];
                    let index = pages
                        .iter()
                        .position(|page| *page == view.page)
                        .unwrap_or(0);
                    let next = match event.keystroke.key.as_str() {
                        "right" | "down" => (index + 1) % 4,
                        "left" | "up" => (index + 3) % 4,
                        "home" => 0,
                        "end" => 3,
                        _ => return,
                    };
                    view.page = pages[next];
                    cx.stop_propagation();
                    window.refresh();
                    cx.notify();
                }),
            );
        for (index, (page, key, icon)) in [
            (
                SettingsPage::Appearance,
                MessageId::AppearanceHeading,
                IconName::Palette,
            ),
            (
                SettingsPage::Syntax,
                MessageId::SettingsCodeHighlighting,
                IconName::CodeXml,
            ),
            (
                SettingsPage::Fonts,
                MessageId::SettingsFonts,
                IconName::Type,
            ),
            (
                SettingsPage::Language,
                MessageId::LocaleAccessibility,
                IconName::Globe,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let label = self.i18n.tr(key, &[]);
            let selected = self.page == page;
            nav = nav.child(
                Button::new(format!("settings-page-{index}"))
                    .role(gpui_kit::Role::Tab)
                    .custom(
                        ButtonCustomVariant::new(cx)
                            .foreground(if selected {
                                tokens.on_primary_container
                            } else {
                                tokens.on_surface
                            })
                            .hover(tokens.hover)
                            .active(tokens.primary_container),
                    )
                    .accessibility_label(label.clone())
                    // Kit centers a Button's own icon/label row. The category
                    // menu starts both at the item's left padding instead, like
                    // the design's `.settings-tab`, so this row carries the
                    // content and stays full width to start at that edge in
                    // both the vertical rail and the narrow horizontal row.
                    .child(
                        div()
                            .id(format!("settings-page-{index}-content"))
                            .test_support()
                            .h_flex()
                            .w_full()
                            .min_w_0()
                            .items_center()
                            .justify_start()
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
                                    .when(selected, |label| label.font_medium())
                                    .child(label.clone()),
                            ),
                    )
                    .h(px(44.))
                    .px(px(12.))
                    .rounded(theme::shape::CONTROL)
                    .when(!narrow, |button| button.w_full())
                    .when(narrow, |button| button.flex_1().min_w_0())
                    .selected(selected)
                    .on_click(cx.listener(move |view, _, window, cx| {
                        view.page = page;
                        window.refresh();
                        cx.notify();
                    })),
            );
        }
        let mut page = div()
            .id("settings-content")
            .test_support()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .p(px(24.));
        page = page.child(match self.page {
            SettingsPage::Appearance => appearance::page(self, window, cx).into_any_element(),
            SettingsPage::Syntax => syntax::page(self, window, cx).into_any_element(),
            SettingsPage::Fonts => fonts::page(self, window, cx).into_any_element(),
            SettingsPage::Language => locale::page(self, window, cx).into_any_element(),
        });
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
            .child(page)
    }
}
