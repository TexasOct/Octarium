//! One window-level Dialog presenter over exact retained close captures.
//! Backend owner consumes Pending requests and publishes exact typed results;
//! presentation never interprets disappearance or IPC admission as success.
use std::{cell::RefCell, rc::Rc};

use nsh_core::prelude::*;
use octarium_i18n::{
    I18n,
    message::{MessageId, UiValue},
};
use octarium_ui_terminal::view::TerminalClosePhase;
use octarium_ui_theme::style::{self, ColorRole, ModernStyled, space, typography};

use crate::nsh::window::{
    ViewState,
    closing::queue::{CloseCapture, ClosePhase},
    pane::{item::PaneItem, projection::Pane},
};

fn close_action(capture: &CloseCapture) -> MessageId {
    if !capture.whole_leaf
        && let [(item, _)] = capture.resources.as_slice()
    {
        return match item {
            PaneItem::Session(_) => MessageId::SessionEndAccessibility,
            PaneItem::Terminal(_) => MessageId::TerminalCloseAction,
            PaneItem::File(_) => MessageId::FileClose,
        };
    }
    if capture.whole_leaf {
        MessageId::WorkspaceClosePaneConfirm
    } else {
        MessageId::WorkspaceCloseTab
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Decision {
    Close(u64),
    Terminal(u64),
    Unavailable,
}

#[cfg(test)]
mod tests;

/// LIFO presentation, never a per-request fullscreen View. A pending/unknown
/// top request remains visible and non-dismissible until an exact result.
pub(crate) fn close(state: ViewState, copy: ReadSignal<Rc<RefCell<I18n>>>) -> impl IntoElement {
    let queue = state.closes;
    let projection = state.terminal_projection;
    let naming = state.naming;
    let files = state.file_naming;
    let naming_visible = computed(move || {
        naming.with(|n| n.as_ref().is_some_and(|n| n.visible.get()))
            || files.with(|f| f.as_ref().is_some_and(|f| f.visible.get()))
    });
    let top = computed(move || {
        // A foreground form keeps focus until it is dismissed. Deferral does not
        // cancel a close or discard its original receipt/decision custody.
        if naming_visible.get() {
            return None;
        }
        queue
            .with(|q| {
                q.requests
                    .last()
                    .map(|r| Decision::Close(r.id))
                    .or_else(|| q.unavailable.then_some(Decision::Unavailable))
            })
            .or_else(|| {
                projection.with(|p| {
                    p.values()
                        .find(|p| p.actions.confirmation_open.get())
                        .map(|p| Decision::Terminal(p.request))
                })
            })
    });
    each(
        move || top.get().into_iter().collect::<Vec<_>>(),
        |d| *d,
        move |decision, _| {
            octarium_ui_theme::occlusion::modal();
            let decision = decision.get_untracked();
            let guard = state.clone();
            let blocked = computed(move || naming_visible.get() || guard.navigation_blocked());
            let request = computed(move || {
                queue.with(|q| match decision {
                    Decision::Close(id) => q.requests.iter().find(|r| r.id == id).cloned(),
                    _ => None,
                })
            });
            let actions = move || {
                projection.with(|p| match decision {
                    Decision::Terminal(id) => p.get(&id).map(|p| p.actions.clone()),
                    _ => None,
                })
            };
            let decisions = state.close_decisions;
            let needs_decision = computed(move || match decision {
                Decision::Close(id) => decisions.with(|ids| ids.contains(&id)),
                _ => false,
            });
            let decision_state = state.clone();
            let decide: Rc<dyn Fn(octarium_ui_files::editor::EditorAction)> =
                Rc::new(move |action| {
                    if !blocked.get()
                        && let Decision::Close(id) = decision
                    {
                        decision_state.decide_file_close(id, action);
                    }
                });
            let save = decide.clone();
            let discard = decide.clone();
            let can_cancel = computed(move || {
                !blocked.get()
                    && match decision {
                        Decision::Close(_) => request.with(|r| {
                            r.as_ref().is_some_and(|r| {
                                matches!(r.phase, ClosePhase::Confirming | ClosePhase::Failed(_))
                            })
                        }),
                        Decision::Terminal(_) => {
                            actions().is_some_and(|a| a.can_cancel_close.get())
                        }
                        Decision::Unavailable => true,
                    }
            });
            let can_confirm = computed(move || {
                !blocked.get()
                    && match decision {
                        Decision::Close(_) => request.with(|r| {
                            r.as_ref()
                                .is_some_and(|r| r.phase == ClosePhase::Confirming)
                        }),
                        Decision::Terminal(_) => {
                            actions().is_some_and(|a| a.can_confirm_close.get())
                        }
                        Decision::Unavailable => false,
                    }
            });
            let cancel_state = state.clone();
            let cancel: Rc<dyn Fn()> = Rc::new(move || {
                if !can_cancel.get() {
                    return;
                }
                match decision {
                    Decision::Close(id) => {
                        if let Some(r) = request.get() {
                            Pane::new(&cancel_state.for_leaf(r.capture.leaf.0)).cancel_close(id);
                        }
                    }
                    Decision::Terminal(_) => {
                        if let Some(a) = actions() {
                            (a.cancel_close)();
                        }
                    }
                    Decision::Unavailable => queue.update(|q| q.unavailable = false),
                }
            });
            let confirm_state = state.clone();
            let confirm = move || {
                if !can_confirm.get() {
                    return;
                }
                match decision {
                    Decision::Close(id) => {
                        if let Some(r) = request.get() {
                            Pane::new(&confirm_state.for_leaf(r.capture.leaf.0)).confirm_close(id);
                        }
                    }
                    Decision::Terminal(_) => {
                        if let Some(a) = actions() {
                            (a.confirm_close)();
                        }
                    }
                    Decision::Unavailable => {}
                }
            };
            let title = move || {
                copy.with(|i| {
                    i.borrow_mut().tr(
                        match decision {
                            Decision::Terminal(_) => MessageId::TerminalConfirmCloseTitle,
                            _ => request.with(|r| {
                                r.as_ref().map_or(MessageId::WorkspaceClosePane, |r| {
                                    close_action(&r.capture)
                                })
                            }),
                        },
                        &[],
                    )
                })
            };
            let detail = move || {
                copy.with(|i| {
                    let (id, args) = match decision {
                        Decision::Terminal(_) => match actions()
                            .and_then(|a| a.close_decision.get())
                            .map(|d| d.phase)
                        {
                            Some(TerminalClosePhase::Confirming) => {
                                (MessageId::TerminalConfirmCloseDetail, vec![])
                            }
                            Some(TerminalClosePhase::Pending) => {
                                (MessageId::WorkspaceClosePending, vec![])
                            }
                            Some(TerminalClosePhase::Unknown(reason)) => (
                                MessageId::WorkspaceCloseUnknown,
                                vec![("reason", UiValue::Text(reason))],
                            ),
                            Some(TerminalClosePhase::Failed(reason)) => (
                                MessageId::WorkspaceCloseFailed,
                                vec![("reason", UiValue::Text(reason))],
                            ),
                            None => (MessageId::WorkspaceCloseUnavailable, vec![]),
                        },
                        Decision::Unavailable => (MessageId::WorkspaceCloseUnavailable, vec![]),
                        Decision::Close(_) => {
                            request.with(|r| match r.as_ref().map(|r| &r.phase) {
                                Some(ClosePhase::Confirming) => {
                                    (MessageId::WorkspaceCloseExplanation, vec![])
                                }
                                Some(ClosePhase::Pending) => {
                                    (MessageId::WorkspaceClosePending, vec![])
                                }
                                Some(ClosePhase::Unknown(reason)) => (
                                    MessageId::WorkspaceCloseUnknown,
                                    vec![("reason", UiValue::Text(reason.clone()))],
                                ),
                                Some(ClosePhase::Failed(reason)) if !reason.is_empty() => (
                                    MessageId::WorkspaceCloseFailed,
                                    vec![("reason", UiValue::Text(reason.clone()))],
                                ),
                                _ => (MessageId::WorkspaceCloseUnavailable, vec![]),
                            })
                        }
                    };
                    i.borrow_mut().tr(id, &args)
                })
            };
            let native_cancel = cancel.clone();
            nsh_base::dialog()
            .test_id("global-close-dialog")
            .label(move || SharedString::from(title()))
            .hint(move || SharedString::from(detail()))
            .close_on_escape(move || can_cancel.get())
            .close_on_backdrop_press(move || can_cancel.get())
            .close_on_swipe(false)
            .on_cancel(move || native_cancel())
            .child(view().flex_1().items_center().justify_center().p(px(space::LG))
                .child(view().element_ref(&octarium_ui_theme::occlusion::region(|| true)).modern_overlay_card().flex_col().w(px(440.0)).max_w(percentage(1.0))
                    .gap(px(space::MD)).p(px(space::LG))
                    .child(text(title).modern_type(typography::HEADING))
                    .child(text(detail).modern_type(typography::UI))
                    .child(view().flex_row().flex_wrap().gap(px(space::SM))
                        .style_when(move || !needs_decision.get(), |s| s.hidden())
                        .child(text(move || copy.with(|i| i.borrow_mut().tr(MessageId::FileClosePrompt, &[]))).modern_type(typography::UI))
                        .child(style::label_action("save").disabled(move || blocked.get())
                            .on_press(move || save(octarium_ui_files::editor::EditorAction::SaveAndClose))
                            .child(text(move || copy.with(|i| i.borrow_mut().tr(MessageId::FileSaveAndClose, &[])))))
                        .child(style::label_action("square").disabled(move || blocked.get())
                            .on_press(move || discard(octarium_ui_files::editor::EditorAction::DiscardAndClose))
                            .child(text(move || copy.with(|i| i.borrow_mut().tr(MessageId::FileDiscardAndClose, &[])))))
                        .child(style::label_action("close").disabled(move || blocked.get())
                            .on_press(move || decide(octarium_ui_files::editor::EditorAction::CancelClose))
                            .child(text(move || copy.with(|i| i.borrow_mut().tr(MessageId::FileKeepOpen, &[]))))))
                    .child(view().flex_row().justify_end().flex_wrap().gap(px(space::SM))
                        .child(style::label_action("close").accessibility_label(move || Some(copy.with(|i| i.borrow_mut().tr(MessageId::NoticeCancel, &[])).into()))
                            .disabled(move || !can_cancel.get()).on_press(move || cancel())
                            .child(text(move || copy.with(|i| i.borrow_mut().tr(MessageId::NoticeCancel, &[])))))
                        .child(style::label_action("square")
                            .text_color(style::color(ColorRole::Danger))
                            .disabled(move || !can_confirm.get()).on_press(confirm)
                            .style_when(move || decision == Decision::Unavailable, |s| s.hidden())
                            .child(text(move || copy.with(|i| i.borrow_mut().tr(match decision {
                                Decision::Terminal(_) => MessageId::TerminalCloseAction,
                                _ => request.with(|r| r.as_ref().map_or(MessageId::WorkspaceCloseTab, |r| close_action(&r.capture))),
                            }, &[]))))))))
        },
    )
}
