use super::{
    App, Button, Context, Entity, Focusable, IntoElement, MessageId, SessionPanel, Window, div, px,
};
use crate::i18n::message::UiValue;
use crate::theme::{self, MaterialTokens};
use gpui_kit::Anchor;
use gpui_kit::component::Disableable as _;
use gpui_kit::component::button::{ButtonCustomVariant, ButtonVariants as _};
use gpui_kit::component::list::List;
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::progress::ProgressCircle;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Sizable as _, Size, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    InteractiveElement as _, ParentElement as _, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _,
};
use minipi_api::ErrorCode;
use minipi_api::commands::{SettingsIntent, ThinkingChoice};
use minipi_api::snapshots::SettingsSnapshot;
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

fn known_thinking_label(level: &ThinkingChoice) -> Option<MessageId> {
    Some(match level.0.as_str() {
        "off" => MessageId::SessionThinkingOff,
        "minimal" => MessageId::SessionThinkingMinimal,
        "low" => MessageId::SessionThinkingLow,
        "medium" => MessageId::SessionThinkingMedium,
        "high" => MessageId::SessionThinkingHigh,
        "xhigh" => MessageId::SessionThinkingXhigh,
        "max" => MessageId::SessionThinkingMax,
        _ => return None,
    })
}

fn model_popup_width(window: &Window) -> gpui_kit::Pixels {
    px(280.).min((window.viewport_size().width - theme::spacing::XXL).max(px(120.)))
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
        .hover(tokens.primary.alpha(0.14))
        .active(tokens.primary.alpha(0.28))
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
        let menu = PopupMenu::build(window, cx, move |mut menu, _, _| {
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
            self.model_list
                .update(cx, |list, cx| list.set_query("", window, cx));
            self.sync_model_choices(window, cx);
            self.send_setting_intent(SettingsIntent::Refresh, cx);
        } else {
            self.clear_model_search_later(window, cx);
        }
        cx.notify();
    }
    fn thinking_eligible(&self, cx: &App) -> bool {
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
        self.thinking_eligible(cx)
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
            |message| self.text(message),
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
    fn settings_eligible(&self, cx: &App) -> bool {
        let r = self.resource.read(cx);
        r.has_finished_turn()
            && matches!(r.close_phase(), super::super::resource::ClosePhase::Open)
            && !r.transition_prepared()
            && r.settings().is_some_and(|settings| {
                settings.operation.is_none() && !settings.catalog_loading && !uncertain(settings)
            })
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
            self.notice = Some(super::SessionNotice::warning(
                crate::i18n::message::UiText::message(MessageId::SessionSettingsBusy),
            ));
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
        let value =
            if let Some(model) = settings.displayed().and_then(|s| s.selected_model.as_ref()) {
                format!("{} / {}", model.identity.provider, model.name)
            } else if let Some(model) = settings.recorded_model.as_ref() {
                format!("{} / {}", model.provider, model.id)
            } else {
                match self
                    .resource
                    .read(cx)
                    .conversation()
                    .map(|c| (&c.current_provider, &c.current_model))
                {
                    Some((Some(p), Some(m))) => format!("{p} / {m}"),
                    _ => self.text(MessageId::SessionModelUnavailable),
                }
            };
        let label = self.locale.tr(
            MessageId::SessionModelSelect,
            &[("model", UiValue::Text(value.clone()))],
        );
        let loading = settings.catalog_loading;
        let error = settings.catalog_error.clone();
        let list = self.model_list.clone();
        let search = self.text(MessageId::SessionModelSearch);
        let loading_text = self.text(MessageId::SessionSettingsLoading);
        let busy = !self.resource.read(cx).has_finished_turn();
        let busy_text = self.text(MessageId::SessionSettingsBusy);
        let weak = cx.weak_entity();
        let retry_weak = weak.clone();
        let keyboard = weak.clone();
        let retry = self.text(MessageId::SessionSettingsRetry);
        let popover = Popover::new("session-model-popover")
            .p(theme::spacing::XS)
            .anchor(Anchor::BottomLeft)
            .open(self.model_open)
            .track_focus(&list.read(cx).focus_handle(cx))
            .trigger(
                Button::new("session-model-context")
                    .icon(gpui_kit::assets::IconName::Bot)
                    .custom(setting_trigger_variant(cx))
                    .small()
                    .label(value.clone())
                    .tooltip(value)
                    .accessibility_label(label.clone())
                    .max_w(px(180.))
                    .overflow_hidden(),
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
                    .children(busy.then(|| {
                        div()
                            .px(theme::spacing::MD)
                            .py(theme::spacing::SM)
                            .child(busy_text.clone())
                    }))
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
                                Button::new("session-model-retry")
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
                            .search_placeholder(search.clone())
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
        let popover = Popover::new("session-thinking-popover")
            .appearance(false)
            .anchor(Anchor::BottomLeft)
            .open(self.thinking_open)
            .overlay_closable(false)
            .trigger(
                Button::new("session-thinking-level")
                    .icon(gpui_kit::assets::IconName::Brain)
                    .custom(setting_trigger_variant(cx))
                    .small()
                    .label(value)
                    .accessibility_label(label.clone())
                    .disabled(disabled)
                    .tooltip(if unsupported {
                        self.text(MessageId::SessionThinkingUnsupported)
                    } else if busy {
                        self.text(MessageId::SessionSettingsBusy)
                    } else if disabled {
                        self.text(MessageId::SessionThinkingUnavailable)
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
            tokens.primary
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
            .flex_shrink_0()
            .tooltip(move |window, cx| {
                let percent_text = percent_text.clone();
                let detail = detail.clone();
                Tooltip::element(move |_, _| {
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
                    .with_size(Size::Size(px(16.))),
            )
            .test_support()
            .into_any_element()
    }
    fn context_window(&self, cx: &App) -> Option<u64> {
        let resource = self.resource.read(cx);
        let settings = resource.settings()?;
        if let Some(model) = settings
            .displayed()
            .and_then(|selection| selection.selected_model.as_ref())
        {
            return model.context_window;
        }
        let model = {
            let conversation = resource.conversation()?;
            let provider = conversation.current_provider.as_deref()?;
            let id = conversation.current_model.as_deref()?;
            settings
                .models
                .iter()
                .find(|model| model.identity.provider == provider && model.identity.id == id)
        }?;
        model.context_window
    }
}

#[cfg(test)]
mod tests {
    use super::grouped_tokens;
    #[test]
    fn token_counts_are_grouped_in_threes() {
        assert_eq!(grouped_tokens(0), "0");
        assert_eq!(grouped_tokens(999), "999");
        assert_eq!(grouped_tokens(1000), "1,000");
        assert_eq!(grouped_tokens(81635), "81,635");
        assert_eq!(grouped_tokens(1000000), "1,000,000");
    }
}
