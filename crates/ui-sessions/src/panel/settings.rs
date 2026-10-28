use gpui_kit::{
    Anchor, InteractiveElement as _, ParentElement as _, StatefulInteractiveElement as _,
    Styled as _, TestSupportExt as _,
    component::{
        Disableable as _, Selectable as _, Sizable as _, Size, StyledExt as _,
        button::{ButtonCustomVariant, ButtonVariants as _},
        list::List,
        menu::PopupMenuItem,
        progress::ProgressCircle,
    },
    prelude::FluentBuilder as _,
};
use minipi_api::{
    ErrorCode,
    commands::{SettingsIntent, ThinkingChoice},
    snapshots::SettingsSnapshot,
};

use super::{
    App, Context, Entity, Focusable, IntoElement, MessageId, SessionPanel, Window, div, px,
};
use crate::{
    i18n::message::UiValue,
    theme::{self, MaterialTokens},
};
mod model_list;
pub(super) use model_list::{ModelList, new_model_list};

fn uncertain(settings: &SettingsSnapshot) -> bool {
    settings.failure.as_ref().is_some_and(|failure| {
        matches!(
            failure.code,
            ErrorCode::SynchronizationFailed | ErrorCode::UnknownOutcome
        )
    })
}

/// Protocol level names are product vocabulary, shared by every UI locale.
fn known_thinking_label(level: &ThinkingChoice) -> Option<&'static str> {
    Some(match level.0.as_str() {
        "off" => "Off",
        "minimal" => "Minimal",
        "low" => "Low",
        "medium" => "Medium",
        "high" => "High",
        "xhigh" => "Xhigh",
        "max" => "Max",
        _ => return None,
    })
}

fn model_popup_width(window: &Window) -> gpui_kit::Pixels {
    // Leave room for provider/ID search copy and names, while keeping the
    // anchored popup within the viewport at larger interface zoom.
    (window.rem_size() * 24.)
        .min((window.viewport_size().width - window.rem_size() * 2.).max(gpui_kit::Pixels::ZERO))
}

/// Groups a token count in threes so the rich tooltip stays readable.
fn grouped_tokens(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn setting_trigger_variant(cx: &App) -> ButtonCustomVariant {
    let tokens = MaterialTokens::current(cx);
    ButtonCustomVariant::new(cx)
        .foreground(tokens.on_surface)
        .hover(tokens.hover)
        .active(MaterialTokens::raised(cx))
}

impl SessionPanel {
    pub(super) fn close_thinking_popup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.active
            && self
                .thinking_menu
                .as_ref()
                .is_some_and(|menu| menu.focus_handle(cx).contains_focused(window, cx))
        {
            self.thinking_trigger_focus.focus(window, cx);
        }
        self.thinking_open = false;
        self.thinking_menu = None;
        self.thinking_subscription = None;
        cx.notify();
    }
    fn change_thinking_open(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !open {
            self.close_thinking_popup(window, cx);
            return;
        }
        if self.thinking_open || !self.thinking_available(cx) {
            return;
        }
        let Some(settings) = self.resource.read(cx).settings() else {
            return;
        };
        let selected = settings.displayed().and_then(|s| s.thinking.clone());
        let choices = settings
            .levels
            .iter()
            .map(|level| (level.clone(), self.thinking_label(level)))
            .collect::<Vec<_>>();
        let weak = cx.weak_entity();
        let menu = minipi_component::menu::popup_menu(window, cx, move |mut menu, _, _| {
            for (choice, caption) in choices {
                let owner = weak.clone();
                menu = menu.item(
                    PopupMenuItem::new(caption)
                        .checked(selected.as_ref() == Some(&choice))
                        .disabled(known_thinking_label(&choice).is_none())
                        .on_click(move |_, window, cx| {
                            let _ = owner.update(cx, |panel, cx| {
                                panel.confirm_setting(
                                    SettingsIntent::Thinking(choice.clone()),
                                    window,
                                    cx,
                                )
                            });
                        }),
                );
            }
            menu
        });
        let weak = cx.weak_entity();
        self.thinking_subscription = Some(window.subscribe(
            &menu,
            cx,
            move |_, _: &gpui_kit::DismissEvent, window, cx| {
                let _ = weak.update(cx, |panel, cx| panel.close_thinking_popup(window, cx));
            },
        ));
        self.model_open = false;
        self.clear_model_search_later(window, cx);
        self.thinking_open = true;
        menu.focus_handle(cx).focus(window, cx);
        self.thinking_menu = Some(menu);
        cx.notify();
    }
    pub(super) fn clear_model_search_later(&self, window: &mut Window, cx: &mut Context<Self>) {
        let weak = cx.weak_entity();
        window.defer(cx, move |window, cx| {
            let _ = weak.update(cx, |panel, cx| {
                if !panel.model_open {
                    panel
                        .model_search
                        .update(cx, |field, cx| field.set_query("", window, cx));
                    panel
                        .model_list
                        .update(cx, |list, cx| list.set_query("", window, cx));
                }
            });
        });
    }
    fn change_model_open(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.model_open = open;
        self.close_thinking_popup(window, cx);
        if open {
            self.model_search.update(cx, |field, cx| {
                field.set_query("", window, cx);
                field.focus(window, cx);
            });
            self.model_list
                .update(cx, |list, cx| list.set_query("", window, cx));
            self.sync_model_choices(window, cx);
            self.send_setting_intent(SettingsIntent::Refresh, cx);
        } else {
            self.clear_model_search_later(window, cx);
        }
        cx.notify();
    }
    fn settings_eligible(&self, cx: &App) -> bool {
        let r = self.resource.read(cx);
        matches!(r.close_phase(), super::super::resource::ClosePhase::Open)
            && !r.transition_prepared()
            && r.settings().is_some_and(|settings| {
                settings.operation.is_none() && !settings.catalog_loading && !uncertain(settings)
            })
    }
    fn thinking_available(&self, cx: &App) -> bool {
        let Some(settings) = self.resource.read(cx).settings() else {
            return false;
        };
        self.settings_eligible(cx)
            && settings
                .levels
                .iter()
                .any(|level| known_thinking_label(level).is_some())
            && settings.levels_model.as_ref().is_some_and(|pair| {
                settings
                    .displayed()
                    .and_then(|s| s.model.as_ref())
                    .is_some_and(|m| {
                        pair.provider == m.provider
                            && pair.id == m.id
                            && (settings
                                .displayed()
                                .and_then(|selection| selection.selected_model.as_ref())
                                .is_some_and(|model| model.reasoning)
                                || settings.levels != [ThinkingChoice("off".into())])
                    })
            })
    }
    pub(super) fn thinking_label(&self, level: &ThinkingChoice) -> String {
        known_thinking_label(level).map_or_else(
            || {
                format!(
                    "{}: {}",
                    self.text(MessageId::SessionThinkingUnknown),
                    level.0
                )
            },
            str::to_owned,
        )
    }
    fn send_setting_intent(&self, intent: SettingsIntent, cx: &mut App) {
        if let Some(sink) = self.settings_sink.clone() {
            sink(&self.session_id, intent, cx);
        }
    }
    pub(super) fn retry_model_discovery(&mut self, cx: &mut App) {
        self.send_setting_intent(SettingsIntent::Refresh, cx);
    }
    fn confirm_setting(
        &mut self,
        intent: SettingsIntent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let eligible =
            match &intent {
                SettingsIntent::Thinking(level) => {
                    self.thinking_available(cx)
                        && known_thinking_label(level).is_some()
                        && self
                            .resource
                            .read(cx)
                            .settings()
                            .is_some_and(|settings| settings.levels.contains(level))
                }
                SettingsIntent::Model(pair) => {
                    self.settings_eligible(cx)
                        && self.resource.read(cx).settings().is_some_and(|settings| {
                            settings.models.iter().any(|m| m.identity == *pair)
                        })
                }
                _ => self.settings_eligible(cx),
            };
        if eligible {
            self.send_setting_intent(intent, cx);
        } else {
            self.set_notice(
                Some(super::SessionNotice::warning(
                    crate::i18n::message::UiText::message(MessageId::SessionSettingsBusy),
                )),
                cx,
            );
        }
        self.model_open = false;
        self.clear_model_search_later(window, cx);
        self.thinking_open = false;
        self.composer_state
            .composer
            .read(cx)
            .focus_handle(cx)
            .focus(window, cx);
        cx.notify();
    }

    pub(super) fn sync_model_choices(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let enabled = self.settings_eligible(cx);
        if self.thinking_open && !self.thinking_available(cx) {
            self.close_thinking_popup(window, cx);
        }
        let Some(settings) = self.resource.read(cx).settings() else {
            return;
        };
        let confirmed = settings.displayed().and_then(|s| s.model.as_ref()).cloned();
        let empty = self.text(if settings.models.is_empty() {
            MessageId::SessionModelsEmpty
        } else {
            MessageId::SessionModelsNoMatch
        });
        let delegate = self.model_list.read(cx).delegate();
        if delegate.models == settings.models
            && delegate.confirmed == confirmed
            && delegate.empty == empty
            && delegate.enabled == enabled
        {
            return;
        }
        let models = settings.models.clone();
        self.model_list.update(cx, |list, cx| {
            let delegate = list.delegate_mut();
            delegate.models = models;
            delegate.confirmed = confirmed;
            delegate.empty = empty;
            delegate.enabled = enabled;
            delegate.filter();
            list.set_selected_index(None, window, cx);
            cx.notify();
        });
    }

    pub(super) fn render_model_control(&self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let Some(settings) = self.resource.read(cx).settings() else {
            return div().into_any_element();
        };
        // The toolbar names the model; provider/ID remain in the full name and
        // tooltip, and the retained popup still selects exact provider/ID pairs.
        let (value, detail) =
            if let Some(model) = settings.displayed().and_then(|s| s.selected_model.as_ref()) {
                (
                    model.name.clone(),
                    format!(
                        "{} / {} ({})",
                        model.identity.provider, model.name, model.identity.id
                    ),
                )
            } else if let Some(pair) = settings
                .displayed()
                .and_then(|s| s.model.as_ref())
                .or(settings.recorded_model.as_ref())
            {
                let name = settings
                    .models
                    .iter()
                    .find(|model| model.identity == *pair)
                    .map_or_else(|| pair.id.clone(), |model| model.name.clone());
                (
                    name.clone(),
                    format!("{} / {} ({})", pair.provider, name, pair.id),
                )
            } else {
                match self
                    .resource
                    .read(cx)
                    .conversation()
                    .map(|c| (&c.current_provider, &c.current_model))
                {
                    Some((Some(provider), Some(id))) => {
                        let name = settings
                            .models
                            .iter()
                            .find(|model| {
                                model.identity.provider == *provider && model.identity.id == *id
                            })
                            .map_or_else(|| id.clone(), |model| model.name.clone());
                        (name.clone(), format!("{provider} / {name} ({id})"))
                    }
                    _ => {
                        let unavailable = self.text(MessageId::SessionModelUnavailable);
                        (unavailable.clone(), unavailable)
                    }
                }
            };
        let label = self.locale.tr(
            MessageId::SessionModelSelect,
            &[("model", UiValue::Text(detail.clone()))],
        );
        let loading = settings.catalog_loading;
        let error = settings.catalog_error.clone();
        let list = self.model_list.clone();
        let search = self.model_search.clone();
        let loading_text = self.text(MessageId::SessionSettingsLoading);
        let weak = cx.weak_entity();
        let retry_weak = weak.clone();
        let keyboard = weak.clone();
        let retry = self.text(MessageId::SessionSettingsRetry);
        let popover = minipi_component::overlay::framed_popover("session-model-popover", cx)
            .p(theme::spacing::XS)
            .anchor(Anchor::BottomLeft)
            .open(self.model_open)
            .track_focus(&search.read(cx).focus_handle(cx))
            .trigger(
                minipi_component::controls::quiet_action("session-model-context")
                    .custom(setting_trigger_variant(cx))
                    .h(super::composer::COMPOSER_ACTION_SIZE)
                    .open(self.model_open)
                    .dropdown_caret(true)
                    .child(
                        div()
                            .id("session-model-value")
                            .test_support()
                            .min_w_0()
                            .text_ellipsis()
                            .text_size(theme::typography::INTERFACE_PRIMARY.size)
                            .line_height(theme::typography::INTERFACE_PRIMARY.line_height)
                            .child(value),
                    )
                    .tooltip(detail)
                    .accessibility_label(label.clone())
                    .w_full()
                    .min_w_0()
                    .max_w(gpui_kit::rems(11.25)),
            )
            .on_open_change(move |open, window, cx| {
                let _ = weak.update(cx, |panel, cx| panel.change_model_open(*open, window, cx));
            })
            .content(move |_, window, cx| {
                let viewport = window.viewport_size();
                div()
                    .id("session-model-popup")
                    .test_support()
                    .w(model_popup_width(window))
                    .max_h((viewport.height - px(32.)).max(px(96.)))
                    .text_sm()
                    .line_height(theme::typography::BODY_SMALL.line_height)
                    .text_color(MaterialTokens::current(cx).on_surface_variant)
                    .v_flex()
                    .child(search.clone())
                    .child(if loading {
                        div()
                            .px(theme::spacing::MD)
                            .py(theme::spacing::SM)
                            .child(loading_text.clone())
                            .into_any_element()
                    } else if let Some(error) = &error {
                        let weak = retry_weak.clone();
                        div()
                            .px(theme::spacing::MD)
                            .py(theme::spacing::SM)
                            .text_color(MaterialTokens::current(cx).error)
                            .child(error.clone())
                            .child(
                                minipi_component::controls::button("session-model-retry")
                                    .label(retry.clone())
                                    .on_click(move |_, _, cx| {
                                        let _ = weak.update(cx, |panel, cx| {
                                            panel.retry_model_discovery(cx)
                                        });
                                    }),
                            )
                            .into_any_element()
                    } else {
                        List::new(&list)
                            .px(theme::spacing::XS)
                            .py(theme::spacing::XS)
                            .h(px(240.).min((viewport.height - px(96.)).max(px(64.))))
                            .into_any_element()
                    })
            });
        super::setting_trigger::setting_trigger(
            "session-model-trigger-focus",
            label,
            self.model_open,
            &self.model_trigger_focus,
            popover,
            move |window, cx| {
                let _ = keyboard.update(cx, |panel, cx| {
                    panel.change_model_open(!panel.model_open, window, cx)
                });
            },
        )
        .flex_1()
        .min_w_0()
        .max_w(gpui_kit::rems(11.25))
        .into_any_element()
    }
    pub(super) fn render_thinking_control(&self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let Some(settings) = self.resource.read(cx).settings() else {
            return div().into_any_element();
        };
        let level = settings
            .displayed()
            .and_then(|s| s.thinking.clone())
            .or_else(|| {
                self.resource
                    .read(cx)
                    .conversation()
                    .and_then(|conversation| conversation.current_thinking_level.clone())
                    .map(ThinkingChoice)
            });
        let value = level
            .as_ref()
            .map(|l| self.thinking_label(l))
            .unwrap_or_else(|| self.text(MessageId::SessionThinkingUnavailable));
        let label = self.locale.tr(
            MessageId::SessionThinkingSelect,
            &[("level", UiValue::Text(value.clone()))],
        );
        let unsupported = settings
            .displayed()
            .and_then(|s| s.selected_model.as_ref())
            .is_some_and(|m| !m.reasoning)
            && settings.levels == [ThinkingChoice("off".into())];
        let disabled = !self.thinking_available(cx);
        let busy = settings.operation.is_some();
        let weak = cx.weak_entity();
        let keyboard = weak.clone();
        let cancel = weak.clone();
        let menu = self.thinking_menu.clone();
        let menu_focus = menu.as_ref().map(|menu| menu.focus_handle(cx));
        let popover = minipi_component::overlay::popover("session-thinking-popover")
            .appearance(false)
            .anchor(Anchor::BottomLeft)
            .open(self.thinking_open)
            .overlay_closable(false)
            .trigger(
                minipi_component::controls::quiet_action("session-thinking-level")
                    .custom(setting_trigger_variant(cx))
                    .h(super::composer::COMPOSER_ACTION_SIZE)
                    .open(self.thinking_open)
                    .dropdown_caret(true)
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap(theme::spacing::XS)
                            .min_w_0()
                            .child(
                                div()
                                    .id("session-thinking-icon")
                                    .test_support()
                                    .aria_label(self.text(MessageId::SessionThinking))
                                    .size(theme::typography::INTERFACE_ICON)
                                    .flex_shrink_0()
                                    .text_color(MaterialTokens::current(cx).on_surface_variant)
                                    .child(
                                        gpui_kit::component::Icon::new(
                                            gpui_kit::assets::IconName::BrainCircuit,
                                        )
                                        .size(theme::typography::INTERFACE_ICON),
                                    ),
                            )
                            .child(
                                div()
                                    .id("session-thinking-value")
                                    .test_support()
                                    .aria_label(value.clone())
                                    .min_w_0()
                                    .text_ellipsis()
                                    .text_size(theme::typography::INTERFACE_PRIMARY.size)
                                    .line_height(theme::typography::INTERFACE_PRIMARY.line_height)
                                    .child(value),
                            ),
                    )
                    .max_w(gpui_kit::rems(12.))
                    .accessibility_label(label.clone())
                    .disabled(disabled)
                    .tooltip(if unsupported {
                        format!(
                            "{label}\n{}",
                            self.text(MessageId::SessionThinkingUnsupported)
                        )
                    } else if busy {
                        format!("{label}\n{}", self.text(MessageId::SessionSettingsBusy))
                    } else if disabled {
                        format!(
                            "{label}\n{}",
                            self.text(MessageId::SessionThinkingUnavailable)
                        )
                    } else {
                        label.clone()
                    }),
            )
            .on_open_change(move |open, window, cx| {
                let _ = weak.update(cx, |panel, cx| {
                    panel.change_thinking_open(*open, window, cx)
                });
            })
            .content(move |_, _, _| {
                menu.as_ref()
                    .map(|menu| menu.clone().into_any_element())
                    .unwrap_or_else(|| div().into_any_element())
            });
        let popover = if let Some(focus) = menu_focus {
            popover.track_focus(&focus)
        } else {
            popover
        };
        super::setting_trigger::setting_trigger(
            "session-thinking-trigger-focus",
            label,
            self.thinking_open,
            &self.thinking_trigger_focus,
            popover,
            move |window, cx| {
                let _ = keyboard.update(cx, |panel, cx| {
                    panel.change_thinking_open(!panel.thinking_open, window, cx)
                });
            },
        )
        .capture_action(move |_: &gpui_kit::base::actions::Cancel, window, cx| {
            let _ = cancel.update(cx, |panel, cx| {
                if panel.thinking_open {
                    cx.stop_propagation();
                    panel.close_thinking_popup(window, cx);
                    panel.thinking_trigger_focus.focus(window, cx);
                }
            });
        })
        .into_any_element()
    }

    /// Context-window ring for the composer toolbar.
    pub(super) fn render_context_control(&self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let Some(used) = self
            .resource
            .read(cx)
            .conversation()
            .and_then(|conversation| conversation.context_tokens)
        else {
            return div().into_any_element();
        };
        let Some(window) = self.context_window(cx).filter(|window| *window > 0) else {
            return div().into_any_element();
        };
        let percent = (used as f32 / window as f32 * 100.).clamp(0., 100.);
        let tokens = MaterialTokens::current(cx);
        let color = if percent >= 90. {
            tokens.error
        } else if percent >= 75. {
            tokens.warning
        } else {
            tokens.on_surface_variant
        };
        let label = self.locale.tr(
            MessageId::SessionContextUsage,
            &[("percent", UiValue::Text(format!("{percent:.0}%")))],
        );
        let percent_text = format!("{percent:.1}%");
        let detail = self.locale.tr(
            MessageId::SessionContextDetail,
            &[
                ("used", UiValue::Text(grouped_tokens(used))),
                ("window", UiValue::Text(grouped_tokens(window))),
            ],
        );
        div()
            .id("session-context-usage")
            .h(super::composer::COMPOSER_ACTION_SIZE)
            .h_flex()
            .gap_1()
            .flex_shrink_0()
            .items_center()
            .text_size(theme::typography::INTERFACE_SECONDARY.size)
            .line_height(theme::typography::INTERFACE_SECONDARY.line_height)
            .text_color(color)
            .aria_label(label.clone())
            .tooltip(move |window, cx| {
                let percent_text = percent_text.clone();
                let detail = detail.clone();
                minipi_component::overlay::tooltip_element(move |_, _| {
                    div()
                        .v_flex()
                        .gap(theme::spacing::XS)
                        .child(
                            div()
                                .text_size(theme::typography::TITLE_SMALL.size)
                                .line_height(theme::typography::TITLE_SMALL.line_height)
                                .font_semibold()
                                .text_color(tokens.on_surface)
                                .child(percent_text.clone()),
                        )
                        .child(
                            div()
                                .text_size(theme::typography::BODY_MEDIUM.size)
                                .line_height(theme::typography::BODY_MEDIUM.line_height)
                                .text_color(tokens.on_surface_variant)
                                .child(detail.clone()),
                        )
                })
                .rounded(theme::shape::OVERLAY)
                .p(theme::spacing::MD)
                .build(window, cx)
            })
            .child(
                ProgressCircle::new("session-context-ring")
                    .value(percent)
                    .color(color)
                    .accessibility_label(label)
                    .with_size(Size::Small),
            )
            .child(format!("{percent:.0}%"))
            .test_support()
            .into_any_element()
    }
    fn context_window(&self, cx: &App) -> Option<u64> {
        let resource = self.resource.read(cx);
        let settings = resource.settings()?;
        if let Some(model) = settings
            .displayed()
            .and_then(|selection| selection.selected_model.as_ref())
            && let Some(window) = model.context_window.filter(|window| *window > 0)
        {
            return Some(window);
        }
        // Catalog metadata may arrive separately from the selected-model
        // snapshot. Resolve only the same effective identity, never a stale
        // conversation model when a different local/runtime choice is shown.
        let pair = settings
            .displayed()
            .and_then(|selection| selection.model.as_ref());
        let conversation = resource.conversation();
        let (provider, id) = match pair {
            Some(pair) => (pair.provider.as_str(), pair.id.as_str()),
            None => {
                let conversation = conversation?;
                (
                    conversation.current_provider.as_deref()?,
                    conversation.current_model.as_deref()?,
                )
            }
        };
        settings
            .models
            .iter()
            .find(|model| model.identity.provider == provider && model.identity.id == id)
            .and_then(|model| model.context_window)
            .filter(|window| *window > 0)
    }
}

#[cfg(test)]
mod tests;
