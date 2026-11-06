//! Terminal-only status policy; shared dot presentation matches session tabs.
use gpui_kit::{
    AnyElement, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, div,
    prelude::FluentBuilder as _, rems,
};
use octarium_api::terminal_agents::{
    TerminalAgentCoverage as C, TerminalAgentLifecycle as L, TerminalAgentSnapshot,
    TerminalAgentTurn as T, TerminalAgentWork as W,
};
use octarium_ui_theme::MaterialTokens;

use super::{TerminalPanel, TerminalRuntime, brand, copy};
use crate::i18n::message::{MessageId, UiValue};

impl<R: TerminalRuntime> TerminalPanel<R> {
    pub(super) fn agent_icon(
        &self,
        agent: &TerminalAgentSnapshot,
        cx: &Context<Self>,
    ) -> AnyElement {
        let tokens = MaterialTokens::current(cx);
        let label = status_label(agent);
        div()
            .id(SharedString::from(format!(
                "terminal-agent-icon-{}",
                self.id.as_str()
            )))
            .relative()
            .size(rems(1.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .aria_label(label.clone())
            .test_support()
            .tooltip(move |window, cx| {
                octarium_component::overlay::tooltip(label.clone()).build(window, cx)
            })
            .child(brand::icon(agent.kind).size(rems(brand::SIZE / 16.)))
            .when_some(indicator(agent), |icon, (tone, pulse)| {
                let color = match tone {
                    Tone::Active => tokens.tertiary,
                    Tone::Warning => tokens.warning,
                    Tone::Error => tokens.error,
                    Tone::Muted => tokens.on_surface_variant,
                };
                icon.child(div().absolute().right_0().bottom_0().child(
                    octarium_component::activity::dot(
                        SharedString::from(format!("terminal-agent-status-{}", self.id.as_str())),
                        status_label(agent),
                        color,
                        pulse,
                    ),
                ))
            })
            .into_any_element()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tone {
    Active,
    Warning,
    Error,
    Muted,
}

fn indicator(agent: &TerminalAgentSnapshot) -> Option<(Tone, bool)> {
    match agent.lifecycle {
        L::StartFailed => Some((Tone::Error, false)),
        L::Starting => Some((Tone::Active, true)),
        L::Stopping => Some((Tone::Warning, true)),
        L::Exited if agent.exit_code.is_some_and(|code| code != 0) => Some((Tone::Error, false)),
        L::Exited => None,
        L::Alive => match agent.work {
            W::WaitingForInput | W::WaitingForPermission => Some((Tone::Warning, false)),
            W::Working => Some((Tone::Active, true)),
            W::Unknown | W::Ready if agent.last_turn == T::Failed => Some((Tone::Error, false)),
            W::Ready => None,
            W::Unknown => Some((
                if matches!(agent.coverage, C::Disconnected | C::Unsupported) {
                    Tone::Warning
                } else {
                    Tone::Muted
                },
                false,
            )),
        },
    }
}

fn status_label(agent: &TerminalAgentSnapshot) -> SharedString {
    let state = match agent.lifecycle {
        L::Starting => MessageId::TerminalAgentStarting,
        L::Stopping => MessageId::TerminalAgentStopping,
        L::Exited => MessageId::TerminalAgentExited,
        L::StartFailed => MessageId::TerminalAgentStartFailed,
        L::Alive => match agent.work {
            W::Unknown => MessageId::TerminalAgentUnknown,
            W::Ready => MessageId::TerminalAgentReady,
            W::Working => MessageId::TerminalAgentWorking,
            W::WaitingForInput => MessageId::TerminalAgentWaitingForInput,
            W::WaitingForPermission => MessageId::TerminalAgentWaitingForPermission,
        },
    };
    let coverage = match agent.coverage {
        C::Healthy => MessageId::TerminalAgentConnected,
        C::Partial => MessageId::TerminalAgentPartial,
        C::Disconnected => MessageId::TerminalAgentDisconnected,
        C::Unsupported => MessageId::TerminalAgentUnsupported,
    };
    let turn = match agent.last_turn {
        T::Unknown => MessageId::TerminalAgentTurnUnknown,
        T::InProgress => MessageId::TerminalAgentTurnInProgress,
        T::Ended => MessageId::TerminalAgentTurnEnded,
        T::Failed => MessageId::TerminalAgentTurnFailed,
        T::Interrupted => MessageId::TerminalAgentTurnInterrupted,
    };
    copy(
        MessageId::TerminalAgentStatus,
        &[
            ("name", UiValue::Text(agent.kind.name().into())),
            ("state", UiValue::Text(copy(state, &[]))),
            ("coverage", UiValue::Text(copy(coverage, &[]))),
            ("turn", UiValue::Text(copy(turn, &[]))),
        ],
    )
    .into()
}

#[cfg(test)]
mod tests;
