//! One window Toast service. Transient messages expire; terminal input recovery
//! remains actionable until settled. Close Unknown/Failed stays in its Dialog.
use std::{cell::RefCell, rc::Rc, time::Duration};

use nsh_base::{
    Anchor, SwipeDirection, ToastManager, ToastMotion, ToastOptions, ToastStackState, toast,
    toast_stack,
};
use nsh_core::{
    overlay::{Align, Placement},
    prelude::*,
};
use octarium_i18n::{I18n, message::UiText};
use octarium_ui_terminal::view::{TerminalInputFailure, TerminalInputRecovery};
use octarium_ui_theme::style::{self, ModernStyled, space};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum ToastId {
    Message(u64),
    Terminal { binding: u64, failure: u64 },
}

#[derive(Clone)]
struct ToastAction {
    label: UiText,
    enabled: Rc<dyn Fn() -> bool>,
    invoke: Rc<dyn Fn()>,
}

impl PartialEq for ToastAction {
    fn eq(&self, other: &Self) -> bool {
        self.label == other.label
            && Rc::ptr_eq(&self.enabled, &other.enabled)
            && Rc::ptr_eq(&self.invoke, &other.invoke)
    }
}

#[derive(Clone, PartialEq)]
struct ToastContent {
    message: UiText,
    detail: Option<UiText>,
    action: Option<ToastAction>,
}

#[derive(Clone, Copy)]
pub(crate) struct Notifications {
    manager: Stored<ToastManager<ToastId, ToastContent>>,
    revision: Signal<u64>,
}
impl Notifications {
    pub(crate) fn new() -> Self {
        Self {
            manager: stored(ToastManager::new(ToastMotion::sonner())),
            revision: signal(0),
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
                self.publish(UiText::Verbatim(message));
            }
        });
    }
    /// A bounded live queue; a burst coalesces while three messages are mounted.
    /// Never call this as the authority for a persistent operation result.
    /// Messages stay authored text so the host renders them in the current locale.
    pub(crate) fn publish(self, message: UiText) {
        if message.is_empty() {
            return;
        }
        self.manager.with(|manager| {
            if manager.len() >= 3 {
                return;
            }
            let id = self.revision.get_untracked().wrapping_add(1);
            manager.push(
                ToastId::Message(id),
                ToastContent {
                    message,
                    detail: None,
                    action: None,
                },
                ToastOptions::timeout(Some(Duration::from_secs(5))),
                nsh_core::time::now(),
            );
            self.revision.set(id);
        });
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
        let shown = signal(Vec::new());
        let state = ToastStackState::new();
        // A mounted toast re-renders its authored text, so a locale switch
        // reaches messages that were published before it.
        let render = move |text: &UiText| copy.with(|i18n| i18n.borrow_mut().render(text));
        let sync = move || {
            shown.set(manager.with(|m| {
                // Persistent recovery must remain reachable even during a burst
                // of transient messages or failures from other live terminals.
                let recent = m.visible(3).map(|(id, _, _)| *id).collect::<Vec<_>>();
                m.iter()
                    .filter(|(id, t, _)| t.action.is_some() || recent.contains(id))
                    .map(|(id, t, s)| (*id, t.clone(), s))
                    .collect::<Vec<_>>()
            }))
        };
        effect(move || {
            self.revision.get();
            sync();
        });
        set_interval(Duration::from_millis(50), move || {
            if manager.with(|m| {
                m.advance(nsh_core::time::now(), state.is_expanded())
                    .changed
            }) {
                sync();
            }
        });
        overlay()
            .test_id("global-toast-host")
            .anchor_point(move || {
                let size = window();
                Point::new(Points(size.width.0 - 16.0), Points(size.height.0 - 16.0))
            })
            .placement(Placement::Top)
            .align(Align::End)
            .child(
                toast_stack()
                    .placement(Anchor::BottomRight)
                    .state(state)
                    .close_on_escape(false)
                    .w(px(340.0))
                    .max_w(percentage(0.9))
                    .child(each(
                        shown,
                        |(id, _, _)| *id,
                        move |item, _| {
                            toast()
                                .transition_status(move || item.get().2)
                                .accessibility_label(move || {
                                    let content = item.get().1;
                                    let mut label = render(&content.message);
                                    if let Some(detail) = content.detail {
                                        label.push('\n');
                                        label.push_str(&render(&detail));
                                    }
                                    Some(label.into())
                                })
                                .swipe_direction(move || {
                                    item.get()
                                        .1
                                        .action
                                        .is_none()
                                        .then_some(SwipeDirection::Right)
                                })
                                .on_dismiss_request(move || {
                                    if item.get().1.action.is_none() {
                                        manager.with(|m| {
                                            m.dismiss(&item.get().0, nsh_core::time::now())
                                        });
                                        sync();
                                    }
                                })
                                .modern_overlay_card()
                                .p(px(space::MD))
                                .flex_col()
                                .gap(px(space::SM))
                                .child(text(move || render(&item.get().1.message)))
                                .child(dynamic(move || match item.get().1.detail {
                                    Some(detail) => {
                                        text(render(&detail)).modern_secondary().into_element()
                                    }
                                    None => view().into_element(),
                                }))
                                .child(dynamic(move || match item.get().1.action {
                                    Some(action) => {
                                        let enabled = action.enabled;
                                        let invoke = action.invoke;
                                        style::label_action("refresh-cw")
                                            .accessibility_label({
                                                let label = action.label.clone();
                                                move || Some(render(&label).into())
                                            })
                                            .disabled(move || !enabled())
                                            .on_press(move || invoke())
                                            .child(text(move || render(&action.label)))
                                            .into_element()
                                    }
                                    None => view().into_element(),
                                }))
                        },
                    )),
            )
    }
}
