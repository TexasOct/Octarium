//! Explicit request choices; the original worker remains the receipt/no-replay owner.
use nsh_core::prelude::*;
use octarium_domain::session::permission::{PermissionDecision, PermissionRequest};
use octarium_i18n::message::{MessageId, UiValue};
use octarium_ui_theme::style::{self, ColorRole, ModernStyled, dimension, space, typography};

use super::{Translations, tr};
use crate::{
    composer::{
        binding::Proposal,
        state::{Composer, ComposerModel},
    },
    controller::{DecisionIntent, PermissionTarget, PermissionView},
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
struct Choices<M: ComposerModel> {
    state: Composer<M>,
    custody: Signal<Custody>,
    copy: Translations,
}

impl<M: ComposerModel> Choices<M> {
    fn current(&self, captured: &Capture) -> bool {
        let state = &self.state;
        captured.source.is_some()
            && state.permission_source() == captured.source
            && state.model().with(|model| {
                model.connected()
                    && model.request() == captured.connection_request
                    && model.service() == Some(&captured.permission.target.service)
                    && model.workspace() == Some(&captured.permission.target.session.workspace)
                    && model.sessions().iter().any(|row| {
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
        let Some(port) = self.state.port() else {
            return;
        };
        let observed = self
            .state
            .model()
            .with(|model| model.permission_submission());
        let floor = self
            .custody
            .with_untracked(|custody| custody.last_accepted.max(observed));
        let next = self.state.next_permission_submission(floor);
        let mut admission = Admission {
            connection_request: captured.connection_request,
            submission: next.unwrap_or(u64::MAX),
            target: captured.permission.target.clone(),
            request: captured.permission.request.clone(),
            error: None,
        };
        let result = next
            .ok_or_else(|| {
                tr(
                    self.copy,
                    MessageId::ComposerPermissionSequenceExhausted,
                    &[],
                )
            })
            .and_then(|submission| {
                port.decide(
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
                return tr(
                    self.copy,
                    MessageId::ComposerPermissionResponse,
                    &[
                        ("number", UiValue::Unsigned(admission.submission)),
                        (
                            "reason",
                            UiValue::Text(admission.error.clone().unwrap_or_default()),
                        ),
                    ],
                );
            }
            if custody.pending.as_ref().filter(matches).is_some() {
                return tr(self.copy, MessageId::ComposerPermissionQueued, &[]);
            }
            captured.permission.status.clone()
        })
    }
}

pub(super) fn permissions<M: ComposerModel>(
    state: Composer<M>,
    copy: Translations,
) -> impl IntoElement {
    // This owner is created once beside the retained editor, never per request/session.
    let custody = signal(Custody::default());
    let choices = Choices {
        state: state.clone(),
        custody,
        copy,
    };
    let processing = state.clone();
    effect(move || {
        let model = processing.model().get();
        let pending = custody.with_untracked(|custody| custody.pending.clone());
        let Some(pending) = pending else { return };
        // The same retained Connection processes one ordered UI sequence. A new
        // authoritative selection may retire local admission custody even if the
        // old target disappeared. Its original result stays with Permissions.
        let authoritative = processing.permission_source().is_some_and(|source| {
            model.connected()
                && source.authority_request == model.request()
                && model.service().is_some_and(|service| {
                    source
                        .source
                        .key
                        .as_ref()
                        .is_some_and(|key| service.validate_workspace(&key.workspace).is_ok())
                })
        });
        if model.permission_submission() >= pending.submission && authoritative {
            custody.update(|custody| custody.pending = None);
        }
    });
    let captures = computed(move || {
        let source = state.permission_source();
        let request = state.model().with(|model| model.request());
        state
            .current()
            .get()
            .map(|row| {
                row.permissions
                    .iter()
                    .cloned()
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

fn permission_row<M: ComposerModel>(
    capture: ReadSignal<Capture>,
    choices: Choices<M>,
) -> impl IntoElement {
    let copy = choices.copy;
    let status = choices.clone();
    // A long command is folded to one line until the reader asks for all of
    // it: the card never grows into a scroll area of its own.
    let expanded = signal(false);
    let title = move || capture.get().permission.request.title;
    let long = computed(move || folds(&title()));
    // The request is the composer's own surface family: same fill, border,
    // corner, inner inset and type roles, so a decision reads as part of the
    // input shelf instead of a separate debug panel. One card, one primary
    // action: the allow option that spends the least authority is the accent
    // and the remaining choices sit quieter on the right of the action row.
    view()
        .flex_col()
        .gap(px(dimension::COMPOSER_TOOLBAR_GAP))
        .px(px(dimension::COMPOSER_INSET_X))
        .py(px(space::MD))
        .rounded(px(style::shape::CARD))
        .border(px(dimension::BORDER))
        .border_color(style::color(ColorRole::ComposerBorder))
        .bg(style::color(ColorRole::Composer))
        .min_w(px(0.0))
        .child(
            view()
                .flex_row()
                .items_start()
                .gap(px(space::SM))
                .min_w(px(0.0))
                .child(
                    // The mark centers on the title's first line, like the
                    // leading icon of a composer chip.
                    view()
                        .h(px(typography::COMPOSER.line_height))
                        .items_center()
                        .child(
                            style::icon("wrench")
                                .w(px(dimension::COMPACT_ICON))
                                .h(px(dimension::COMPACT_ICON))
                                .text_color(style::color(ColorRole::Muted))
                                .accessibility_elements_hidden(true),
                        ),
                )
                .child(
                    text(title)
                        .modern_type(typography::COMPOSER)
                        .font_weight(style::weight::MEDIUM)
                        .text_color(style::color(ColorRole::Text))
                        .flex_1()
                        .min_w(px(0.0))
                        .style_when(move || long.get() && !expanded.get(), |s| s.truncate()),
                ),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(space::XS))
                .pl(px(dimension::COMPACT_ICON + space::SM))
                .min_w(px(0.0))
                .child(
                    text(move || {
                        let request = capture.get().permission.request;
                        tr(
                            copy,
                            MessageId::ComposerPermissionMetadata,
                            &[
                                ("name", UiValue::Text(request.tool)),
                                ("id", UiValue::Text(request.id)),
                            ],
                        )
                    })
                    .modern_type(typography::COMPOSER_PICKER)
                    .text_color(style::color(ColorRole::Quiet))
                    .flex_1()
                    .min_w(px(0.0))
                    .truncate(),
                )
                // Metadata and status hang under the title, past the tool mark,
                // so the card keeps one left edge instead of three. A folded
                // command offers its own expand command on that same line.
                .child(when(
                    move || long.get(),
                    move || fold_toggle(expanded, copy).into_element(),
                )),
        )
        .child(
            text(move || status.status(&capture.get()))
                .modern_type(typography::COMPOSER_PICKER)
                .text_color(style::color(ColorRole::Muted))
                .pl(px(dimension::COMPACT_ICON + space::SM))
                .min_w(px(0.0)),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_end()
                .flex_wrap()
                .gap(px(dimension::COMPOSER_TOOLBAR_GAP))
                .pt(px(dimension::COMPOSER_TOOLBAR_INSET_TOP))
                .min_w(px(0.0))
                .child(each(
                    move || capture.get().permission.request.options,
                    |option| option.id.clone(),
                    move |option, _| {
                        // Capture immutable request bytes and source for this mounted action.
                        let original = capture.get_untracked();
                        let option_id = option.get_untracked().id;
                        let primary = allows_once(&option.get_untracked());
                        let gate_original = original.clone();
                        let gate = choices.clone();
                        let submit = choices.clone();
                        let submit_id = option_id.clone();
                        view().min_w(px(0.0)).child(choice_button(
                            move || option.get().label,
                            move || submit_id.clone(),
                            primary,
                            move || !gate.enabled(&gate_original),
                            move || {
                                submit.decide(
                                    &original,
                                    PermissionDecision::Select(option_id.clone()),
                                )
                            },
                        ))
                    },
                )),
        )
}

/// Fold or unfold the command line of one request. Its label names the exact
/// action, so the toggle is never just an icon.
fn fold_toggle(expanded: Signal<bool>, copy: Translations) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .min_w(px(0.0))
        .child(when(
            move || expanded.get(),
            move || {
                style::compact_label_action("chevron-up")
                    .accessibility_label(move || {
                        Some(tr(copy, MessageId::ComposerPermissionCollapse, &[]).into())
                    })
                    .on_press(move || expanded.set(false))
                    .child(text(move || {
                        tr(copy, MessageId::ComposerPermissionCollapse, &[])
                    }))
            },
        ))
        .child(when(
            move || !expanded.get(),
            move || {
                style::compact_label_action("chevron-down")
                    .accessibility_label(move || {
                        Some(tr(copy, MessageId::ComposerPermissionExpand, &[]).into())
                    })
                    .on_press(move || expanded.set(true))
                    .child(text(move || {
                        tr(copy, MessageId::ComposerPermissionExpand, &[])
                    }))
            },
        ))
}

/// A title this long could not sit on one line beside the tool mark, so it
/// starts folded: the card shows one line plus its own expand command instead
/// of becoming a scroll area inside the composer.
fn folds(title: &str) -> bool {
    const ONE_LINE_CHARS: usize = 72;
    title.chars().count() > ONE_LINE_CHARS || title.contains('\n')
}

/// The plainest way to allow: the accent goes to `AllowOnce` before any
/// standing grant, so the loudest button never buys the most authority.
fn allows_once(option: &octarium_domain::session::permission::PermissionOption) -> bool {
    matches!(
        option.kind,
        octarium_domain::session::permission::PermissionOptionKind::AllowOnce
    )
}

/// The composer chip frame shared by every choice in one request.
fn chip<E: ModernStyled>(frame: E) -> E {
    frame
        .min_h(px(dimension::COMPOSER_ACTION))
        .rounded(px(style::shape::COMPOSER_CONTROL))
        .px(px(space::MD))
        .min_w(px(0.0))
}

fn choice_button(
    label: impl Fn() -> String + Clone + 'static,
    id: impl Fn() -> String + Clone + 'static,
    primary: bool,
    disabled: impl Fn() -> bool + 'static,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    // The option id stays the accessible name of its command; the row itself
    // shows only the human label.
    let name = label.clone();
    let option = id.clone();
    let accessible = move || format!("{} · {}", name(), option());
    // A choice takes the composer chip's geometry — the same height, corner,
    // inner inset and type as the model/thinking pickers — so the decision is
    // not a second button language inside one surface.
    let ink = typography::COMPOSER_PICKER;
    if primary {
        chip(style::primary_action())
            .disabled(disabled)
            .on_press(press)
            .label(accessible)
            .child(
                text(label)
                    .modern_type(ink)
                    .font_weight(style::weight::MEDIUM),
            )
            .into_element()
    } else {
        chip(style::action_button())
            .text_color(style::color(ColorRole::Muted))
            .disabled(disabled)
            .on_press(press)
            .accessibility_label(move || Some(accessible().into()))
            .child(text(label).modern_type(ink))
            .into_element()
    }
}

#[test]
fn long_commands_fold_instead_of_scrolling() {
    assert!(!folds("git status"));
    assert!(!folds(&"y".repeat(72)));
    assert!(folds(&"y".repeat(73)));
    assert!(folds("git status -u &&\necho done"));
}
