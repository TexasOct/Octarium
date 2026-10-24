//! Theme-owned search chrome backed by the retained editor's native matcher.
use gpui_kit::base::input::{
    EditorState, Enter, Escape, IndentInline, InputEvent, InputState, OutdentInline,
};
use gpui_kit::component::{
    Selectable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    input::Input,
};
use gpui_kit::{
    AppContext as _, Context, Entity, Focusable as _, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Subscription,
    TestSupportExt as _, Window, div, px,
};
use minipi_domain::settings::locale::SupportedLocale;
use minipi_i18n::{I18n, message::MessageId};
use minipi_ui_theme::{self as theme, MaterialTokens};

#[derive(Clone)]
pub struct FilesSearchCopy {
    find: String,
    replace: String,
    replace_all: String,
    match_case: String,
    prev: String,
    next: String,
    close: String,
    hint: String,
}
impl FilesSearchCopy {
    pub fn localized(locale: SupportedLocale) -> Self {
        let mut i18n = I18n::new(locale);
        Self {
            find: i18n.tr(MessageId::FileSearchFind, &[]),
            replace: i18n.tr(MessageId::FileSearchReplace, &[]),
            replace_all: i18n.tr(MessageId::FileSearchReplaceAll, &[]),
            match_case: i18n.tr(MessageId::FileSearchMatchCase, &[]),
            prev: i18n.tr(MessageId::FileSearchPrev, &[]),
            next: i18n.tr(MessageId::FileSearchNext, &[]),
            close: i18n.tr(MessageId::FileSearchClose, &[]),
            hint: i18n.tr(MessageId::FileSearchHint, &[]),
        }
    }
}
impl Default for FilesSearchCopy {
    fn default() -> Self {
        Self::localized(SupportedLocale::EnUs)
    }
}

pub(super) struct SearchBar {
    editor: Entity<EditorState>,
    query: Entity<InputState>,
    replacement: Entity<InputState>,
    open: bool,
    replace: bool,
    case_insensitive: bool,
    copy: FilesSearchCopy,
    copy_dirty: bool,
    _subscriptions: Vec<Subscription>,
}
impl SearchBar {
    pub fn new(
        editor: Entity<EditorState>,
        copy: FilesSearchCopy,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let query = cx.new(|cx| InputState::new(window, cx).placeholder(copy.hint.clone()));
        let replacement =
            cx.new(|cx| InputState::new(window, cx).placeholder(copy.replace.clone()));
        let subscriptions = vec![
            cx.subscribe(&query, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.update_query(cx);
                }
            }),
            cx.observe(&editor, |_, _, cx| cx.notify()),
        ];
        Self {
            editor,
            query,
            replacement,
            open: false,
            replace: false,
            case_insensitive: true,
            copy,
            copy_dirty: false,
            _subscriptions: subscriptions,
        }
    }
    pub fn set_copy(&mut self, copy: FilesSearchCopy, cx: &mut Context<Self>) {
        self.copy = copy;
        self.copy_dirty = true;
        cx.notify();
    }
    pub fn show(&mut self, replace: bool, window: &mut Window, cx: &mut Context<Self>) {
        let selected = self.editor.read(cx).selected_text().to_string();
        self.open = true;
        self.replace = replace && self.editor.read(cx).is_replaceable();
        self.query.update(cx, |query, cx| {
            if !selected.is_empty() {
                query.set_value(selected, window, cx);
            }
            query.focus(window, cx);
            query.select_all(window, cx);
        });
        self.update_query(cx);
        cx.notify();
    }
    fn update_query(&mut self, cx: &mut Context<Self>) {
        let query = self.query.read(cx).value();
        self.editor.update(cx, |editor, cx| {
            editor.set_search_query(query, self.case_insensitive, cx)
        });
        cx.notify();
    }
    fn hide(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open = false;
        self.editor.update(cx, |editor, cx| {
            editor.close_search(cx);
            editor.focus(window, cx);
        });
        cx.notify();
    }
    fn navigate(&mut self, previous: bool, cx: &mut Context<Self>) {
        self.editor.update(cx, |editor, cx| {
            if previous {
                editor.previous_search_match(cx);
            } else {
                editor.next_search_match(cx);
            }
        });
    }
    fn cycle(&self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.replace {
            return;
        }
        let query = self.query.read(cx).focus_handle(cx);
        if query.is_focused(window) {
            self.replacement.read(cx).focus_handle(cx).focus(window, cx);
        } else {
            query.focus(window, cx);
        }
    }
    fn toggle_replace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.editor.read(cx).is_replaceable() {
            return;
        }
        self.replace = !self.replace;
        if self.replace {
            self.replacement.read(cx).focus_handle(cx).focus(window, cx);
        } else {
            self.query.read(cx).focus_handle(cx).focus(window, cx);
        }
        cx.notify();
    }
    fn replace_matches(&mut self, all: bool, window: &mut Window, cx: &mut Context<Self>) {
        let replacement = self.replacement.read(cx).value();
        self.editor.update(cx, |editor, cx| {
            if all {
                editor.replace_all_search_matches(&replacement, window, cx);
            } else {
                editor.replace_current_search_match(&replacement, window, cx);
            }
        });
    }
}
impl Render for SearchBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use gpui_kit::base::Disableable as _;
        if !self.open {
            return gpui_kit::Empty.into_any_element();
        }
        let tokens = MaterialTokens::current(cx);
        if self.copy_dirty {
            self.query.update(cx, |input, cx| {
                input.set_placeholder(self.copy.hint.clone(), window, cx)
            });
            self.replacement.update(cx, |input, cx| {
                input.set_placeholder(self.copy.replace.clone(), window, cx)
            });
            self.copy_dirty = false;
        }
        let editor = self.editor.read(cx);
        let has_matches = !editor.search_session().matcher.is_empty();
        let replaceable = editor.is_replaceable();
        let count = editor.search_session().matcher.label();
        let field = |id, input: &Entity<InputState>, label: String| {
            div()
                .id(id)
                .test_support()
                .aria_label(label)
                .flex_1()
                .min_w_0()
                .rounded(theme::shape::CONTROL)
                .bg(tokens.surface)
                .child(
                    Input::new(input)
                        .appearance(false)
                        .focus_bordered(false)
                        .h(px(28.))
                        .px(theme::spacing::SM),
                )
        };
        let icon = |id, name, label: String| {
            minipi_component::controls::icon_action(id, name, label).xsmall()
        };
        let row = div()
            .flex()
            .w_full()
            .items_center()
            .gap(theme::spacing::XS)
            .child(
                icon(
                    "file-search-toggle-replace",
                    gpui_kit::assets::IconName::ChevronRight,
                    self.copy.replace.clone(),
                )
                .selected(self.replace)
                .disabled(!replaceable)
                .on_click(cx.listener(|this, _, window, cx| this.toggle_replace(window, cx))),
            )
            .child(field(
                "file-search-query",
                &self.query,
                self.copy.find.clone(),
            ))
            .child(
                Button::new("file-search-case")
                    .ghost()
                    .xsmall()
                    .label("Aa")
                    .accessibility_label(self.copy.match_case.clone())
                    .tooltip(self.copy.match_case.clone())
                    .selected(!self.case_insensitive)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.case_insensitive = !this.case_insensitive;
                        this.update_query(cx);
                    })),
            )
            .child(
                div()
                    .id("file-search-count")
                    .test_support()
                    .min_w(px(40.))
                    .text_color(tokens.on_surface_variant)
                    .child(count),
            )
            .child(
                icon(
                    "file-search-prev",
                    gpui_kit::assets::IconName::ChevronUp,
                    self.copy.prev.clone(),
                )
                .disabled(!has_matches)
                .on_click(cx.listener(|this, _, _, cx| this.navigate(true, cx))),
            )
            .child(
                icon(
                    "file-search-next",
                    gpui_kit::assets::IconName::ChevronDown,
                    self.copy.next.clone(),
                )
                .disabled(!has_matches)
                .on_click(cx.listener(|this, _, _, cx| this.navigate(false, cx))),
            )
            .child(
                icon(
                    "file-search-close",
                    gpui_kit::assets::IconName::Close,
                    self.copy.close.clone(),
                )
                .on_click(cx.listener(|this, _, window, cx| this.hide(window, cx))),
            );
        let mut bar = div()
            .id("file-search-bar")
            .test_support()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w_full()
            .px(theme::spacing::MD)
            .py(theme::spacing::XS)
            .gap(theme::spacing::XS)
            .bg(tokens.surface_container_low)
            .text_size(theme::typography::LABEL_SMALL.size)
            .text_color(tokens.on_surface)
            .track_focus(&self.query.read(cx).focus_handle(cx))
            .on_action(cx.listener(|this, action: &Enter, _, cx| this.navigate(action.shift, cx)))
            .on_action(cx.listener(|this, _: &Escape, window, cx| this.hide(window, cx)))
            .on_action(cx.listener(|this, _: &IndentInline, window, cx| this.cycle(window, cx)))
            .on_action(cx.listener(|this, _: &OutdentInline, window, cx| this.cycle(window, cx)))
            .child(row);
        if self.replace && replaceable {
            bar = bar.child(
                div()
                    .flex()
                    .items_center()
                    .gap(theme::spacing::XS)
                    .w_full()
                    .child(div().w(px(24.)))
                    .child(field(
                        "file-search-replacement",
                        &self.replacement,
                        self.copy.replace.clone(),
                    ))
                    .child(
                        Button::new("file-search-replace-one")
                            .ghost()
                            .small()
                            .label(self.copy.replace.clone())
                            .disabled(!has_matches)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.replace_matches(false, window, cx)
                            })),
                    )
                    .child(
                        Button::new("file-search-replace-all")
                            .ghost()
                            .small()
                            .label(self.copy.replace_all.clone())
                            .disabled(!has_matches)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.replace_matches(true, window, cx)
                            })),
                    ),
            );
        }
        bar.into_any_element()
    }
}
