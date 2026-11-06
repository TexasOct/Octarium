//! Shared inset search field for popup results. The caller retains this view;
//! stock Command/List still own result navigation, filtering and confirmation.
use gpui_kit::{
    App, AppContext as _, Context, Entity, EntityInputHandler as _, EventEmitter, FocusHandle,
    Focusable, InteractiveElement as _, IntoElement, ParentElement as _, Render, Styled as _,
    Subscription, TestSupportExt as _, Window,
    base::actions::{Cancel, Confirm, SelectDown, SelectUp},
    component::{
        Icon, IconName,
        input::{InputEvent, InputState},
    },
    div,
};
use octarium_ui_theme::{self as theme, MaterialTokens};

/// Search changes are requests; the feature owns how its results are filtered.
#[derive(Clone, Debug)]
pub enum PopupSearchEvent {
    Query(String),
    /// Close belongs to the hosting popup, even when results are not mounted
    /// (for example during discovery or after an error).
    Cancel,
}

/// An independently retained input. Its target resolves the stock result
/// widget's focus handle at dispatch time, after that widget is rendered.
pub struct PopupSearch {
    input: Entity<InputState>,
    target: Box<dyn Fn(&App) -> FocusHandle>,
    placeholder: String,
    _input_events: Subscription,
}
impl EventEmitter<PopupSearchEvent> for PopupSearch {}
impl PopupSearch {
    pub fn new(
        placeholder: impl Into<String>,
        target: impl Fn(&App) -> FocusHandle + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let placeholder = placeholder.into();
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder.clone()));
        let events = cx.subscribe(&input, |_, input, event, cx| {
            if matches!(event, InputEvent::Change) {
                cx.emit(PopupSearchEvent::Query(input.read(cx).value().to_string()));
            }
            // The field frame owns focused/rest appearance, not Input's
            // transparent presentation. Repaint it on focus changes too.
            cx.notify();
        });
        Self {
            input,
            target: Box::new(target),
            placeholder,
            _input_events: events,
        }
    }

    pub fn query(&self, cx: &App) -> String {
        self.input.read(cx).value().to_string()
    }

    /// Owner-supplied synchronization does not emit another query request.
    pub fn set_query(&mut self, query: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.input.read(cx).value().as_ref() != query {
            self.input.update(cx, |input, cx| {
                input.set_value(query.to_owned(), window, cx)
            });
            cx.notify();
        }
    }
    pub fn set_placeholder(&mut self, label: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.placeholder != label {
            self.placeholder = label.clone();
            self.input
                .update(cx, |input, cx| input.set_placeholder(label, window, cx));
            cx.notify();
        }
    }
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.input.read(cx).focus_handle(cx).focus(window, cx);
    }

    fn forward(&self, action: &dyn gpui_kit::Action, window: &mut Window, cx: &mut Context<Self>) {
        // Do not turn IME candidate selection/confirmation into result commands.
        if self.input.update(cx, |input, cx| {
            input.marked_text_range(window, cx).is_some()
        }) {
            cx.propagate();
            return;
        }
        if action.as_any().is::<Cancel>() {
            cx.emit(PopupSearchEvent::Cancel);
            cx.stop_propagation();
            return;
        }
        let target = (self.target)(cx);
        // Dispatch outside this input subtree: input's stock bindings otherwise
        // consume arrows/Enter before a sibling result widget can receive them.
        target.dispatch_action(action, window, cx);
        cx.stop_propagation();
    }
}
impl Focusable for PopupSearch {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.read(cx).focus_handle(cx)
    }
}
impl Render for PopupSearch {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = MaterialTokens::current(cx);
        let focused = self.focus_handle(cx).contains_focused(window, cx);
        let height = gpui_kit::rems(2.5);
        div()
            .id("popup-search-header")
            .test_support()
            .flex_shrink_0()
            .w_full()
            .min_w_0()
            .p_2()
            .child(
                div()
                    .id("popup-search-frame")
                    .test_support()
                    .w_full()
                    .min_w_0()
                    .rounded(theme::shape::INPUT)
                    .bg(tokens.surface_container)
                    .border_1()
                    .border_color(if focused {
                        tokens.focus
                    } else {
                        tokens.outline_variant
                    })
                    .hover(move |style| style.bg(tokens.hover))
                    .capture_action(cx.listener(
                        |view, _: &gpui_kit::base::input::MoveUp, window, cx| {
                            view.forward(&SelectUp, window, cx)
                        },
                    ))
                    .capture_action(cx.listener(
                        |view, _: &gpui_kit::base::input::MoveDown, window, cx| {
                            view.forward(&SelectDown, window, cx)
                        },
                    ))
                    .capture_action(cx.listener(
                        |view, action: &gpui_kit::base::input::Enter, window, cx| {
                            if action.shift {
                                cx.propagate();
                            } else {
                                view.forward(
                                    &Confirm {
                                        secondary: action.secondary,
                                    },
                                    window,
                                    cx,
                                );
                            }
                        },
                    ))
                    .capture_action(cx.listener(
                        |view, _: &gpui_kit::base::input::Escape, window, cx| {
                            view.forward(&Cancel, window, cx)
                        },
                    ))
                    .child(
                        // Styled::h deliberately refines the single-line frame;
                        // Input's inherent h() only changes multiline editors.
                        gpui_kit::Styled::h(crate::input::input(&self.input), height)
                            .id("popup-search-input")
                            .appearance(false)
                            .bordered(false)
                            .px_3()
                            .py_0()
                            .gap_2()
                            .text_size(theme::typography::INTERFACE_TITLE.size)
                            .line_height(theme::typography::INTERFACE_TITLE.line_height)
                            .font_weight(gpui_kit::FontWeight::NORMAL)
                            .text_color(tokens.on_surface)
                            .aria_label(self.placeholder.clone())
                            .prefix(
                                div()
                                    .id("popup-search-icon")
                                    .test_support()
                                    .size(theme::typography::INTERFACE_ICON)
                                    .flex_shrink_0()
                                    .text_color(tokens.on_surface_variant)
                                    .child(
                                        Icon::new(IconName::Search)
                                            .size(theme::typography::INTERFACE_ICON),
                                    ),
                            )
                            .cleanable(true),
                    ),
            )
    }
}

#[cfg(test)]
mod tests;
