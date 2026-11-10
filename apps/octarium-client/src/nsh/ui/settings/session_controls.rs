//! The three backend-advertised composer selectors, in the existing bounded shelf.
use nsh_base::{menu, menu_item, theme};
use nsh_core::{AccessibilityRole, prelude::*};
use octarium_api::snapshots::{SettingChoice, SettingControl};

use crate::nsh::{
    controller::agent::{
        picker::AgentTarget,
        settings::{SettingsSlot, SettingsSubmission},
    },
    ui::state::ViewState,
};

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

pub(crate) fn session_controls(state: ViewState) -> impl IntoElement {
    let rows = state.clone();
    view().flex_row().flex_wrap().gap_1().min_w_0().child(each(
        move || {
            rows.current
                .get()
                .map(|row| {
                    let mut slots = Vec::new();
                    if let Some((target, control)) = row.agent.target.zip(row.agent.control) {
                        slots.push(MenuScope {
                            target,
                            control,
                            slot: Slot::Agent,
                        });
                    }
                    if let Some(target) = row.session_settings.target {
                        if let Some(control) = row.session_settings.model {
                            slots.push(MenuScope {
                                target: target.clone(),
                                control,
                                slot: Slot::Model,
                            });
                        }
                        if let Some(control) = row.session_settings.thinking {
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
        move |scope, _| selector(state.clone(), scope),
    ))
}
fn selector(state: ViewState, scope: ReadSignal<MenuScope>) -> impl IntoElement {
    let open = signal(false);
    let label_scope = scope;
    let trigger_state = state.clone();
    let items_state = state.clone();
    let status_state = state.clone();
    view()
        .gap_1()
        .child(
            menu()
                .open(move || Some(open.get()))
                .on_open_change(move |event: &nsh_base::MenuEvent| {
                    if let nsh_base::MenuEvent::OpenChange(value, _) = event {
                        open.set(*value);
                    }
                })
                .popup_style(|s| {
                    s.min_w_48()
                        .max_w_80()
                        .p_1()
                        .rounded(move || theme().radius)
                        .border_1()
                        .border_color(move || theme().border)
                        .bg(move || theme().popover)
                })
                .trigger(
                    view()
                        .label(move || match label_scope.get().slot {
                            Slot::Agent => "Agent choices",
                            Slot::Model => "Model choices",
                            Slot::Thinking => "Thinking choices",
                        })
                        .px_2()
                        .py_1()
                        .rounded(move || theme().radius)
                        .bg(move || {
                            if open.get() {
                                theme().muted
                            } else {
                                theme().background
                            }
                        })
                        .child(
                            text(move || {
                                let scope = label_scope.get();
                                let name = match scope.slot {
                                    Slot::Agent => "Agent",
                                    Slot::Model => "Model",
                                    Slot::Thinking => "Thinking",
                                };
                                format!("{name} · {} ▾", scope.control.value)
                            })
                            .text_sm()
                            .text_color(move || theme().foreground),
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
                        // Partition only adjacent equal groups: never reorder advertisements.
                        let mut groups: Vec<(String, Option<String>, Vec<SettingChoice>)> =
                            Vec::new();
                        for choice in &captured.control.choices {
                            if let Some((_, group, choices)) = groups.last_mut()
                                && group == &choice.group
                            {
                                choices.push(choice.clone());
                            } else {
                                groups.push((
                                    choice.id.clone(),
                                    choice.group.clone(),
                                    vec![choice.clone()],
                                ));
                            }
                        }
                        scroll().max_h_64().child(each(
                            move || groups.clone(),
                            |group| group.0.clone(),
                            move |group, _| {
                                let (_, label, choices) = group.get_untracked();
                                let mut section = view()
                                    .role(AccessibilityRole::Group)
                                    .optional_label(label.clone().map(SharedString::from));
                                if let Some(label) = label {
                                    section = section.child(
                                        text(label)
                                            .text_xs()
                                            .text_color(move || theme().muted_foreground)
                                            .px_2()
                                            .py_1(),
                                    );
                                }
                                let captured = captured.clone();
                                let state = state.clone();
                                let source = source.clone();
                                section.child(each(
                                    move || choices.clone(),
                                    |choice| choice.id.clone(),
                                    move |choice, _| {
                                        let choice = choice.get_untracked();
                                        let current = captured.clone();
                                        let disabled_state = state.clone();
                                        let press_state = state.clone();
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
                                        let mut content = view().gap_1().child(
                                            text(label)
                                                .text_sm()
                                                .text_color(move || theme().foreground),
                                        );
                                        if !thinking
                                            && let Some(description) = &choice.description
                                            && !description.trim().is_empty()
                                        {
                                            content = content.child(
                                                text(SharedString::from(description.clone()))
                                                    .text_xs()
                                                    .text_color(move || theme().muted_foreground),
                                            );
                                        }
                                        if let Some(tooltip) = tooltip {
                                            content = content.tooltip(
                                                view()
                                                    .p_2()
                                                    .rounded(move || theme().radius)
                                                    .border_1()
                                                    .border_color(move || theme().border)
                                                    .bg(move || theme().popover)
                                                    .child(
                                                        text(SharedString::from(tooltip))
                                                            .text_sm()
                                                            .text_color(move || theme().foreground),
                                                    )
                                                    .into_element(),
                                            );
                                        }
                                        let original_source = source.clone();
                                        let press_source = source.clone();
                                        let press_scope = current.clone();
                                        menu_item()
                                            .role(Some(AccessibilityRole::MenuItemRadio))
                                            .accessibility_label(aria_label)
                                            .checked(Some(selected))
                                            .indicator(text(if selected { "✓" } else { "" }))
                                            .disabled(move || {
                                                original_source.is_none()
                                                    || disabled_state.permission_source()
                                                        != original_source
                                                    || disabled(
                                                        &disabled_state,
                                                        &current,
                                                        &disabled_choice,
                                                    )
                                            })
                                            .on_select(move || {
                                                if press_source.is_none()
                                                    || press_state.permission_source()
                                                        != press_source
                                                    || disabled(&press_state, &press_scope, &choice)
                                                {
                                                    return;
                                                }
                                                match press_scope.slot {
                                                    Slot::Agent => press_state
                                                        .new_agent_session(choice.clone()),
                                                    Slot::Model | Slot::Thinking => press_state
                                                        .session_settings(submission(
                                                            &press_scope,
                                                            &choice,
                                                        )),
                                                }
                                            })
                                            .px_2()
                                            .py_1()
                                            .rounded(move || theme().radius)
                                            .hover(|s| s.bg(move || theme().muted))
                                            .focus(|s| s.bg(move || theme().muted))
                                            .disabled_style(|s| s.opacity(0.5))
                                            .child(content)
                                    },
                                ))
                            },
                        ))
                    },
                )),
        )
        .child(
            text(move || {
                let scope = scope.get();
                let status = status_state
                    .current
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
                    "Loading advertised choices…".into()
                } else if trigger_state.permission_source().is_none() {
                    "Unavailable until the editor source is adopted".into()
                } else if !scope.control.enabled {
                    "Unavailable".into()
                } else {
                    String::new()
                }
            })
            .text_xs()
            .text_color(move || theme().muted_foreground),
        )
}
fn submission(scope: &MenuScope, choice: &SettingChoice) -> SettingsSubmission {
    SettingsSubmission {
        target: scope.target.clone(),
        slot: if scope.slot == Slot::Model {
            SettingsSlot::Model
        } else {
            SettingsSlot::Thinking
        },
        choice: choice.clone(),
        submission: 0,
    }
}
fn disabled(state: &ViewState, scope: &MenuScope, choice: &SettingChoice) -> bool {
    match scope.slot {
        Slot::Agent => {
            state
                .current
                .get()
                .is_none_or(|row| row.agent.target.as_ref() != Some(&scope.target))
                || state.agent_disabled(choice)
        }
        _ => state.session_settings_disabled(&submission(scope, choice)),
    }
}
