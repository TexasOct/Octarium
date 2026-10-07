use super::{
    App, Button, Context, Entity, Focusable, IntoElement, MessageId, SessionPanel, Window, div, px,
};
use crate::i18n::message::UiValue;
use crate::pi::protocol::{AvailableModel, ModelIdentity, ThinkingLevel};
use crate::sessions::resource::settings::{SettingsFailureKind, SettingsIntent, SettingsStage};
use crate::theme::{self, MaterialTokens};
use crate::ui::components::controls::compact_outline;
use gpui_kit::StatefulInteractiveElement as _;
use gpui_kit::assets::IconName;
use gpui_kit::component::Disableable as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::list::{List, ListDelegate, ListItem, ListState};
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::{Icon, IndexPath, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{Anchor, AppContext as _, SharedString, Task, WeakEntity};
use gpui_kit::{InteractiveElement as _, ParentElement as _, Styled as _, TestSupportExt as _};
use std::collections::BTreeMap;

fn model_popup_width(window: &Window) -> gpui_kit::Pixels {
    px(280.).min((window.viewport_size().width - theme::spacing::XXL).max(px(120.)))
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
    fn thinking_available(&self, cx: &App) -> bool {
        let settings = &self.resource.read(cx).settings;
        self.settings_eligible(cx)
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
    fn settings_eligible(&self, cx: &App) -> bool {
        let r = self.resource.read(cx);
        matches!(r.conversation().phase, super::ConversationPhase::Settled)
            && matches!(r.close_phase(), crate::sessions::resource::ClosePhase::Open)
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
        if self.settings_eligible(cx) {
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
                    .ghost()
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
        let busy = !matches!(
            self.resource.read(cx).conversation().phase,
            super::ConversationPhase::Settled
        );
        let popover = Popover::new("session-thinking-popover")
            .appearance(false)
            .anchor(Anchor::BottomLeft)
            .open(self.thinking_open)
            .overlay_closable(false)
            .trigger(
                Button::new("session-thinking-level")
                    .ghost()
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
    pub(super) fn render_settings_status(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = &self.resource.read(cx).settings;
        let pending = settings.operation.is_some();
        let failed = !pending && settings.failure.is_some();
        let tokens = MaterialTokens::current(cx);
        let message = settings
            .operation
            .as_ref()
            .map(|op| {
                self.text(match op.stage {
                    SettingsStage::Loading => MessageId::SessionSettingsLoading,
                    SettingsStage::Setting => MessageId::SessionSettingsChanging,
                    SettingsStage::Synchronizing => MessageId::SessionSettingsSynchronizing,
                })
            })
            .or_else(|| {
                settings.failure.as_ref().map(|f| {
                    self.text(match f.kind {
                        SettingsFailureKind::Read => MessageId::SessionSettingsReadFailed,
                        SettingsFailureKind::Rejected => MessageId::SessionSettingsRejected,
                        SettingsFailureKind::Sync => MessageId::SessionSettingsSyncFailed,
                        SettingsFailureKind::UnknownOutcome => {
                            MessageId::SessionSettingsUnknownOutcome
                        }
                        SettingsFailureKind::Busy => MessageId::SessionSettingsBusy,
                    })
                })
            });
        let weak = cx.weak_entity();
        div()
            .id("session-settings-status")
            .role(if failed {
                gpui_kit::Role::Alert
            } else {
                gpui_kit::Role::Status
            })
            .aria_label(message.clone().unwrap_or_default())
            .test_support()
            .h_flex()
            .w_full()
            .min_w_0()
            .items_center()
            .gap(theme::spacing::SM)
            .when(message.is_some(), |row| {
                row.px(theme::spacing::MD).pb(theme::spacing::SM)
            })
            .when_some(message, |row, message| {
                row.child(
                    div()
                        .h_flex()
                        .flex_1()
                        .min_w_0()
                        .items_center()
                        .gap(theme::spacing::SM)
                        .text_size(theme::typography::LABEL_SMALL.size)
                        .line_height(theme::typography::LABEL_SMALL.line_height)
                        .text_color(if failed {
                            tokens.error
                        } else {
                            tokens.on_surface_variant
                        })
                        .when(failed, |message| {
                            message.child(
                                div()
                                    .id("session-settings-error-icon")
                                    .test_support()
                                    .flex_shrink_0()
                                    .child(Icon::new(IconName::CircleX).small()),
                            )
                        })
                        .child(
                            div()
                                .id("session-settings-message")
                                .test_support()
                                .aria_label(message.clone())
                                .flex_1()
                                .min_w_0()
                                .child(message),
                        ),
                )
            })
            .children(settings.failure.as_ref().map(|failure| {
                compact_outline("session-settings-retry")
                    .icon(IconName::RefreshCw)
                    .label(self.text(MessageId::SessionSettingsRetry))
                    .accessibility_label(self.text(MessageId::SessionSettingsRetry))
                    .tooltip(failure.detail.clone())
                    .disabled(pending)
                    .on_click(move |_, _, cx| {
                        let _ = weak
                            .update(cx, |p, cx| p.send_setting_intent(SettingsIntent::Retry, cx));
                    })
            }))
    }
}
