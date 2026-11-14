//! Advertised Model/Thinking in the toolbar, Agent in the composer's reading
//! footer; connection in the bounded shelf. Agent, Model and Thinking share one
//! menu component; only the agent choice's submission and gate come from the
//! app, through [`AgentActions`].
use nsh_base::menu;
use nsh_core::{AccessibilityRole, prelude::*};
use octarium_api::{
    commands::SettingsIntent,
    snapshots::{SettingAction, SettingChoice, SettingConnection, SettingControl},
};
use octarium_i18n::message::{MessageId, UiValue};
use octarium_ui_theme::style::{self, ColorRole, ModernStyled, dimension, space, typography};

use super::{AgentActions, Translations, tr};
use crate::{
    composer::state::{Composer, ComposerModel},
    controller::{AgentTarget, SettingsInput, SettingsSlot, SettingsSubmission},
};

mod search;

use search::ModelSearch;

type ChoiceGroup = (String, Option<String>, Vec<(usize, SettingChoice)>);

#[derive(Clone, PartialEq, Eq)]
enum Slot {
    Agent,
    Model,
    Thinking,
}
#[derive(Clone, PartialEq, Eq)]
struct MenuScope {
    target: AgentTarget,
    control: SettingControl,
    slot: Slot,
}

pub(super) fn session_controls<M: ComposerModel>(
    state: Composer<M>,
    copy: Translations,
    feedback: Memo<String>,
) -> impl IntoElement {
    view()
        .flex_row()
        .flex_wrap()
        .gap(px(space::XS))
        .min_w_0()
        .child(connection_rows(state, copy))
        .child(
            text(move || feedback.get())
                .modern_type(typography::COMPOSER_HINT)
                .text_color(style::color(ColorRole::Muted))
                .style_when(move || feedback.with(String::is_empty), |s| s.hidden()),
        )
}

/// The Agent selector alone: one small control in the composer's reading footer,
/// beside the app's jump-to-latest control, so neither covers a transcript row.
pub(super) fn agent_selector<M: ComposerModel>(
    state: Composer<M>,
    actions: AgentActions,
    copy: Translations,
) -> impl IntoElement {
    let rows = state.clone();
    each(
        move || {
            rows.current()
                .get()
                .and_then(|row| {
                    Some(MenuScope {
                        target: row.agent.target?,
                        control: row.agent.control?,
                        slot: Slot::Agent,
                    })
                })
                .into_iter()
                .collect::<Vec<_>>()
        },
        |_| 0_u8,
        move |scope, _| selector(state.clone(), actions.clone(), scope, copy),
    )
}

/// Real advertised controls only. Agent creation lives in the reading footer,
/// where its new-session explanation is not confused with changing the model.
pub(super) fn toolbar<M: ComposerModel>(
    state: Composer<M>,
    actions: AgentActions,
    copy: Translations,
) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .min_w(px(0.0))
        .flex_shrink(1.0)
        .gap(px(dimension::COMPOSER_TOOLBAR_GAP))
        .child(selector_rows(state, actions, false, copy))
}

pub(super) fn settings_feedback<M: ComposerModel>(
    state: Composer<M>,
    copy: Translations,
) -> Memo<String> {
    computed(move || {
        let Some(row) = state.current().get() else {
            return String::new();
        };
        if !row.session_settings.status.is_empty() {
            return row.session_settings.status;
        }
        let mut messages = Vec::new();
        let loading = row
            .session_settings
            .model
            .as_ref()
            .is_some_and(|control| control.loading)
            || row
                .session_settings
                .thinking
                .as_ref()
                .is_some_and(|control| control.loading);
        for control in [row.session_settings.model, row.session_settings.thinking]
            .into_iter()
            .flatten()
        {
            let message = if let Some(error) = control.error {
                error
            } else if loading {
                String::new()
            } else if !control.enabled {
                tr(copy, MessageId::CoreUnavailable, &[])
            } else {
                String::new()
            };
            if !message.is_empty() && !messages.contains(&message) {
                messages.push(message);
            }
        }
        messages.join("\n")
    })
}

fn selector_rows<M: ComposerModel>(
    state: Composer<M>,
    actions: AgentActions,
    agent: bool,
    copy: Translations,
) -> impl IntoElement {
    let rows = state.clone();
    each(
        move || {
            rows.current()
                .get()
                .map(|row| {
                    let mut slots = Vec::new();
                    if agent
                        && let Some((target, control)) = row.agent.target.zip(row.agent.control)
                    {
                        slots.push(MenuScope {
                            target,
                            control,
                            slot: Slot::Agent,
                        });
                    }
                    if !agent && let Some(target) = row.session_settings.target {
                        let loading = row
                            .session_settings
                            .model
                            .as_ref()
                            .is_some_and(|control| control.loading);
                        if let Some(control) = row.session_settings.model {
                            slots.push(MenuScope {
                                target: target.clone(),
                                control,
                                slot: Slot::Model,
                            });
                        }
                        if let Some(mut control) = row.session_settings.thinking {
                            control.loading |= loading;
                            slots.push(MenuScope {
                                target,
                                control,
                                slot: Slot::Thinking,
                            });
                        }
                    }
                    slots
                })
                .unwrap_or_default()
        },
        |scope| match scope.slot {
            Slot::Agent => 0_u8,
            Slot::Model => 1,
            Slot::Thinking => 2,
        },
        move |scope, _| selector(state.clone(), actions.clone(), scope, copy),
    )
}

#[derive(Clone, PartialEq, Eq)]
struct ConnectionScope {
    target: AgentTarget,
    control: SettingConnection,
}
impl ConnectionScope {
    fn submission(&self) -> SettingsSubmission {
        SettingsSubmission {
            target: self.target.clone(),
            input: SettingsInput::Connect(self.control.clone()),
            submission: 0,
        }
    }
}

fn connection_rows<M: ComposerModel>(state: Composer<M>, copy: Translations) -> impl IntoElement {
    let rows = state.clone();
    each(
        move || {
            rows.current()
                .get()
                .and_then(|row| {
                    Some(ConnectionScope {
                        target: row.session_settings.target?,
                        control: row.session_settings.connect?,
                    })
                })
                .into_iter()
                .collect::<Vec<_>>()
        },
        |scope| {
            let target = &scope.target;
            (
                target.service.clone(),
                target.session.clone(),
                target.incarnation,
                target.generation,
                target.connection,
                target.project.clone(),
            )
        },
        move |scope, _| {
            // Same-key rows retain one session authority while ordinary revisions and
            // advertisements update. Capture the full immutable intent at activation,
            // never retarget a queued intent or infer an action from its label.
            let disabled = state.clone();
            let press = state.clone();
            let status = state.clone();
            view()
                .gap(px(space::XXS))
                .child(
                    style::row()
                        .accessibility_state(move || AccessibilityState {
                            disabled: scope.get().control.loading,
                            ..AccessibilityState::default()
                        })
                        .role(AccessibilityRole::Button)
                        .w(auto())
                        .disabled(move || {
                            disabled.session_settings_disabled(&scope.get().submission())
                        })
                        .on_press(move || {
                            press.session_settings(scope.get_untracked().submission())
                        })
                        .child(
                            text(move || match scope.get().control.action {
                                SettingAction::Settings(SettingsIntent::Retry) => {
                                    tr(copy, MessageId::ComposerRetryConnection, &[])
                                }
                                _ => tr(copy, MessageId::SessionSettingsConnect, &[]),
                            })
                            .modern_type(typography::UI)
                            .text_color(style::color(ColorRole::Body)),
                        ),
                )
                .child(
                    text(move || {
                        let captured = scope.get();
                        let original = status
                            .current()
                            .get()
                            .filter(|row| {
                                row.session_settings.target.as_ref() == Some(&captured.target)
                            })
                            .map(|row| row.session_settings.status)
                            .unwrap_or_default();
                        let advertised = if captured.control.loading {
                            tr(copy, MessageId::ComposerWaitingConnection, &[])
                        } else {
                            captured.control.error.clone().unwrap_or_default()
                        };
                        if original.is_empty() {
                            advertised
                        } else if advertised.is_empty() {
                            original
                        } else {
                            format!("{original} {advertised}")
                        }
                    })
                    .modern_type(typography::SECONDARY)
                    .text_color(style::color(ColorRole::Muted)),
                )
        },
    )
}

fn selector<M: ComposerModel>(
    state: Composer<M>,
    actions: AgentActions,
    scope: ReadSignal<MenuScope>,
    copy: Translations,
) -> impl IntoElement {
    let open = signal(false);
    let content_height = signal(None::<f32>);
    let label_scope = scope;
    let items_state = state.clone();
    let items_actions = actions;
    let status_state = state.clone();
    let status = computed(move || {
        let scope = scope.get();
        let status = status_state
            .current()
            .get()
            .map(|row| match scope.slot {
                Slot::Agent => row.agent.status,
                _ => row.session_settings.status,
            })
            .unwrap_or_default();
        if !status.is_empty() {
            status
        } else if let Some(error) = scope.control.error {
            error
        } else if scope.control.loading {
            tr(copy, MessageId::ComposerLoadingChoices, &[])
        } else if !scope.control.enabled {
            tr(copy, MessageId::CoreUnavailable, &[])
        } else {
            String::new()
        }
    });
    view()
        .min_w(px(0.0))
        .gap(px(space::XXS))
        .child(
            picker_menu(move || scope.get().slot == Slot::Thinking, content_height)
                .open(move || Some(open.get() && !scope.get().control.loading))
                .on_open_change(move |event: &nsh_base::MenuEvent| {
                    if let nsh_base::MenuEvent::OpenChange(value, _) = event {
                        open.set(*value && !scope.get().control.loading);
                    }
                })
                .trigger(
                    style::row()
                        .accessibility_state(move || AccessibilityState {
                            disabled: scope.get().control.loading,
                            ..AccessibilityState::default()
                        })
                        .label(move || {
                            let scope = label_scope.get();
                            if scope.control.loading {
                                return tr(copy, MessageId::ComposerLoadingChoices, &[]);
                            }
                            match scope.slot {
                                Slot::Agent => tr(copy, MessageId::SessionAgentSelect, &[]),
                                Slot::Model => tr(
                                    copy,
                                    MessageId::SessionModelSelect,
                                    &[("model", UiValue::Text(scope.control.value))],
                                ),
                                Slot::Thinking => tr(
                                    copy,
                                    MessageId::SessionThinkingSelect,
                                    &[("level", UiValue::Text(scope.control.value))],
                                ),
                            }
                        })
                        .w(auto())
                        .flex_shrink(1.0)
                        .min_w(px(0.0))
                        .max_w(px(dimension::COMPOSER_PICKER_MAX))
                        .h(px(dimension::COMPOSER_ACTION))
                        .px(px(dimension::COMPOSER_PICKER_INSET_X))
                        .py(px(dimension::COMPOSER_PICKER_INSET_Y))
                        .gap(px(dimension::COMPOSER_PICKER_GAP))
                        .rounded(px(style::shape::CONTROL))
                        .bg(move || {
                            if open.get() {
                                style::color(ColorRole::Hover)
                            } else {
                                AdaptiveColor::TRANSPARENT
                            }
                        })
                        .child(when(
                            move || label_scope.get().slot == Slot::Thinking,
                            || {
                                style::icon("brain")
                                    .w(px(dimension::COMPOSER_THINKING_ICON))
                                    .h(px(dimension::COMPOSER_THINKING_ICON))
                                    .text_color(style::color(ColorRole::Muted))
                            },
                        ))
                        .child(
                            text(move || {
                                let scope = label_scope.get();
                                if scope.control.loading {
                                    tr(copy, MessageId::ComposerLoadingChoices, &[])
                                } else {
                                    scope.control.value
                                }
                            })
                            .min_w(px(0.0))
                            .truncate()
                            .modern_type(typography::COMPOSER_PICKER)
                            .text_color(style::color(ColorRole::Body)),
                        )
                        .child(
                            style::icon("chevron-down")
                                .style_when(move || scope.get().control.loading, |s| s.hidden())
                                .w(px(dimension::COMPOSER_PICKER_ICON))
                                .h(px(dimension::COMPOSER_PICKER_ICON)),
                        ),
                )
                .child(when(
                    move || open.get(),
                    move || {
                        // Snapshot the menu's original target and actions. Rows never borrow a
                        // later source.
                        let captured = scope.get();
                        let source = items_state.permission_source();
                        let state = items_state.clone();
                        let actions = items_actions.clone();
                        let search = (captured.slot == Slot::Model).then(ModelSearch::new);
                        let thinking_footer = captured.slot == Slot::Thinking;
                        // Keep original order and IDs when filtering advertisements.
                        let mut groups: Vec<ChoiceGroup> = Vec::new();
                        for (order, choice) in captured.control.choices.iter().enumerate() {
                            if let Some((_, group, choices)) = groups.last_mut()
                                && group == &choice.group
                            {
                                choices.push((order, choice.clone()));
                            } else {
                                groups.push((
                                    choice.id.clone(),
                                    choice.group.clone(),
                                    vec![(order, choice.clone())],
                                ));
                            }
                        }
                        let filtered_search = search.clone();
                        let row_search = search.clone();
                        let empty_search = search.clone();
                        let empty_choices = captured.control.choices.clone();
                        let mut list = picker_list(content_height);
                        if let Some(search) = &search {
                            list = list.child(search.input(copy));
                        }
                        let list = list.child(each(
                            move || {
                                groups
                                    .iter()
                                    .filter_map(|(id, label, choices)| {
                                        let choices: Vec<_> = choices
                                            .iter()
                                            .filter(|(_, choice)| {
                                                filtered_search
                                                    .as_ref()
                                                    .is_none_or(|search| search.matches(choice))
                                            })
                                            .cloned()
                                            .collect();
                                        (!choices.is_empty())
                                            .then(|| (id.clone(), label.clone(), choices))
                                    })
                                    .collect::<Vec<_>>()
                            },
                            |group| group.0.clone(),
                            move |group, _| {
                                let (_, label, _) = group.get_untracked();
                                let mut section = view()
                                    .role(AccessibilityRole::Group)
                                    .optional_label(label.clone().map(SharedString::from));
                                if let Some(label) = label {
                                    section = section.child(
                                        text(label)
                                            .modern_type(typography::PICKER_GROUP)
                                            .text_color(style::color(ColorRole::Quiet))
                                            .px(px(dimension::PICKER_GROUP_INSET_X))
                                            .pt(px(dimension::PICKER_GROUP_INSET_TOP))
                                            .pb(px(dimension::PICKER_GROUP_INSET_BOTTOM)),
                                    );
                                }
                                let captured = captured.clone();
                                let state = state.clone();
                                let actions = actions.clone();
                                let source = source.clone();
                                let row_search = row_search.clone();
                                section.child(each(
                                    move || group.get().2,
                                    |(_, choice)| choice.id.clone(),
                                    move |choice, _| {
                                        let (order, choice) = choice.get_untracked();
                                        let current = captured.clone();
                                        let disabled_state = state.clone();
                                        let press_state = state.clone();
                                        let disabled_actions = actions.clone();
                                        let press_actions = actions.clone();
                                        let disabled_choice = choice.clone();
                                        let selected = choice.selected;
                                        let label: SharedString = choice.label.clone().into();
                                        let aria_label =
                                            choice.aria_label.clone().map(SharedString::from);
                                        let thinking = current.slot == Slot::Thinking;
                                        let tooltip = choice
                                            .tooltip
                                            .clone()
                                            .filter(|value| !value.trim().is_empty())
                                            .or_else(|| {
                                                thinking
                                                    .then(|| choice.description.clone())
                                                    .flatten()
                                                    .filter(|value| !value.trim().is_empty())
                                            });
                                        let mut content = view()
                                            .flex_col()
                                            .flex_1()
                                            .min_w(px(0.0))
                                            .gap(px(2.25))
                                            .child(
                                                text(label)
                                                    .min_w(px(0.0))
                                                    .truncate()
                                                    .modern_type(typography::PICKER_OPTION)
                                                    .text_color(style::color(ColorRole::Text)),
                                            );
                                        if current.slot == Slot::Agent {
                                            content = content.child(
                                                text(move || {
                                                    tr(copy, MessageId::SessionAgentNewSession, &[])
                                                })
                                                .min_w(px(0.0))
                                                .truncate()
                                                .modern_type(typography::PICKER_DETAIL)
                                                .text_color(style::color(ColorRole::Muted)),
                                            );
                                        }
                                        if !thinking
                                            && let Some(description) = &choice.description
                                            && !description.trim().is_empty()
                                        {
                                            content = content.child(
                                                text(SharedString::from(description.clone()))
                                                    .min_w(px(0.0))
                                                    .truncate()
                                                    .modern_type(typography::PICKER_DETAIL)
                                                    .text_color(style::color(ColorRole::Muted)),
                                            );
                                        }
                                        if let Some(tooltip) = tooltip {
                                            content = content.tooltip(
                                                view()
                                                    .p(px(space::SM))
                                                    .rounded(px(style::shape::CONTROL))
                                                    .border(px(dimension::BORDER))
                                                    .border_color(style::color(ColorRole::Border))
                                                    .bg(style::color(ColorRole::Raised))
                                                    .child(
                                                        text(SharedString::from(tooltip))
                                                            .modern_type(typography::UI)
                                                            .text_color(style::color(
                                                                ColorRole::Text,
                                                            )),
                                                    )
                                                    .into_element(),
                                            );
                                        }
                                        let original_source = source.clone();
                                        let press_source = source.clone();
                                        let press_scope = current.clone();
                                        let item = element_ref();
                                        if let Some(search) = &row_search {
                                            let state = disabled_state.clone();
                                            let actions = disabled_actions.clone();
                                            let current = current.clone();
                                            let choice = disabled_choice.clone();
                                            let source = original_source.clone();
                                            search.register(order, item, move || {
                                                source.is_some()
                                                    && state.permission_source() == source
                                                    && !disabled(
                                                        &state, &actions, &current, &choice,
                                                    )
                                            });
                                        }
                                        picker_row_ref(selected, item)
                                            .role(Some(AccessibilityRole::MenuItemRadio))
                                            .accessibility_label(aria_label)
                                            .checked(Some(selected))
                                            .disabled(move || {
                                                original_source.is_none()
                                                    || disabled_state.permission_source()
                                                        != original_source
                                                    || disabled(
                                                        &disabled_state,
                                                        &disabled_actions,
                                                        &current,
                                                        &disabled_choice,
                                                    )
                                            })
                                            .on_select(move || {
                                                if press_source.is_none()
                                                    || press_state.permission_source()
                                                        != press_source
                                                    || disabled(
                                                        &press_state,
                                                        &press_actions,
                                                        &press_scope,
                                                        &choice,
                                                    )
                                                {
                                                    return;
                                                }
                                                match press_scope.slot {
                                                    Slot::Agent => {
                                                        (press_actions.create)(choice.clone())
                                                    }
                                                    Slot::Model | Slot::Thinking => press_state
                                                        .session_settings(submission(
                                                            &press_scope,
                                                            &choice,
                                                        )),
                                                }
                                            })
                                            .child(content)
                                    },
                                ))
                            },
                        ));
                        if search.is_some() {
                            list.child(when(
                                move || {
                                    empty_choices.iter().all(|choice| {
                                        empty_search
                                            .as_ref()
                                            .is_some_and(|search| !search.matches(choice))
                                    })
                                },
                                move || {
                                    text(move || tr(copy, MessageId::SessionModelsNoMatch, &[]))
                                        .modern_type(typography::PICKER_DETAIL)
                                        .text_color(style::color(ColorRole::Muted))
                                        .p(px(space::SM))
                                },
                            ))
                            .child(ModelSearch::footer(copy))
                        } else if thinking_footer {
                            list.child(ModelSearch::footer(copy))
                        } else {
                            list
                        }
                    },
                )),
        )
        .child(
            text(move || status.get())
                .modern_type(typography::COMPOSER_HINT)
                .text_color(style::color(ColorRole::Muted))
                // An empty text node still has a line box. It must not enlarge
                // the selector inside the fixed-height, centered reading chip.
                .style_when(
                    move || scope.get().slot != Slot::Agent || status.with(String::is_empty),
                    |s| s.hidden(),
                ),
        )
}
fn picker_menu(
    thinking: impl Fn() -> bool + Copy + 'static,
    content_height: Signal<Option<f32>>,
) -> nsh_base::MenuElement {
    menu().popup_style(move |s| {
        s.modern_overlay_card()
            .w(move || {
                px(if thinking() {
                    dimension::COMPOSER_THINKING_POPUP
                } else {
                    dimension::COMPOSER_POPUP_MAX
                }
                .min((window().width.0 - dimension::COMPOSER_POPUP_VIEWPORT_INSET).max(0.0)))
            })
            // Menu applies its own max-height for available window space after
            // this recipe. Bind the actual height instead, using the natural
            // list measurement so short inventories do not leave empty space.
            .h(move || -> nsh_core::geometry::Length {
                match content_height.get() {
                    Some(height) => px((height
                        + 2.0 * (dimension::COMPOSER_POPUP_INSET + dimension::BORDER))
                        .min(
                            dimension::COMPOSER_POPUP_MAX_HEIGHT
                                .min(window().height.0 * dimension::COMPOSER_POPUP_HEIGHT_FRACTION),
                        ))
                    .into(),
                    None => auto(),
                }
            })
            .p(px(dimension::COMPOSER_POPUP_INSET))
            .rounded(px(style::shape::CONTROL))
            .bg(style::color(ColorRole::Overlay))
    })
}

fn picker_list(content_height: Signal<Option<f32>>) -> nsh_core::element::View {
    // Menu owns the only scrolling boundary and reveals keyboard focus in it.
    // A second Scroll here clips the focused option without participating in
    // Menu's offset bookkeeping. Measure this non-shrinking list, not the
    // constrained popup, so layout cannot feed its own clipped height back in.
    view()
        .flex_col()
        .flex_none()
        .on_layout(move |bounds: &nsh_core::Bounds<nsh_core::Points>| {
            let height = bounds.size.height.0;
            if height.is_finite() && height >= 0.0 {
                content_height.set(Some(height));
            }
        })
}

#[cfg(test)]
fn picker_row(selected: bool) -> nsh_base::MenuItemElement {
    picker_row_ref(selected, element_ref())
}

fn picker_row_ref(selected: bool, item: ElementRef) -> nsh_base::MenuItemElement {
    // Observe the same native host without replacing MenuItem's own focus
    // listener. Reveal uses its sole scrolling ancestor synchronously.
    item.on_focus_in(move || {
        item.reveal(
            nsh_core::RevealOptions::default()
                .vertical(nsh_core::ScrollAlignment::Nearest)
                .animated(false),
        );
    });
    style::picker_option().element_ref(&item).indicator(
        style::icon("check")
            .w(px(14.25))
            .h(px(14.25))
            .opacity(if selected { 1.0 } else { 0.0 }),
    )
}

#[cfg(test)]
mod tests;

fn submission(scope: &MenuScope, choice: &SettingChoice) -> SettingsSubmission {
    SettingsSubmission {
        target: scope.target.clone(),
        input: SettingsInput::Choice {
            slot: if scope.slot == Slot::Model {
                SettingsSlot::Model
            } else {
                SettingsSlot::Thinking
            },
            choice: choice.clone(),
        },
        submission: 0,
    }
}
fn disabled<M: ComposerModel>(
    state: &Composer<M>,
    actions: &AgentActions,
    scope: &MenuScope,
    choice: &SettingChoice,
) -> bool {
    match scope.slot {
        Slot::Agent => {
            state
                .current()
                .get()
                .is_none_or(|row| row.agent.target.as_ref() != Some(&scope.target))
                || (actions.disabled)(choice)
        }
        _ => state.session_settings_disabled(&submission(scope, choice)),
    }
}
