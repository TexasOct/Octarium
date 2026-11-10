//! Retained appearance destination. Visual authority: modern.html settings page.
//! Native controls use the original neutral selection and preference writer.
use std::{rc::Rc, time::Duration};

use nsh_base::button;
use nsh_core::{platform::Appearance, prelude::*};
use octarium_domain::settings::{
    appearance::AppearancePreference,
    fonts::{FontPreferences, FontTarget},
};

use super::{
    super::shell::style::{self, ColorRole},
    selection::Selection,
};
use crate::nsh::controller::preferences::{Preferences, Update};

#[derive(Clone, PartialEq)]
pub(super) struct Feedback {
    appearance: AppearancePreference,
    pub(super) loaded: bool,
    unsaved: bool,
    error: Option<String>,
    pub(super) fonts: FontPreferences,
    pub(super) fonts_unsaved: bool,
    pub(super) fonts_error: Option<String>,
}
#[derive(Clone)]
pub(crate) struct SettingsPanel {
    open: Signal<bool>,
    selection: Stored<Selection>,
    pub(super) feedback: Signal<Feedback>,
    worker: Option<Rc<Preferences>>,
}
impl SettingsPanel {
    pub(crate) fn new() -> Self {
        Self::bind(Preferences::start(
            crate::nsh::profile(),
            crate::ipc::preferences::client_directory(),
        ))
    }
    fn bind(worker: Result<Preferences, String>) -> Self {
        let mut selection = Selection::default();
        let worker = match worker {
            Ok(worker) => Some(Rc::new(worker)),
            Err(error) => {
                selection.fonts_error = Some(error.clone());
                selection.state.save_failed(error);
                None
            }
        };
        let panel = Self {
            open: signal(false),
            feedback: signal(Feedback {
                appearance: selection.state.preferences().appearance,
                loaded: false,
                unsaved: false,
                error: selection.state.error.clone(),
                fonts: selection.state.preferences().fonts.clone(),
                fonts_unsaved: selection.fonts_unsaved,
                fonts_error: selection.fonts_error.clone(),
            }),
            selection: stored(selection),
            worker,
        };
        let poll = panel.clone();
        set_interval(Duration::from_millis(50), move || {
            if let Some(update) = poll.worker.as_ref().and_then(|worker| worker.take()) {
                poll.apply(update);
            }
        });
        panel
    }
    fn publish(&self) {
        let feedback = self.selection.with(|selection| Feedback {
            appearance: selection.state.preferences().appearance,
            loaded: selection.loaded,
            unsaved: selection.unsaved,
            error: selection.state.error.clone(),
            fonts: selection.state.preferences().fonts.clone(),
            fonts_unsaved: selection.fonts_unsaved,
            fonts_error: selection.fonts_error.clone(),
        });
        // Before validated hydration, do not replace the OS choice with defaults.
        let previous = self.feedback.get_untracked();
        if (feedback.loaded || feedback.unsaved)
            && ((!previous.loaded && !previous.unsaved)
                || feedback.appearance != previous.appearance)
        {
            set_color_scheme(match feedback.appearance {
                AppearancePreference::System => Appearance::System,
                AppearancePreference::Light => Appearance::Light,
                AppearancePreference::Dark => Appearance::Dark,
            });
        }
        self.feedback.set(feedback);
    }
    fn apply(&self, update: Update) {
        self.selection
            .with(|selection| selection.apply(update, self.worker.as_deref()));
        self.publish();
    }
    fn choose(&self, value: AppearancePreference) {
        self.selection
            .with(|selection| selection.select(value, self.worker.as_deref()));
        self.publish();
    }
    /// Read-only live resolution; never persist the resolved fallback as an override.
    pub(crate) fn font_family(&self, target: FontTarget) -> Memo<String> {
        let feedback = self.feedback;
        computed(move || {
            let fallback = match target {
                FontTarget::File | FontTarget::Terminal => "monospace",
                FontTarget::Unified | FontTarget::Ui => "system-ui",
            };
            feedback.get().fonts.resolve(target).map_or_else(
                || fallback.to_owned(),
                |family| format!("{family}, {fallback}"),
            )
        })
    }
    /// Raw resolved UI family for native consumers with their own system fallback.
    pub(crate) fn resolved_ui_font_family(&self) -> Memo<Option<String>> {
        let feedback = self.feedback;
        computed(move || {
            feedback
                .get()
                .fonts
                .resolve(FontTarget::Ui)
                .map(str::to_owned)
        })
    }
    pub(super) fn choose_font(&self, target: FontTarget, family: Option<String>) {
        self.selection
            .with(|selection| selection.select_font(target, family, self.worker.as_deref()));
        self.publish();
    }
    pub(super) fn reset_fonts(&self) {
        self.selection
            .with(|selection| selection.reset_fonts(self.worker.as_deref()));
        self.publish();
    }
    pub(super) fn retry_fonts(&self) {
        self.selection
            .with(|selection| selection.retry_fonts(self.worker.as_deref()));
        self.publish();
    }
    pub(crate) fn is_open(&self) -> Signal<bool> {
        self.open
    }
    pub(crate) fn trigger(&self) -> impl IntoElement {
        self.guarded_trigger(|| false)
    }
    pub(crate) fn guarded_trigger(&self, blocked: impl Fn() -> bool + 'static) -> impl IntoElement {
        let open = self.open;
        let blocked = Rc::new(blocked);
        let unavailable = blocked.clone();
        button()
            .disabled(move || unavailable())
            .accessibility_label(Some("Settings".into()))
            .selected(move || open.get())
            .px(rems(0.75))
            .py(rems(0.5))
            .rounded(rems(0.375))
            .text_color(style::color(ColorRole::Muted))
            .on_press(move || {
                if !blocked() {
                    open.update(|open| *open = !*open);
                }
            })
            .child(text("Settings"))
    }
    pub(crate) fn panel(&self) -> impl IntoElement {
        let open = self.open;
        view()
            .flex_row()
            .flex_1()
            .min_w(px(0.0))
            .min_h(px(0.0))
            .style_when(move || !open.get(), |style| style.hidden())
            .child(
                view()
                    .flex_col()
                    .w(rems(14.0))
                    .flex_none()
                    .p(rems(0.7))
                    .style_when(|| window().width.0 <= 560.0, |style| style.hidden())
                    .child(
                        button()
                            .accessibility_label(Some("Return from settings".into()))
                            .on_press(move || open.set(false))
                            .px(rems(1.1))
                            .py(rems(0.75))
                            .rounded(rems(0.375))
                            .text_color(style::color(ColorRole::Muted))
                            .child(text("← Workspace")),
                    )
                    .child(
                        text("Appearance")
                            .px(rems(1.1))
                            .py(rems(0.75))
                            .rounded(rems(0.375))
                            .bg(style::color(ColorRole::Selection))
                            .text_color(style::color(ColorRole::Accent)),
                    ),
            )
            .child(self.content())
    }
    fn content(&self) -> impl IntoElement {
        let feedback = self.feedback;
        let retry = self.clone();
        let back = self.open;
        // Preview .settings-page: full scroll region, capped inner column, no overlay.
        scroll()
            .flex_1()
            .min_h(px(0.0))
            .min_w(px(0.0))
            .w_full()
            .bg(style::color(ColorRole::Pane))
            .border(px(1.0))
            .border_color(style::color(ColorRole::Border))
            .rounded(rems(0.8))
            .child(
                view()
                    .flex_col()
                    .w_full()
                    .max_w(rems(48.0))
                    .mx(auto())
                    .px(rems(2.5))
                    .py(rems(3.0))
                    .style_when(
                        || window().width.0 <= 800.0,
                        |style| style.px(rems(1.5)).py(rems(2.0)),
                    )
                    .style_when(
                        || window().width.0 <= 560.0,
                        |style| style.px(rems(1.2)).py(rems(1.5)),
                    )
                    .child(
                        button()
                            .on_press(move || back.set(false))
                            .accessibility_label(Some("Return to workspace".into()))
                            .text_color(style::color(ColorRole::Muted))
                            .style_when(|| window().width.0 > 560.0, |style| style.hidden())
                            .mb(rems(1.0))
                            .child(text("← Workspace")),
                    )
                    .child(
                        text("Appearance")
                            .text_size(rems(1.0))
                            .line_height(rems(1.6))
                            .mb(rems(1.0)),
                    )
                    .child(
                        text("Choose a theme that suits your workspace.")
                            .text_size(rems(0.9))
                            .line_height(rems(1.8))
                            .text_color(style::color(ColorRole::Muted))
                            .mb(rems(2.0)),
                    )
                    .child(
                        text("Theme")
                            .text_size(rems(1.0))
                            .line_height(rems(1.6))
                            .mb(rems(1.0)),
                    )
                    .child(
                        view()
                            .flex_row()
                            .flex_wrap()
                            .gap(rems(0.5))
                            .child(self.option(AppearancePreference::Light, "Light"))
                            .child(self.option(AppearancePreference::Dark, "Dark"))
                            .child(self.option(AppearancePreference::System, "System")),
                    )
                    .child(
                        text(move || {
                            let value = feedback.get();
                            if let Some(error) = value.error {
                                format!("Could not save preferences: {error}")
                            } else if !value.loaded {
                                "Loading preferences…".into()
                            } else if value.unsaved {
                                "Changes are not saved yet.".into()
                            } else {
                                "Preferences saved.".into()
                            }
                        })
                        .text_size(rems(0.8))
                        .line_height(rems(1.8))
                        .mt(rems(2.0))
                        .text_color(move || {
                            style::color(if feedback.get().error.is_some() {
                                ColorRole::Danger
                            } else {
                                ColorRole::Muted
                            })
                        }),
                    )
                    .child(
                        button()
                            .accessibility_label(Some("Retry saving preferences".into()))
                            .disabled(move || {
                                !feedback.get().loaded
                                    || !feedback.get().unsaved
                                    || feedback.get().error.is_none()
                            })
                            .on_press(move || {
                                retry
                                    .selection
                                    .with(|selection| selection.retry(retry.worker.as_deref()));
                                retry.publish();
                            })
                            .mt(rems(1.0))
                            .text_color(style::color(ColorRole::Body))
                            .child(text("Retry save")),
                    )
                    .child(super::fonts::category(self.clone())),
            )
    }
    fn option(&self, value: AppearancePreference, label: &'static str) -> impl IntoElement {
        let feedback = self.feedback;
        let choose = self.clone();
        button()
            .flex_1()
            .min_w(rems(8.0))
            .px(rems(1.0))
            .py(rems(0.7))
            .border(px(1.0))
            .rounded(rems(0.375))
            .border_color(style::color(ColorRole::Border))
            .text_color(style::color(ColorRole::Muted))
            .selected(move || feedback.get().appearance == value)
            .selected_style(|s| {
                s.bg(style::color(ColorRole::Selection))
                    .text_color(style::color(ColorRole::Accent))
                    .border_color(style::color(ColorRole::SelectionBorder))
            })
            .accessibility_label(Some(format!("Appearance {label}").into()))
            .on_press(move || choose.choose(value))
            .child(
                view()
                    .flex_col()
                    .w_full()
                    .child(miniature(value))
                    .child(text(move || {
                        format!(
                            "{label}{}",
                            if feedback.get().appearance == value {
                                " ✓"
                            } else {
                                ""
                            }
                        )
                    })),
            )
    }
}
fn fixed(role: ColorRole, dark: bool) -> AdaptiveColor {
    let pair = octarium_ui_theme::design::color(role);
    let value = if dark { pair.dark } else { pair.light };
    AdaptiveColor::rgb(value, value)
}
fn miniature(value: AppearancePreference) -> impl IntoElement {
    let dark = value == AppearancePreference::Dark;
    let split = value == AppearancePreference::System;
    view()
        .flex_row()
        .w_full()
        .h(rems(4.6))
        .style_when(|| window().width.0 <= 560.0, |style| style.h(rems(3.4)))
        .mb(rems(0.6))
        .border(px(1.0))
        .border_color(fixed(ColorRole::Border, dark))
        .rounded(rems(0.375))
        .bg(fixed(ColorRole::Pane, dark))
        .child(
            view()
                .w(if split {
                    percentage(0.5)
                } else {
                    percentage(0.25)
                })
                .h_full()
                .bg(fixed(ColorRole::Shell, dark)),
        )
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .h_full()
                .bg(fixed(ColorRole::Pane, dark || split))
                .child(when(
                    move || !split,
                    move || {
                        view()
                            .flex_1()
                            .m(rems(0.6))
                            .rounded(rems(0.25))
                            .border(px(1.0))
                            .border_color(fixed(ColorRole::Border, dark))
                            .bg(fixed(ColorRole::Chrome, dark))
                    },
                )),
        )
}

#[cfg(test)]
mod tests;
