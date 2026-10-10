use super::{
    App, Button, Context, Entity, Focusable, IntoElement, MessageId, SessionPanel, Window, div, px,
};
use crate::i18n::message::UiValue;
use crate::pi::protocol::{AvailableModel, ModelIdentity, ThinkingLevel};
use crate::sessions::{SettingsFailureKind, SettingsIntent};
use crate::theme::{self, MaterialTokens};
use gpui_kit::StatefulInteractiveElement as _;
use gpui_kit::component::Disableable as _;
use gpui_kit::component::button::{ButtonCustomVariant, ButtonVariants as _};
use gpui_kit::component::list::{List, ListDelegate, ListItem, ListState};
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::progress::ProgressCircle;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{IndexPath, Sizable as _, Size, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{Anchor, AppContext as _, SharedString, Task, WeakEntity};
use gpui_kit::{InteractiveElement as _, ParentElement as _, Styled as _, TestSupportExt as _};
use std::collections::BTreeMap;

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

/// Shared pressed/open background for the composer setting triggers.
///
/// The Kit's ghost variant paints `secondary_active` and `button_active`,
/// which darken the surface in dark mode and leave the clicked trigger looking
/// unpressed. A custom variant keeps the resting state transparent while the
/// hover and open/active states use a primary tint that carries contrast in
/// both appearances.
fn setting_trigger_variant(cx: &App) -> ButtonCustomVariant {
    let tokens = MaterialTokens::current(cx);
    ButtonCustomVariant::new(cx)
        .foreground(tokens.on_surface)
        .hover(tokens.primary.alpha(0.14))
        .active(tokens.primary.alpha(0.28))
}

pub(super) type ModelList = ListState<ModelDelegate>;
pub(super) struct ModelDelegate {
    owner: WeakEntity<SessionPanel>,
    models: Vec<AvailableModel>,
    groups: Vec<(String, Vec<AvailableModel>)>,
    query: String,
    selected: Option<IndexPath>,
    confirmed: Option<ModelIdentity>,
    empty: String,
    enabled: bool,
}
impl ModelDelegate {
    fn filter(&mut self) {
        let mut groups = BTreeMap::<String, Vec<AvailableModel>>::new();
        let query = self.query.to_lowercase();
        for m in &self.models {
            if [&m.provider, &m.id, &m.name]
                .iter()
                .any(|v| v.to_lowercase().contains(&query))
            {
                groups
                    .entry(m.provider.clone())
                    .or_default()
                    .push(m.clone());
            }
        }
        self.groups = groups.into_iter().collect();
    }
}
impl ListDelegate for ModelDelegate {
    type Item = ListItem;
    fn perform_search(
        &mut self,
        query: &str,
        _: &mut Window,
        cx: &mut Context<ModelList>,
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
        self.groups.get(section).map_or(0, |g| g.1.len())
    }
    fn render_section_header(
        &mut self,
        section: usize,
        _: &mut Window,
        cx: &mut Context<ModelList>,
    ) -> Option<impl IntoElement> {
        let tokens = MaterialTokens::current(cx);
        self.groups.get(section).map(|g| {
            div()
                .px(theme::spacing::MD)
                .py(theme::spacing::XS)
                .text_size(theme::typography::LABEL_SMALL.size)
                .line_height(theme::typography::LABEL_SMALL.line_height)
                .text_color(tokens.on_surface_variant)
                .child(g.0.clone())
        })
    }
    fn render_item(
        &mut self,
        ix: IndexPath,
        window: &mut Window,
        cx: &mut Context<ModelList>,
    ) -> Option<ListItem> {
        let tokens = MaterialTokens::current(cx);
        let m = self.groups.get(ix.section)?.1.get(ix.row)?;
        let pair = m.identity();
        let confirmed = self.confirmed.as_ref() == Some(&pair);
        let weak = self.owner.clone();
        let enabled = self.enabled;
        Some(
            ListItem::new(SharedString::from(format!(
                "session-model-option-{}-{}-{}",
                m.provider.len(),
                m.provider,
                m.id
            )))
            .role(gpui_kit::Role::ListBoxOption)
            .aria_label(format!("{} / {} ({})", m.provider, m.name, m.id))
            .aria_selected(confirmed)
            .check_icon(super::IconName::Check)
            .confirmed(confirmed)
            .disabled(!self.enabled)
            .px(theme::spacing::MD)
            .py(theme::spacing::SM)
            .rounded(theme::shape::ROW)
            .when(confirmed, |row| row.bg(tokens.primary_container))
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                if enabled {
                    let _ = weak.update(cx, |p, cx| {
                        p.confirm_setting(SettingsIntent::Model(pair.clone()), window, cx)
                    });
                }
            })
            .child(
                div()
                    .v_flex()
                    .w_full()
                    .min_w_0()
                    // Kit's inner full-width wrapper needs a bounded text column
                    // to retain the check slot and row inset for long names.
                    .max_w(
                        model_popup_width(window)
                            - theme::spacing::SM
                            - theme::spacing::MD * 2.
                            - theme::spacing::XL,
                    )
                    .child(
                        div()
                            .text_sm()
                            .line_height(theme::typography::BODY_SMALL.line_height)
                            .text_color(if enabled {
                                tokens.on_surface
                            } else {
                                tokens.on_surface_variant
                            })
                            .truncate()
                            .child(m.name.clone()),
                    )
                    .child(
                        div()
                            .text_size(theme::typography::LABEL_SMALL.size)
                            .line_height(theme::typography::LABEL_SMALL.line_height)
                            .text_color(tokens.on_surface_variant)
                            .truncate()
                            .child(m.id.clone()),
                    ),
            ),
        )
    }
    fn render_empty(&mut self, _: &mut Window, cx: &mut Context<ModelList>) -> impl IntoElement {
        div()
            .px(theme::spacing::MD)
            .py(theme::spacing::SM)
            .text_sm()
            .line_height(theme::typography::BODY_SMALL.line_height)
            .text_color(MaterialTokens::current(cx).on_surface_variant)
            .child(self.empty.clone())
    }
    fn set_selected_index(
        &mut self,
        ix: Option<IndexPath>,
        _: &mut Window,
        _: &mut Context<ModelList>,
    ) {
        self.selected = ix;
    }
    fn confirm(&mut self, _: bool, window: &mut Window, cx: &mut Context<ModelList>) {
        if !self.enabled {
            return;
        }
        let pair = self
            .selected
            .and_then(|i| self.groups.get(i.section)?.1.get(i.row))
            .map(|m| m.identity());
        if let Some(pair) = pair {
            let _ = self.owner.update(cx, |p, cx| {
                p.confirm_setting(SettingsIntent::Model(pair), window, cx)
            });
        }
    }
    fn cancel(&mut self, window: &mut Window, cx: &mut Context<ModelList>) {
        cx.stop_propagation();
        let _ = self.owner.update(cx, |p, cx| {
            p.model_open = false;
            p.clear_model_search_later(window, cx);
            p.model_trigger_focus.focus(window, cx);
            cx.notify();
        });
    }
}

pub(super) fn new_model_list(
    owner: WeakEntity<SessionPanel>,
    window: &mut Window,
    cx: &mut Context<SessionPanel>,
) -> Entity<ModelList> {
    cx.new(|cx| {
        ListState::new(
            ModelDelegate {
                owner,
                models: vec![],
                groups: vec![],
                query: String::new(),
                selected: None,
                confirmed: None,
                empty: String::new(),
                enabled: true,
            },
            window,
            cx,
        )
        .searchable(true)
    })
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
    fn thinking_eligible(&self, cx: &App) -> bool {
        let r = self.resource.read(cx);
        matches!(r.close_phase(), crate::sessions::ClosePhase::Open)
            && !r.workspace_switch_prepared()
            && r.settings.operation.is_none()
            && !r.settings.catalog_loading
            && !r.settings.failure.as_ref().is_some_and(|f| {
                matches!(
                    f.kind,
                    SettingsFailureKind::Sync | SettingsFailureKind::UnknownOutcome
                )
            })
    }
    fn thinking_available(&self, cx: &App) -> bool {
        let settings = &self.resource.read(cx).settings;
        self.thinking_eligible(cx)
            && settings.levels.iter().any(ThinkingLevel::is_known)
            && settings.levels_model.as_ref().is_some_and(|pair| {
                settings
                    .displayed()
                    .and_then(|s| s.model.as_ref())
                    .is_some_and(|m| {
                        pair.provider == m.provider
                            && pair.id == m.id
                            && (m.reasoning || settings.levels != [ThinkingLevel::Off])
                    })
            })
    }
    fn change_thinking_open(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !open {
            self.close_thinking_popup(window, cx);
            return;
        }
        if self.thinking_open || !self.thinking_available(cx) {
            return;
        }
        let settings = &self.resource.read(cx).settings;
        let selected = settings.displayed().and_then(|s| s.thinking_level.clone());
        let choices: Vec<_> = settings
            .levels
            .iter()
            .map(|l| (l.clone(), self.thinking_label(l)))
            .collect();
        let weak = cx.weak_entity();
        let menu = PopupMenu::build(window, cx, move |mut menu, _, _| {
            for (choice, caption) in choices {
                let owner = weak.clone();
                menu = menu.item(
                    PopupMenuItem::new(caption)
                        .checked(selected.as_ref() == Some(&choice))
                        .disabled(!choice.is_known())
                        .on_click(move |_, window, cx| {
                            let _ = owner.update(cx, |p, cx| {
                                p.confirm_setting(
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
                let _ = weak.update(cx, |p, cx| p.close_thinking_popup(window, cx));
            },
        ));
        self.model_open = false;
        self.clear_model_search_later(window, cx);
        self.thinking_open = true;
        menu.focus_handle(cx).focus(window, cx);
        self.thinking_menu = Some(menu);
        cx.notify();
    }
    fn clear_model_search_later(&self, window: &mut Window, cx: &mut Context<Self>) {
        let weak = cx.weak_entity();
        window.defer(cx, move |window, cx| {
            let _ = weak.update(cx, |p, cx| {
                if !p.model_open {
                    p.model_list.update(cx, |l, cx| l.set_query("", window, cx));
                }
            });
        });
    }
    fn change_model_open(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.model_open = open;
        self.close_thinking_popup(window, cx);
        if open {
            self.model_list
                .update(cx, |l, cx| l.set_query("", window, cx));
            self.sync_model_choices(window, cx);
            self.send_setting_intent(SettingsIntent::Refresh, cx);
        } else {
            self.clear_model_search_later(window, cx);
        }
        cx.notify();
    }
    pub(super) fn thinking_label(&self, level: &ThinkingLevel) -> String {
        self.text(match level {
            ThinkingLevel::Off => MessageId::SessionThinkingOff,
            ThinkingLevel::Minimal => MessageId::SessionThinkingMinimal,
            ThinkingLevel::Low => MessageId::SessionThinkingLow,
            ThinkingLevel::Medium => MessageId::SessionThinkingMedium,
            ThinkingLevel::High => MessageId::SessionThinkingHigh,
            ThinkingLevel::Xhigh => MessageId::SessionThinkingXhigh,
            ThinkingLevel::Max => MessageId::SessionThinkingMax,
            ThinkingLevel::Unknown(value) => {
                return format!("{}: {value}", self.text(MessageId::SessionThinkingUnknown));
            }
        })
    }
    fn send_setting_intent(&self, intent: SettingsIntent, cx: &mut App) {
        if let Some(sink) = self.settings_sink.clone() {
            sink(&self.session_id, intent, cx);
        }
    }
    /// Re-runs the failed model-discovery read from a Stream diagnostic row.
    ///
    /// This reuses the model popover's `SettingsIntent::Refresh` path, so the
    /// controller keeps ownership of eligibility, busy suppression and the
    /// originating session identity.
    pub(super) fn retry_model_discovery(&mut self, cx: &mut App) {
        self.send_setting_intent(SettingsIntent::Refresh, cx);
    }
    fn settings_eligible(&self, cx: &App) -> bool {
        let r = self.resource.read(cx);
        matches!(r.conversation().phase, super::ConversationPhase::Settled)
            && matches!(r.close_phase(), crate::sessions::ClosePhase::Open)
            && !r.workspace_switch_prepared()
            && r.settings.operation.is_none()
            && !r.settings.catalog_loading
            && !r.settings.failure.as_ref().is_some_and(|f| {
                matches!(
                    f.kind,
                    SettingsFailureKind::Sync | SettingsFailureKind::UnknownOutcome
                )
            })
    }
    fn confirm_setting(
        &mut self,
        intent: SettingsIntent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let eligible = match &intent {
            SettingsIntent::Thinking(_) => self.thinking_eligible(cx),
            _ => self.settings_eligible(cx),
        };
        if eligible {
            self.send_setting_intent(intent, cx);
        } else {
            self.resource.update(cx, |r, cx| {
                if r.settings.operation.is_none()
                    && !r.settings.failure.as_ref().is_some_and(|f| {
                        matches!(
                            f.kind,
                            SettingsFailureKind::Sync | SettingsFailureKind::UnknownOutcome
                        )
                    })
                {
                    r.settings
                        .fail(SettingsFailureKind::Busy, "Wait until the session settles");
                }
                cx.notify();
            });
        }
        self.model_open = false;
        self.clear_model_search_later(window, cx);
        self.thinking_open = false;
        self.composer.read(cx).focus_handle(cx).focus(window, cx);
        cx.notify();
    }
    pub(super) fn sync_model_choices(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let enabled = self.settings_eligible(cx);
        if self.thinking_open && !self.thinking_available(cx) {
            self.close_thinking_popup(window, cx);
        }
        let settings = &self.resource.read(cx).settings;
        let confirmed = settings
            .displayed()
            .and_then(|s| s.model.as_ref())
            .map(|m| m.identity());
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
    pub(super) fn render_model_control(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = &self.resource.read(cx).settings;
        let value = if let Some(state) = settings.displayed().filter(|s| s.model.is_some()) {
            state
                .model
                .as_ref()
                .map(|m| format!("{} / {}", m.provider, m.name))
                .unwrap_or_else(|| self.text(MessageId::SessionModelUnavailable))
        } else if let Some(model) = settings.recorded_model() {
            format!("{} / {}", model.provider, model.id)
        } else {
            let c = self.resource.read(cx).conversation();
            match (&c.current_provider, &c.current_model) {
                (Some(p), Some(m)) => format!("{p} / {m}"),
                _ => self.text(MessageId::SessionModelUnavailable),
            }
        };
        let label = self.locale.tr(
            MessageId::SessionModelSelect,
            &[("model", UiValue::Text(value.clone()))],
        );
        let list = self.model_list.clone();
        let search = self.text(MessageId::SessionModelSearch);
        let loading = settings.catalog_loading;
        let error = settings.catalog_error.clone();
        let loading_text = self.text(MessageId::SessionSettingsLoading);
        let retry = self.text(MessageId::SessionSettingsRetry);
        let busy = !matches!(
            self.resource.read(cx).conversation().phase,
            super::ConversationPhase::Settled
        );
        let busy_text = self.text(MessageId::SessionSettingsBusy);
        let weak = cx.weak_entity();
        let retry_weak = weak.clone();
        let keyboard_weak = weak.clone();
        let popover = Popover::new("session-model-popover")
            .p(theme::spacing::XS)
            .anchor(Anchor::BottomLeft)
            .open(self.model_open)
            .track_focus(&list.read(cx).focus_handle(cx))
            .trigger(
                Button::new("session-model-context")
                    .custom(setting_trigger_variant(cx))
                    .small()
                    .label(value.clone())
                    .tooltip(value)
                    .accessibility_label(label.clone())
                    .max_w(px(180.))
                    .overflow_hidden(),
            )
            .on_open_change(move |open, window, cx| {
                let _ = weak.update(cx, |p, cx| {
                    p.change_model_open(*open, window, cx);
                });
            })
            .content(move |_, window, cx| {
                let tokens = MaterialTokens::current(cx);
                let viewport = window.viewport_size();
                let popup_width = model_popup_width(window);
                let list_height = px(240.).min((viewport.height - px(96.)).max(px(64.)));
                div()
                    .id("session-model-popup")
                    .test_support()
                    .w(popup_width)
                    .max_h((viewport.height - px(32.)).max(px(96.)))
                    .text_sm()
                    .line_height(theme::typography::BODY_SMALL.line_height)
                    .text_color(tokens.on_surface_variant)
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
                        div()
                            .px(theme::spacing::MD)
                            .py(theme::spacing::SM)
                            .text_color(tokens.error)
                            .child(error.clone())
                            .child(
                                Button::new("session-model-retry")
                                    .label(retry.clone())
                                    .on_click({
                                        let weak = retry_weak.clone();
                                        move |_, _, cx| {
                                            let _ = weak.update(cx, |p, cx| {
                                                p.send_setting_intent(SettingsIntent::Refresh, cx)
                                            });
                                        }
                                    }),
                            )
                            .into_any_element()
                    } else {
                        List::new(&list)
                            .search_placeholder(search.clone())
                            .px(theme::spacing::XS)
                            .py(theme::spacing::XS)
                            .h(list_height)
                            .into_any_element()
                    })
            });
        // Kit Button retains an internal focus handle. This dispatch node owns
        // the handle used by Escape and reuses the kit's Popover keys.
        div()
            .id("session-model-trigger-focus")
            .role(gpui_kit::Role::Button)
            .aria_label(label)
            .aria_expanded(self.model_open)
            .track_focus(&self.model_trigger_focus)
            .key_context("Popover")
            .on_action(move |_: &gpui_kit::base::actions::Confirm, window, cx| {
                cx.stop_propagation();
                let _ = keyboard_weak
                    .update(cx, |p, cx| p.change_model_open(!p.model_open, window, cx));
            })
            .child(popover)
    }
    pub(super) fn render_thinking_control(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = &self.resource.read(cx).settings;
        let level = settings
            .displayed()
            .and_then(|s| s.thinking_level.clone())
            .or_else(|| {
                settings
                    .displayed()
                    .and_then(|s| s.thinking_level.as_ref())
                    .is_none()
                    .then(|| {
                        self.resource
                            .read(cx)
                            .conversation()
                            .current_thinking_level
                            .clone()
                    })
                    .flatten()
                    .map(ThinkingLevel::from)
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
            .and_then(|s| s.model.as_ref())
            .is_some_and(|m| !m.reasoning)
            && settings.levels == [ThinkingLevel::Off];
        let disabled = !self.thinking_available(cx);
        let weak = cx.weak_entity();
        let keyboard = weak.clone();
        let cancel = weak.clone();
        let menu = self.thinking_menu.clone();
        let menu_focus = menu.as_ref().map(|m| m.focus_handle(cx));
        let busy = self.resource.read(cx).settings.operation.is_some();
        let popover = Popover::new("session-thinking-popover")
            .appearance(false)
            .anchor(Anchor::BottomLeft)
            .open(self.thinking_open)
            .overlay_closable(false)
            .trigger(
                Button::new("session-thinking-level")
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
                let _ = weak.update(cx, |p, cx| p.change_thinking_open(*open, window, cx));
            })
            .content(move |_, _, _| {
                menu.as_ref()
                    .map(|m| m.clone().into_any_element())
                    .unwrap_or_else(|| div().into_any_element())
            });
        let popover = if let Some(focus) = menu_focus {
            popover.track_focus(&focus)
        } else {
            popover
        };
        div()
            .id("session-thinking-trigger-focus")
            .role(gpui_kit::Role::Button)
            .aria_label(label)
            .aria_expanded(self.thinking_open)
            .track_focus(&self.thinking_trigger_focus)
            .key_context("Popover")
            .capture_action(move |_: &gpui_kit::base::actions::Cancel, window, cx| {
                let _ = cancel.update(cx, |p, cx| {
                    if p.thinking_open {
                        cx.stop_propagation();
                        p.close_thinking_popup(window, cx);
                        p.thinking_trigger_focus.focus(window, cx);
                    }
                });
            })
            .on_action(move |_: &gpui_kit::base::actions::Confirm, window, cx| {
                cx.stop_propagation();
                let _ = keyboard.update(cx, |p, cx| {
                    p.change_thinking_open(!p.thinking_open, window, cx)
                });
            })
            .child(popover)
    }

    /// Context-window ring for the composer toolbar.
    ///
    /// The percent is the latest response's prompt tokens over the selected
    /// model's `contextWindow`. It stays hidden until both values are known.
    /// The ring color steps primary to warning to error at 75% and 90%.
    pub(super) fn render_context_control(&self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let Some(used) = self.resource.read(cx).conversation().context_tokens else {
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
                // M3 rich tooltip: 12 dp corner and padding around a title /
                // supporting-text stack.
                .rounded(px(12.))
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

    /// Context window of the selected model, falling back to the live session's
    /// provider and model when the settings snapshot has no confirmed model.
    fn context_window(&self, cx: &App) -> Option<u64> {
        let resource = self.resource.read(cx);
        let settings = &resource.settings;
        let model = settings
            .displayed()
            .and_then(|s| s.model.as_ref())
            .or_else(|| {
                let conversation = resource.conversation();
                let provider = conversation.current_provider.as_deref()?;
                let id = conversation.current_model.as_deref()?;
                settings
                    .models
                    .iter()
                    .find(|model| model.provider == provider && model.id == id)
            })?;
        model
            .metadata
            .get("contextWindow")
            .and_then(serde_json::Value::as_u64)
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
