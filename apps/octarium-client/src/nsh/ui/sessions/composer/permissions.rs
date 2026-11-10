//! Explicit request choices; the original worker remains the receipt/no-replay owner.
use nsh_base::button;
use nsh_core::prelude::*;
use octarium_domain::session::permission::{PermissionDecision, PermissionRequest};

use super::binding::Proposal;
use crate::nsh::{
    controller::permissions::{DecisionIntent, PermissionTarget, PermissionView},
    ui::{
        shell::style::{self, ColorRole},
        state::ViewState,
    },
};

#[derive(Clone, PartialEq)]
struct Capture {
    connection_request: u64,
    source: Option<Proposal>,
    permission: PermissionView,
}

#[derive(Clone, PartialEq, Eq)]
struct Admission {
    connection_request: u64,
    submission: u64,
    target: PermissionTarget,
    request: PermissionRequest,
    error: Option<String>,
}

#[derive(Clone, Default, PartialEq)]
struct Custody {
    last_accepted: u64,
    pending: Option<Admission>,
    immediate: Option<Admission>,
}

#[derive(Clone)]
struct Choices {
    state: ViewState,
    custody: Signal<Custody>,
}

impl Choices {
    fn current(&self, captured: &Capture) -> bool {
        let state = &self.state;
        captured.source.is_some()
            && state.permission_source() == captured.source
            && state.model.with(|model| {
                model.connected
                    && model.request == captured.connection_request
                    && model.service.as_ref() == Some(&captured.permission.target.service)
                    && model.selected.as_ref()
                        == Some(&captured.permission.target.session.workspace)
                    && model.sessions.iter().any(|row| {
                        row.key == captured.permission.target.session
                            && row.generation == Some(captured.permission.target.generation)
                            && row.incarnation == captured.permission.target.incarnation
                            && row.permissions.iter().any(|view| {
                                view.enabled
                                    && view.target == captured.permission.target
                                    && view.request == captured.permission.request
                            })
                    })
            })
    }

    fn enabled(&self, captured: &Capture) -> bool {
        self.custody.with(|custody| custody.pending.is_none()) && self.current(captured)
    }

    fn decide(&self, captured: &Capture, decision: PermissionDecision) {
        if !self.enabled(captured) || !captured.permission.request.accepts(&decision) {
            return;
        }
        let Some(connection) = &self.state.connection else {
            return;
        };
        let observed = self.state.model.with(|model| model.permission_submission);
        let next = self
            .custody
            .with_untracked(|custody| custody.last_accepted.max(observed).checked_add(1));
        let mut admission = Admission {
            connection_request: captured.connection_request,
            submission: next.unwrap_or(u64::MAX),
            target: captured.permission.target.clone(),
            request: captured.permission.request.clone(),
            error: None,
        };
        let result = next
            .ok_or_else(|| {
                "Permission response sequence exhausted. No decision was submitted.".to_owned()
            })
            .and_then(|submission| {
                connection.decide(
                    captured.connection_request,
                    DecisionIntent {
                        submission,
                        target: captured.permission.target.clone(),
                        request: captured.permission.request.clone(),
                        decision,
                    },
                )
            });
        self.custody.update(|custody| match result {
            Ok(()) => {
                custody.last_accepted = admission.submission;
                custody.pending = Some(admission);
                custody.immediate = None;
            }
            Err(error) => {
                admission.error = Some(error);
                custody.immediate = Some(admission);
            }
        });
    }

    fn status(&self, captured: &Capture) -> String {
        self.custody.with(|custody| {
            let matches = |admission: &&Admission| {
                admission.connection_request == captured.connection_request
                    && admission.target == captured.permission.target
                    && admission.request == captured.permission.request
            };
            if let Some(admission) = custody.immediate.as_ref().filter(matches) {
                return format!("Response {}: {}", admission.submission, admission.error.as_deref().unwrap_or_default());
            }
            if custody.pending.as_ref().filter(matches).is_some() {
                return "Response queued locally; awaiting original controller processing. This is not approval confirmation.".into();
            }
            captured.permission.status.clone()
        })
    }
}

pub(super) fn permissions(state: ViewState) -> impl IntoElement {
    // This owner is created once beside the retained editor, never per request/session.
    let custody = signal(Custody::default());
    let choices = Choices {
        state: state.clone(),
        custody,
    };
    let processing = state.clone();
    effect(move || {
        let model = processing.model.get();
        let pending = custody.with_untracked(|custody| custody.pending.clone());
        let Some(pending) = pending else { return };
        // The same retained Connection processes one ordered UI sequence. A new
        // authoritative selection may retire local admission custody even if the
        // old target disappeared. Its original result stays with Permissions.
        let authoritative = processing.permission_source().is_some_and(|source| {
            model.connected
                && source.authority_request == model.request
                && model.service.as_ref().is_some_and(|service| {
                    source
                        .source
                        .key
                        .as_ref()
                        .is_some_and(|key| service.validate_workspace(&key.workspace).is_ok())
                })
        });
        if model.permission_submission >= pending.submission && authoritative {
            custody.update(|custody| custody.pending = None);
        }
    });
    let captures = computed(move || {
        let source = state.permission_source();
        let request = state.model.with(|model| model.request);
        state
            .current
            .get()
            .map(|row| {
                row.permissions
                    .into_iter()
                    .map(|permission| Capture {
                        connection_request: request,
                        source: source.clone(),
                        permission,
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    });
    each(
        move || captures.get(),
        |capture: &Capture| {
            (
                (
                    capture.connection_request,
                    capture.permission.target.clone(),
                    capture
                        .source
                        .as_ref()
                        .map(|source| source.request.request_id),
                ),
                (
                    capture.permission.request.title.clone(),
                    capture.permission.request.tool.clone(),
                    capture
                        .permission
                        .request
                        .options
                        .iter()
                        .map(|option| (option.id.clone(), option.label.clone(), option.kind as u8))
                        .collect::<Vec<_>>(),
                ),
            )
        },
        move |capture, _| permission_row(capture, choices.clone()),
    )
}

fn permission_row(capture: ReadSignal<Capture>, choices: Choices) -> impl IntoElement {
    let original = capture.get_untracked();
    let cancel_original = original.clone();
    let cancel_gate_original = original.clone();
    let status = choices.clone();
    let cancel_gate = choices.clone();
    let cancel = choices.clone();
    view()
        .flex_col()
        .gap_2()
        .py_2()
        .min_w(px(0.0))
        .child(text(move || capture.get().permission.request.title).text_sm())
        .child(
            text(move || {
                let request = capture.get().permission.request;
                format!("Tool: {} · Request: {}", request.tool, request.id)
            })
            .text_xs()
            .text_color(style::color(ColorRole::Muted)),
        )
        .child(
            text(move || status.status(&capture.get()))
                .text_xs()
                .text_color(style::color(ColorRole::Muted)),
        )
        .child(choice_button(
            move || "Cancel".to_owned(),
            move || !cancel_gate.enabled(&cancel_gate_original),
            move || cancel.decide(&cancel_original, PermissionDecision::Cancel),
        ))
        .child(each(
            move || capture.get().permission.request.options,
            |option| option.id.clone(),
            move |option, _| {
                // Capture immutable request bytes and source for this mounted action.
                let original = capture.get_untracked();
                let option_id = option.get_untracked().id;
                let gate_original = original.clone();
                let gate = choices.clone();
                let submit = choices.clone();
                view()
                    .flex_col()
                    .gap_1()
                    .child(choice_button(
                        move || option.get().label,
                        move || !gate.enabled(&gate_original),
                        move || {
                            submit.decide(&original, PermissionDecision::Select(option_id.clone()))
                        },
                    ))
                    .child(
                        text(move || option.get().id)
                            .text_xs()
                            .text_color(style::color(ColorRole::Muted)),
                    )
            },
        ))
}

fn choice_button(
    label: impl Fn() -> String + 'static,
    disabled: impl Fn() -> bool + 'static,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .disabled(disabled)
        .on_press(press)
        .min_w(px(0.0))
        .px_3()
        .py_2()
        .rounded(move || nsh_base::theme().radius)
        .border_1()
        .border_color(style::color(ColorRole::Border))
        .bg(style::color(ColorRole::Raised))
        .text_color(style::color(ColorRole::Text))
        .hover(|s| s.bg(style::color(ColorRole::Hover)))
        .active(|s| s.opacity(0.8))
        .focus(|s| s.border_color(style::color(ColorRole::Focus)))
        .disabled_style(|s| s.opacity(0.45))
        .child(text(label).text_sm())
}
