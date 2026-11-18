//! Retained native terminal page over an acquired connection observation.
use std::{rc::Rc, time::Duration};

use nsh_core::prelude::*;
use octarium_i18n::message::{MessageId, UiValue};
use octarium_ui_terminal::{
    controller::TerminalReceiptKind,
    view::{
        TerminalActions, TerminalFont, TerminalLeaf, TerminalPageText, TerminalTabState,
        terminal_actions, terminal_body, terminal_input_recovery, terminal_tab_state,
    },
};

use crate::nsh::window::ViewState;

#[derive(Clone)]
pub(crate) struct Projection {
    pub(crate) request: u64,
    pub(crate) actions: TerminalActions,
    pub(crate) state: Memo<TerminalTabState>,
    pub(crate) agent_kind: Option<octarium_api::terminal_agents::TerminalAgentKind>,
    pub(crate) agent:
        Memo<Option<std::sync::Arc<octarium_api::terminal_agents::TerminalAgentSnapshot>>>,
}

/// One permanently parented native host per exact binding, never per active tab.
pub(crate) fn retained(
    state: ViewState,
    geometry: Memo<crate::nsh::ui::dock::tree::Projection>,
    family: Memo<String>,
    copy: ReadSignal<Rc<std::cell::RefCell<octarium_i18n::I18n>>>,
) -> impl IntoElement {
    use crate::nsh::ui::dock::{
        pane::PaneItem,
        placement::{ResourceIdentity, ResourcePlacementId},
        projection as tiles,
    };
    let occlusion = use_context::<octarium_ui_theme::occlusion::Occlusion>();
    let notifications = use_context::<crate::nsh::ui::notifications::Notifications>()
        .expect("retained terminals require the window toast host");
    if octarium_ui_terminal::memory::enabled() {
        set_interval(Duration::from_secs(5), || {
            if let Some(stats) = octarium_ui_terminal::memory::snapshot() {
                // Explicit developer diagnostic: fixed numeric counters only,
                // never terminal/chat text, paths, titles or input.
                eprintln!("terminal-memory {stats:?}");
            }
        });
    }
    let bindings = signal_with(Vec::new(), SignalEquals::Never);
    let connection = state.connection.clone();
    let composing = state.terminal_composing;
    set_interval(Duration::from_millis(16), move || {
        if !composing.get_untracked()
            && let Some(next) = connection.as_ref().and_then(|c| c.terminal_bindings())
            && bindings.with_untracked(|old| old != &next)
        {
            bindings.set(next);
        }
    });
    #[cfg(feature = "nsh-gpui")]
    let clips = crate::nsh::gpui::presentation::capture_clips();
    each(
        move || bindings.get(),
        |b| b.request,
        move |binding, _| {
            #[cfg(feature = "nsh-gpui")]
            let _clips = clips.as_ref().map(|clips| clips.enter());
            let live_binding = binding;
            let binding = live_binding.get_untracked();
            let request = binding.request;
            let workspace = binding.scope.workspace().clone();
            let resource = ResourcePlacementId {
                workspace: workspace.clone(),
                identity: ResourceIdentity::Terminal {
                    binding_request: request,
                },
            };
            let placements = state.placements;
            let owner = computed(move || placements.with(|p| p.resources.get(&resource).copied()));
            let pin = signal(false);
            let pins = state.terminal_pins;
            let projections = state.terminal_projection;
            pins.update(|pins| pins.push((request, pin)));
            cleanup(move || {
                pins.update(|pins| pins.retain(|(id, _)| *id != request));
                projections.update(|p| {
                    p.remove(&request);
                });
            });
            let host_state = state.clone();
            let visible = computed(move || {
                if pin.get() {
                    return true;
                }
                let Some(id) = owner.get() else {
                    return false;
                };
                if host_state.model.with(|m| {
                    m.selected.as_ref() != Some(&workspace)
                        || m.request != live_binding.get().authority_request
                        || !matches!(m.status, crate::nsh::model::Status::Observing)
                }) {
                    return false;
                }
                let leaf = host_state.for_leaf(id.0);
                !leaf.session_surface.get()
                    && placements.with(|p| {
                        p.destinations
                            .get(&(workspace.clone(), id))
                            .and_then(|d| d.selected.as_ref())
                            == Some(&PaneItem::Terminal(request))
                    })
            });
            let bounds = computed(move || {
                let rect = owner
                    .get()
                    .and_then(|id| {
                        geometry.with(|g| {
                            g.leaves
                                .iter()
                                .find(|(leaf, _)| *leaf == id)
                                .map(|(_, r)| *r)
                        })
                    })
                    .unwrap_or_default();
                tiles::terminal_body_bounds(rect)
            });
            let register = state.clone();
            let observe = state.clone();
            let workspace = binding.scope.workspace().clone();
            let observed_workspace = workspace.clone();
            let agent_kind = binding
                .agent_intent
                .as_ref()
                .and_then(|intent| intent.kind());
            let controller = binding.controller.clone();
            let agent = signal(controller.latest().and_then(|view| view.agent.clone()));
            // The body helper hides metadata outside Running. Tabs must also
            // observe failed/exited outcomes; a busy latest() is not a reset.
            set_interval(Duration::from_millis(16), move || {
                if let Some(view) = controller.latest()
                    && agent.get_untracked() != view.agent
                {
                    agent.set(view.agent.clone());
                }
            });
            let link_window = state.clone();
            let link_workspace = workspace.clone();
            let leaf = TerminalLeaf::new(binding.controller, binding.scope, binding.opener)
                .with_file_open(Rc::new(move |target| {
                    let Some(id) = owner.get_untracked() else {
                        return false;
                    };
                    let leaf = link_window.for_leaf(id.0);
                    if !visible.get_untracked()
                        || pin.get_untracked()
                        || !link_window
                            .topology
                            .with_untracked(|tree| tree.contains(id))
                    {
                        return false;
                    }
                    leaf.open_file_link(&link_workspace, target, Some(notifications))
                }))
                .with_focus(octarium_ui_terminal::view::TerminalFocus {
                    register: Rc::new(move |element| {
                        register.register_content_focus(
                            workspace.clone(),
                            PaneItem::Terminal(request),
                            octarium_store::workspaces::layout::FocusTarget::Terminal,
                            Rc::new(move || {
                                element.command("restoreFocus", serde_json::Value::Null)
                            }),
                        )
                    }),
                    focused: Rc::new(move || {
                        observe.observe_content_focus(
                            &observed_workspace,
                            &PaneItem::Terminal(request),
                            octarium_store::workspaces::layout::FocusTarget::Terminal,
                        )
                    }),
                })
                .with_composing(pin)
                .with_external_confirmation()
                .with_external_input_recovery()
                .with_visibility(move || visible.get())
                .with_font(move || TerminalFont {
                    family: Some(family.get()),
                    size: None,
                });
            notifications.terminal_input(request, terminal_input_recovery(leaf.clone(), None));
            let translations = Rc::new(move |message| translate(copy, message));
            let actions = terminal_actions(leaf.clone(), None, translations.clone());
            let tab_state = terminal_tab_state(leaf.clone(), None, translations.clone());
            projections.update(|p| {
                p.insert(
                    request,
                    Projection {
                        request,
                        actions,
                        state: tab_state,
                        agent_kind,
                        agent: computed(move || agent.get()),
                    },
                );
            });
            let focus_state = state.clone();
            set_interval(Duration::from_millis(16), move || {
                focus_state.try_terminal_focus(
                    request,
                    visible.get_untracked() && !occlusion.is_some_and(|o| o.blocked()),
                );
            });
            let focus = element_ref();
            let active = state.clone();
            focus.on_focus_in(move || {
                if let Some(id) = owner.get_untracked() {
                    active.for_leaf(id.0).activate();
                }
            });
            view()
                .element_ref(&focus)
                .absolute()
                .z_index(1)
                .left(move || px(bounds.get().x))
                .top(move || px(bounds.get().y))
                .w(move || px(bounds.get().width))
                .h(move || px(bounds.get().height))
                .overflow_hidden()
                .style_when(move || !visible.get(), |s| s.hidden())
                .child(octarium_ui_theme::native::clip_scope(
                    focus,
                    || 0.0,
                    move || terminal_body(leaf.clone(), None, translations.clone()).into_element(),
                ))
        },
    )
}

fn translate(
    copy: ReadSignal<Rc<std::cell::RefCell<octarium_i18n::I18n>>>,
    message: TerminalPageText,
) -> String {
    copy.with(|i18n| translate_with(i18n, message))
}

fn translate_with(
    copy: &std::cell::RefCell<octarium_i18n::I18n>,
    message: TerminalPageText,
) -> String {
    use MessageId as M;
    use TerminalPageText as T;
    let mut args = Vec::new();
    let id = match message {
        T::Title => M::TerminalTitle,
        T::NotStarted => M::TerminalNotStarted,
        T::Starting => M::TerminalStarting,
        T::Running => M::TerminalRunning,
        T::Exited(None) => M::TerminalExited,
        T::Exited(Some(code)) => {
            args.push(("code", UiValue::Unsigned(code.into())));
            M::TerminalExitedCode
        }
        T::Closing => M::TerminalClosing,
        T::Closed => M::TerminalClosed,
        T::CloseFailed => M::TerminalCloseFailed,
        T::Failed => M::TerminalObservationFailed,
        T::Start => M::TerminalStartAction,
        T::Attach => M::TerminalAttachAction,
        T::Resume => M::TerminalResumeAction,
        T::Close => M::TerminalCloseAction,
        T::Cancel => M::NoticeCancel,
        T::ConfirmCloseTitle => M::TerminalConfirmCloseTitle,
        T::ConfirmCloseDetail => M::TerminalConfirmCloseDetail,
        T::IdleDetail => M::TerminalIdleDetail,
        T::AttachDetail => M::TerminalAttachDetail,
        T::StartingDetail => M::TerminalStartingDetail,
        T::EndedDetail => M::TerminalEndedDetail,
        T::Unavailable => M::TerminalUnavailable,
        T::InputPaused => M::TerminalInputPaused,
        T::WaitingForInputOwner => M::TerminalWaitingForInputOwner,
        T::WaitingForInputOperation => M::TerminalWaitingForInputOperation,
        T::Error(reason) => {
            args.push(("reason", UiValue::Text(reason)));
            M::TerminalFailed
        }
        T::Receipt(receipt) => {
            let operation = match receipt.kind {
                TerminalReceiptKind::Launch => M::TerminalReceiptLaunch,
                TerminalReceiptKind::Attach => M::TerminalReceiptAttach,
                TerminalReceiptKind::Close => M::TerminalReceiptClose,
            };
            args.push((
                "operation",
                UiValue::Text(copy.borrow_mut().tr(operation, &[])),
            ));
            args.push(("request", UiValue::Unsigned(receipt.request)));
            args.push(("generation", UiValue::Unsigned(receipt.generation)));
            match receipt.result {
                Ok(()) => M::TerminalReceiptAccepted,
                Err(reason) => {
                    args.push(("reason", UiValue::Text(reason)));
                    M::TerminalReceiptRejected
                }
            }
        }
    };
    copy.borrow_mut().tr(id, &args)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use octarium_domain::settings::locale::SupportedLocale;
    use octarium_i18n::I18n;
    use octarium_ui_terminal::controller::TerminalReceipt;

    use super::*;

    #[test]
    fn terminal_copy_follows_locale_without_changing_external_payloads() {
        let copy = RefCell::new(I18n::new(SupportedLocale::EnUs));
        let english = translate_with(&copy, TerminalPageText::Title);
        copy.borrow_mut().set_locale(SupportedLocale::ZhCn);
        assert_ne!(english, translate_with(&copy, TerminalPageText::Title));
        let message = translate_with(
            &copy,
            TerminalPageText::Receipt(TerminalReceipt {
                kind: TerminalReceiptKind::Launch,
                request: 123,
                generation: 456,
                result: Err("verbatim daemon payload".into()),
            }),
        );
        assert!(message.contains("123"));
        assert!(message.contains("456"));
        assert!(message.contains("verbatim daemon payload"));
    }
}
