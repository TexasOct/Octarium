//! One window Toast service. Transient messages expire; terminal input recovery
//! remains actionable until settled. Close Unknown/Failed stays in its Dialog.
use std::{cell::RefCell, collections::VecDeque, rc::Rc, time::Duration};

use nsh_base::{ToastManager, ToastMotion, ToastOptions};
use nsh_core::prelude::*;
use octarium_i18n::{I18n, message::UiText};
use octarium_ui_surface::notifications::{self, ToastAction, ToastContent};
use octarium_ui_terminal::view::{TerminalInputFailure, TerminalInputRecovery};
use octarium_ui_theme::design::FeedbackLevel;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum ToastId {
    Message(u64),
    Terminal { binding: u64, failure: u64 },
}

#[derive(Clone, Copy)]
pub(crate) struct Notifications {
    manager: Stored<ToastManager<ToastId, ToastContent>>,
    revision: Signal<u64>,
    pending: Stored<RefCell<VecDeque<(UiText, FeedbackLevel)>>>,
}
impl Notifications {
    pub(crate) fn new() -> Self {
        Self {
            manager: stored(ToastManager::new(ToastMotion::sonner())),
            revision: signal(0),
            pending: stored(RefCell::new(VecDeque::new())),
        }
    }
    /// Model publications unrelated to errors must not repeat a persistent toast.
    /// Observing None rearms the same message for a later, distinct failure.
    pub(crate) fn observe_error(self, error: impl Fn() -> Option<String> + 'static) {
        let last = std::cell::RefCell::new(None);
        effect(move || {
            let current = error();
            if *last.borrow() == current {
                return;
            }
            *last.borrow_mut() = current.clone();
            if let Some(message) = current {
                self.publish_at(UiText::Verbatim(message), FeedbackLevel::Error);
            }
        });
    }

    pub(crate) fn publish_at(self, message: UiText, level: FeedbackLevel) {
        if message.is_empty() {
            return;
        }
        crate::logging::ui_feedback(
            level,
            self.manager.with(|m| {
                m.iter()
                    .filter(|(id, _, _)| matches!(id, ToastId::Message(_)))
                    .count()
                    >= 3
            }),
        );
        self.pending
            .with(|pending| pending.borrow_mut().push_back((message, level)));
        self.flush_pending();
    }

    /// At most three transient messages mount at once; bursts wait FIFO instead
    /// of losing their only visible diagnostic. Custody remains with the owner.
    /// Messages stay authored text so the host renders them in the current locale.
    #[cfg(test)]
    pub(crate) fn publish(self, message: UiText) {
        self.publish_at(message, FeedbackLevel::Info);
    }

    fn flush_pending(self) -> bool {
        let mut changed = false;
        let mut revision = self.revision.get_untracked();
        self.manager.with(|manager| {
            while manager
                .iter()
                .filter(|(id, _, _)| matches!(id, ToastId::Message(_)))
                .count()
                < 3
            {
                let Some((message, level)) = self
                    .pending
                    .with(|pending| pending.borrow_mut().pop_front())
                else {
                    break;
                };
                changed = true;
                revision = revision.wrapping_add(1);
                manager.push(
                    ToastId::Message(revision),
                    ToastContent {
                        level,
                        message,
                        detail: None,
                        action: None,
                    },
                    ToastOptions::timeout(Some(Duration::from_secs(5))),
                    nsh_core::time::now(),
                );
            }
        });
        // Publishing is synchronous: release the manager borrow before host
        // effects read it to refresh overlays and native occlusion.
        if changed {
            self.revision.set(revision);
        }
        changed
    }

    /// Deduplicate by binding + exact failure, never by its human-readable text.
    /// Recovery is not timed out, swipe-dismissed or refused by the transient cap.
    pub(crate) fn terminal_input(self, binding: u64, recovery: TerminalInputRecovery) {
        use octarium_i18n::message::MessageId;

        let last = Rc::new(RefCell::new(None::<TerminalInputFailure>));
        let retiring = last.clone();
        cleanup(move || {
            if let Some(failure) = retiring.borrow_mut().take() {
                self.dismiss(ToastId::Terminal {
                    binding,
                    failure: failure.id,
                });
            }
        });
        let owner = Owner::current();
        effect(move || {
            let failure = recovery.failure.get();
            if *last.borrow() == failure {
                return;
            }
            let previous = last.replace(failure.clone());
            if let Some(previous) = previous
                && failure.as_ref().is_none_or(|next| next.id != previous.id)
            {
                self.dismiss(ToastId::Terminal {
                    binding,
                    failure: previous.id,
                });
            }
            if let Some(failure) = failure {
                crate::logging::ui_feedback(FeedbackLevel::Error, false);
                let id = failure.id;
                let can_resume = recovery.can_resume;
                let current = recovery.failure;
                let resume = recovery.resume.clone();
                self.manager.with(|manager| {
                    manager.push(
                        ToastId::Terminal {
                            binding,
                            failure: id,
                        },
                        ToastContent {
                            level: FeedbackLevel::Error,
                            message: UiText::message(MessageId::TerminalInputPaused),
                            detail: Some(UiText::Verbatim(failure.message)),
                            action: Some(ToastAction {
                                label: UiText::message(MessageId::TerminalResumeAction),
                                enabled: Rc::new(move || {
                                    owner.is_live()
                                        && can_resume.get()
                                        && current.get().is_some_and(|failure| failure.id == id)
                                }),
                                invoke: Rc::new(move || {
                                    if owner.is_live()
                                        && can_resume.get()
                                        && current.get().is_some_and(|failure| failure.id == id)
                                    {
                                        resume(id);
                                    }
                                }),
                            }),
                        },
                        ToastOptions::timeout(None),
                        nsh_core::time::now(),
                    );
                });
                self.revision.update(|r| *r = r.wrapping_add(1));
            }
        });
    }

    fn dismiss(self, id: ToastId) {
        if self
            .manager
            .with(|manager| manager.dismiss(&id, nsh_core::time::now()))
        {
            self.revision.update(|r| *r = r.wrapping_add(1));
        }
    }

    pub(crate) fn host(self, copy: ReadSignal<Rc<RefCell<I18n>>>) -> impl IntoElement {
        let manager = self.manager;
        notifications::host(
            self.revision,
            copy,
            move || {
                manager.with(|m| {
                    // Keep persistent recovery reachable even during transient bursts.
                    let recent = m.visible(3).map(|(id, _, _)| *id).collect::<Vec<_>>();
                    m.iter()
                        .filter(|(id, content, _)| content.action.is_some() || recent.contains(id))
                        .map(|(id, content, phase)| (*id, content.clone(), phase))
                        .collect()
                })
            },
            move |paused| {
                let changed = manager.with(|m| m.advance(nsh_core::time::now(), paused).changed);
                let delivered = self.flush_pending();
                changed || delivered
            },
            move |id| {
                manager.with(|m| m.dismiss(&id, nsh_core::time::now()));
            },
        )
    }
}
