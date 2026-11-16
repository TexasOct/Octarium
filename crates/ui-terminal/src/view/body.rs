//! Header-free Modern body and shell projections over one retained observation.
use std::{cell::Cell, rc::Rc, time::Duration};

use nsh_core::prelude::*;
use octarium_ui_theme::style::{self, ColorRole, ModernStyled, space, typography};

use super::{
    COMPONENT, EVENT, FRAME_PROP, TerminalLeaf, host, next_request,
    page::{TerminalPageCopy, TerminalPageText, state_copy},
    protocol,
};
use crate::controller::{TerminalReceipt, TerminalReceiptKind, TerminalState};

/// Retained UI custody of one explicit process-close decision. Submission never
/// means completion; an admitted error cannot prove the remote process survived.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TerminalClosePhase {
    Confirming,
    Pending,
    Unknown(String),
    /// Synchronous admission refusal: no close command was admitted.
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerminalCloseDecision {
    pub generation: u64,
    pub request: Option<u64>,
    pub phase: TerminalClosePhase,
}

/// Availability and explicit process operations for PaneOptions. `close` opens
/// the body's decision, never closes a tab or directly closes a process.
#[derive(Clone)]
pub struct TerminalActions {
    pub can_launch: Memo<bool>,
    pub can_attach: Memo<bool>,
    pub can_close: Memo<bool>,
    /// A feature-owned decision takes Escape priority over shell overlays.
    pub confirmation_open: Memo<bool>,
    /// Exact capture and truthful settlement phase for the one global Dialog.
    pub close_decision: Memo<Option<TerminalCloseDecision>>,
    /// Exact retained-generation decision for an external window Dialog.
    pub can_confirm_close: Memo<bool>,
    pub can_cancel_close: Memo<bool>,
    pub confirm_close: Rc<dyn Fn()>,
    pub cancel_close: Rc<dyn Fn()>,
    pub launch: Rc<dyn Fn()>,
    pub attach: Rc<dyn Fn()>,
    pub close: Rc<dyn Fn()>,
}

/// One exact failure of this retained mount, not an authority to acknowledge a
/// later failure with identical text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerminalInputFailure {
    pub id: u64,
    pub message: String,
}

/// The shell chooses presentation; recovery authority stays with the feature.
#[derive(Clone)]
pub struct TerminalInputRecovery {
    pub failure: Memo<Option<TerminalInputFailure>>,
    pub can_resume: Memo<bool>,
    pub resume: Rc<dyn Fn(u64)>,
}

pub fn terminal_input_recovery(leaf: TerminalLeaf, attach: Option<u64>) -> TerminalInputRecovery {
    let observed = observation(&leaf, attach);
    let failure_id = observed.failure_id;
    let message = observed.failure;
    let composing = observed.composing;
    let reset_ready = observed.can_resume;
    let failure = computed(move || {
        failure_id.get().map(|id| TerminalInputFailure {
            id,
            message: message.get().unwrap_or_default(),
        })
    });
    let can_resume =
        computed(move || failure_id.get().is_some() && reset_ready.get() && !composing.get());
    let weak = Rc::downgrade(&leaf.observation);
    let alive = observed.alive;
    let owner = observed.owner;
    let resume = Rc::new(move |id| {
        // Toasts may outlive a retained mount or capture an earlier failure.
        // Check liveness before touching any owner-scoped reactive value.
        if !alive.get() || !owner.is_live() || !can_resume.get() || failure_id.get() != Some(id) {
            return;
        }
        let host = weak
            .upgrade()
            .and_then(|shared| shared.borrow().as_ref().and_then(|o| o.host.clone()));
        if host.is_some_and(|host| host.resume(id)) {
            batch(|| {
                message.set(None);
                failure_id.set(None);
            });
        }
    });
    TerminalInputRecovery {
        failure,
        can_resume,
        resume,
    }
}

/// Observation facts for the tab, not process-operation admission.
/// Closing is deliberately distinct: it may follow Launching or Exited too.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TerminalTabState {
    NotStarted,
    Starting,
    Running,
    Closing,
    Exited,
    Failed,
}

/// All three functions must use clones of one leaf under one retained owner,
/// with the same `attach` identity. Dropping that owner only detaches observation.
/// A retired leaf is not reusable: a new mount needs a fresh `TerminalLeaf`.
pub fn terminal_actions(
    leaf: TerminalLeaf,
    attach: Option<u64>,
    _copy: TerminalPageCopy,
) -> TerminalActions {
    let observation = observation(&leaf, attach);
    let available = observation.available;
    let alive = observation.alive.clone();
    let status = observation.status;
    let composing = observation.composing;
    let entry_pending = observation.entry_pending;
    let close_pending = observation.close_pending;
    let confirmation = observation.confirmation;
    let can_enter = computed(move || {
        alive.get()
            && available
            && !entry_pending.get()
            && !composing.get()
            && status.get().is_some_and(|s| s.can_start)
    });
    let can_launch = computed(move || attach.is_none() && can_enter.get());
    let can_attach = computed(move || attach.is_some() && can_enter.get());
    let alive = observation.alive.clone();
    let mounted = observation.body_mounted;
    let can_close = computed(move || {
        alive.get()
            && available
            && mounted.get()
            && !composing.get()
            && !close_pending.get()
            && confirmation.get().is_none()
            && status.get().is_some_and(|s| {
                s.generation != 0
                    && matches!(s.state, TerminalState::Running | TerminalState::Exited)
            })
    });
    let enter: Rc<dyn Fn()> = {
        let custody = Rc::new(std::cell::RefCell::new(Some((
            leaf.controller.clone(),
            leaf.scope.clone(),
            leaf.opener.clone(),
        ))));
        let retiring = custody.clone();
        cleanup(move || {
            retiring.borrow_mut().take();
        });
        let alive = observation.alive.clone();
        let requests = observation.requests.clone();
        let failure = observation.failure;
        Rc::new(move || {
            // Never access owner-scoped signals after retirement, even through
            // an external shell callback that outlived its menu.
            if !alive.get() || !can_enter.get() {
                return;
            }
            let Some((controller, scope, opener)) = custody.borrow().clone() else {
                return;
            };
            entry_pending.set(true);
            let request = next_request(&requests);
            let result = match attach {
                Some(id) => controller.attach(request, scope, opener, id),
                None => controller.launch(request, scope, opener),
            };
            if let Err(error) = result {
                // This observation is one-shot, including admission failure.
                failure.set(Some(error));
            }
        })
    };
    let can_confirm_close = computed(move || {
        !composing.get()
            && !close_pending.get()
            && status.get().is_some_and(|s| {
                s.generation != 0
                    && confirmation.get().is_some_and(|d| {
                        d.generation == s.generation && d.phase == TerminalClosePhase::Confirming
                    })
                    && matches!(s.state, TerminalState::Running | TerminalState::Exited)
            })
    });
    let can_cancel_close = computed(move || {
        !composing.get()
            && confirmation.get().is_some_and(|d| {
                matches!(
                    d.phase,
                    TerminalClosePhase::Confirming | TerminalClosePhase::Failed(_)
                )
            })
    });
    let confirm_close = {
        let alive = observation.alive.clone();
        let requests = observation.requests.clone();
        let failure = observation.failure;
        let controller = Rc::new(std::cell::RefCell::new(Some(leaf.controller.clone())));
        let retiring = controller.clone();
        cleanup(move || {
            retiring.borrow_mut().take();
        });
        Rc::new(move || {
            if !alive.get() || !can_confirm_close.get() {
                return;
            }
            let Some(controller) = controller.borrow().clone() else {
                return;
            };
            let Some(mut decision) = confirmation.get() else {
                return;
            };
            if decision.generation != controller.generation() {
                return;
            }
            let request = next_request(&requests);
            decision.request = Some(request);
            decision.phase = TerminalClosePhase::Pending;
            // Publish retained custody BEFORE admission, including reentrant UI
            // reads. This latch is never reset: even a refusal exposes no retry.
            batch(|| {
                close_pending.set(true);
                confirmation.set(Some(decision.clone()));
            });
            if let Err(error) = controller.close(request, decision.generation) {
                decision.phase = TerminalClosePhase::Failed(error.clone());
                batch(|| {
                    failure.set(Some(error));
                    confirmation.set(Some(decision));
                });
            }
        }) as Rc<dyn Fn()>
    };
    let cancel_close = {
        let alive = observation.alive.clone();
        Rc::new(move || {
            if alive.get() && can_cancel_close.get() {
                confirmation.set(None);
            }
        }) as Rc<dyn Fn()>
    };
    TerminalActions {
        can_confirm_close,
        can_cancel_close,
        confirm_close,
        cancel_close,
        can_launch,
        can_attach,
        can_close,
        confirmation_open: computed(move || confirmation.get().is_some()),
        close_decision: computed(move || confirmation.get()),
        launch: {
            let enter = enter.clone();
            let alive = observation.alive.clone();
            Rc::new(move || {
                if alive.get() && can_launch.get() {
                    enter();
                }
            })
        },
        attach: {
            let alive = observation.alive.clone();
            Rc::new(move || {
                if alive.get() && can_attach.get() {
                    enter();
                }
            })
        },
        close: {
            let alive = observation.alive.clone();
            Rc::new(move || {
                if alive.get()
                    && can_close.get()
                    && let Some(status) = status.get()
                {
                    confirmation.set(Some(TerminalCloseDecision {
                        generation: status.generation,
                        request: None,
                        phase: TerminalClosePhase::Confirming,
                    }));
                }
            })
        },
    }
}

/// Shares the body's status observer. No mount-time launch or attach.
pub fn terminal_tab_state(
    leaf: TerminalLeaf,
    attach: Option<u64>,
    _copy: TerminalPageCopy,
) -> Memo<TerminalTabState> {
    observation(&leaf, attach).tab_state
}

/// Metadata shares the exact body's observer, including agent-only daemon reads.
pub fn terminal_agent(
    leaf: TerminalLeaf,
    attach: Option<u64>,
) -> Memo<Option<std::sync::Arc<octarium_api::terminal_agents::TerminalAgentSnapshot>>> {
    let status = observation(&leaf, attach).status;
    computed(move || {
        status.with(|s| {
            s.as_ref().and_then(|s| {
                if s.state == TerminalState::Running {
                    s.agent.clone()
                } else {
                    None
                }
            })
        })
    })
}

#[derive(Clone)]
pub(super) struct Observation {
    owner: Owner,
    attach: Option<u64>,
    alive: Rc<Cell<bool>>,
    available: bool,
    host: Option<Rc<host::Host>>,
    status: Signal<Option<host::Status>>,
    frame: Signal<Option<super::mailbox::Notice>>,
    geometry: Signal<Option<protocol::Geometry>>,
    stroke: Signal<Option<protocol::StrokeReset>>,
    failure: Signal<Option<String>>,
    failure_id: Signal<Option<u64>>,
    can_resume: Signal<bool>,
    receipt: Signal<Option<TerminalReceipt>>,
    close_receipt: Signal<Option<TerminalReceipt>>,
    composing: Signal<bool>,
    confirmation: Signal<Option<TerminalCloseDecision>>,
    entry_pending: Signal<bool>,
    close_pending: Signal<bool>,
    body_mounted: Signal<bool>,
    requests: Rc<Cell<u64>>,
    tab_state: Memo<TerminalTabState>,
}

fn observation(leaf: &TerminalLeaf, attach: Option<u64>) -> Observation {
    observation_with(leaf, attach, || host::Host::start(leaf.controller.clone()))
}

fn observation_with(
    leaf: &TerminalLeaf,
    attach: Option<u64>,
    mount: impl FnOnce() -> Result<Rc<host::Host>, String>,
) -> Observation {
    // End the short RefCell borrow before starting a worker or registering an
    // owner cleanup. No borrow is held by a callback or across PTY operations.
    let existing = leaf.observation.borrow().clone();
    if let Some(existing) = existing {
        assert!(
            existing.alive.get() && existing.owner.is_live(),
            "terminal leaf owner retired"
        );
        assert_eq!(
            existing.owner,
            Owner::current(),
            "terminal projections require one retained owner"
        );
        assert_eq!(
            existing.attach, attach,
            "terminal projections require one attach identity"
        );
        return existing;
    }
    let owner = Owner::current();
    assert!(
        owner.is_live(),
        "terminal projections require a live retained owner"
    );
    initialize(leaf, attach, mount())
}

fn initialize(
    leaf: &TerminalLeaf,
    attach: Option<u64>,
    mounted: Result<Rc<host::Host>, String>,
) -> Observation {
    let observation = Observation::new(
        attach,
        mounted.is_ok(),
        mounted.as_ref().ok().cloned(),
        mounted.err(),
    );
    install_retirement(leaf, &observation);
    let status = observation.status;
    let confirmation = observation.confirmation;
    effect(move || {
        if confirmation.get().is_some_and(|decision| {
            decision.phase == TerminalClosePhase::Confirming
                && status.get().is_none_or(|s| {
                    decision.generation != s.generation
                        || !matches!(s.state, TerminalState::Running | TerminalState::Exited)
                })
        }) {
            confirmation.set(None);
        }
    });
    if let Some(host) = &observation.host {
        let polling = host.clone();
        let observed = observation.clone();
        let visibility = leaf.visible.clone();
        let display = host.clone();
        let observed_composing = observation.composing;
        effect(move || {
            // Marked text pins both input owner and display until composition ends.
            display.set_display_active(
                observed_composing.get() || visibility.as_ref().is_none_or(|visible| visible()),
            )
        });
        set_interval(Duration::from_millis(16), move || {
            if observed.alive.get()
                && let Some(update) = polling.poll()
            {
                observed.update(update);
            }
        });
    }
    *leaf.observation.borrow_mut() = Some(observation.clone());
    observation
}

fn publish_composition(observed: &Observation, shell: Option<Signal<bool>>, marked: bool) {
    if !observed.alive.get() || !observed.owner.is_live() {
        return;
    }
    batch(|| {
        observed.composing.set(marked);
        if let Some(pin) = shell {
            pin.set(marked);
        }
    });
}
fn install_retirement(leaf: &TerminalLeaf, observation: &Observation) {
    let alive = observation.alive.clone();
    let shell_composing = leaf.composing;
    let stopping = observation.host.as_ref().map(|host| host.stop_guard());
    let weak = Rc::downgrade(&leaf.observation);
    cleanup(move || {
        alive.set(false);
        if let Some(pin) = shell_composing {
            // Children are freed before cleanup. Parent-owned pins still need
            // clearing; a same-owner pin has no surviving consumer.
            pin.try_set(false);
        }
        if let Some(stopping) = stopping {
            stopping.stop();
        }
        // Retire the host without making a controller close request. The leaf
        // retains only a tombstone; callbacks cannot resurrect this mount.
        if let Some(shared) = weak.upgrade()
            && let Some(observation) = shared.borrow_mut().as_mut()
        {
            observation.host = None;
        }
    });
}

impl Observation {
    fn new(
        attach: Option<u64>,
        available: bool,
        host: Option<Rc<host::Host>>,
        failure: Option<String>,
    ) -> Self {
        let status = signal(None::<host::Status>);
        Self {
            owner: Owner::current(),
            attach,
            alive: Rc::new(Cell::new(true)),
            available,
            host,
            status,
            frame: signal(None),
            geometry: signal(None),
            stroke: signal(None),
            failure: signal(failure),
            failure_id: signal(None),
            can_resume: signal(false),
            receipt: signal(None),
            close_receipt: signal(None),
            composing: signal(false),
            confirmation: signal(None),
            entry_pending: signal(false),
            close_pending: signal(false),
            body_mounted: signal(false),
            requests: Rc::new(Cell::new(0)),
            tab_state: computed(move || {
                if available {
                    tab_state(status.get().map(|s| s.state))
                } else {
                    TerminalTabState::Failed
                }
            }),
        }
    }

    fn update(&self, update: host::Update) {
        if !self.alive.get() || !self.owner.is_live() {
            return;
        }
        batch(|| {
            self.can_resume.set(update.can_resume);
            // Pre-admission rejection sent no bytes. Once the bounded queue
            // can accept again its old notice is obsolete; exact IO failures
            // remain pinned until the user acknowledges their failure token.
            if update.admission_ready && self.failure_id.get().is_none() {
                self.failure.set(None);
            }
            self.settle_decision(update.status.as_ref(), update.close_receipt.as_ref());
            if let Some(next) = update.stroke {
                self.stroke.set(Some(next));
            }
            if let Some(next) = update.geometry {
                self.geometry.set(Some(next));
            }
            if let Some(next) = update.frame {
                self.frame.set(Some(next));
            }
            if let Some(next) = update.status {
                self.status.set(Some(next));
            }
            if let Some(next) = update.terminal_receipt {
                self.receipt.set(Some(next));
            }
            if let Some(next) = update.close_receipt {
                self.close_receipt.set(Some(next));
            }
            if let Some((id, message)) = update.failure {
                self.failure.set(Some(message));
                self.failure_id.set(Some(id));
            }
        });
    }

    fn settle_decision(&self, status: Option<&host::Status>, receipt: Option<&TerminalReceipt>) {
        let Some(mut decision) = self.confirmation.get() else {
            return;
        };
        if !matches!(
            decision.phase,
            TerminalClosePhase::Pending | TerminalClosePhase::Unknown(_)
        ) {
            return;
        }
        // Only the original request's Close receipt is completion evidence. A
        // Closed status alone (or another operation/generation) cannot release
        // the Dialog's focus custody. The controller documents Err as either
        // failure OR unknown; never turn that into cancellable definitive failure.
        if let Some(receipt) = receipt.filter(|r| {
            r.kind == TerminalReceiptKind::Close
                && Some(r.request) == decision.request
                && r.generation == decision.generation
        }) {
            match &receipt.result {
                Ok(()) => self.confirmation.set(None),
                Err(error) => {
                    decision.phase = TerminalClosePhase::Unknown(error.clone());
                    self.confirmation.set(Some(decision));
                }
            }
        } else if let Some(status) = status.filter(|s| s.generation == decision.generation)
            && matches!(
                status.state,
                TerminalState::Closing | TerminalState::CloseFailed | TerminalState::Failed
            )
            && let Some(reason) = &status.detail
        {
            decision.phase = TerminalClosePhase::Unknown(reason.clone());
            self.confirmation.set(Some(decision));
        }
    }
}

fn tab_state(state: Option<TerminalState>) -> TerminalTabState {
    match state {
        None | Some(TerminalState::Idle) => TerminalTabState::NotStarted,
        Some(TerminalState::Launching) => TerminalTabState::Starting,
        Some(TerminalState::Running) => TerminalTabState::Running,
        Some(TerminalState::Closing) => TerminalTabState::Closing,
        Some(TerminalState::Exited | TerminalState::Closed) => TerminalTabState::Exited,
        Some(TerminalState::CloseFailed | TerminalState::Failed) => TerminalTabState::Failed,
    }
}

/// Header-free body: one persistent native grid, honest status, explicit input
/// resume and the process-close decision. PaneHeader/tab chrome belongs to shell.
pub fn terminal_body(
    leaf: TerminalLeaf,
    attach: Option<u64>,
    copy: TerminalPageCopy,
) -> impl IntoElement {
    let observed = observation(&leaf, attach);
    let native_ref = element_ref();
    let focus = leaf.focus.clone();
    if let Some(focus) = &focus {
        (focus.register)(native_ref);
        set_interval(std::time::Duration::from_millis(100), move || {
            native_ref.command("observeFocus", serde_json::Value::Null)
        });
    }
    assert!(
        !observed.body_mounted.get(),
        "terminal leaf body already mounted"
    );
    observed.body_mounted.set(true);
    let Observation {
        available,
        status,
        frame,
        geometry,
        stroke,
        failure,
        failure_id,
        confirmation,
        ..
    } = observed.clone();
    let actions = terminal_actions(leaf.clone(), attach, copy.clone());
    let can_cancel = actions.can_cancel_close;
    let confirmable = actions.can_confirm_close;
    let external_confirmation = leaf.external_confirmation;
    let external_input_recovery = leaf.external_input_recovery;
    // A PTY error can also be repeated in controller status. Keep unrelated
    // lifecycle detail, but do not duplicate the active pause inside the body.
    let inline_detail = computed(move || {
        let detail = status.get().and_then(|s| s.detail)?;
        if external_input_recovery
            && failure_id.get().is_some()
            && failure
                .get()
                .is_some_and(|message| message.starts_with(&detail))
        {
            None
        } else {
            Some(detail)
        }
    });
    let recovery = terminal_input_recovery(leaf.clone(), attach);
    effect({
        let cancel = actions.cancel_close.clone();
        move || {
            if !external_confirmation && can_cancel.get() {
                let cancel = cancel.clone();
                on_key("escape", move |_| cancel());
            }
        }
    });
    let show_grid = computed(move || {
        available
            && status.get().is_some_and(|s| {
                matches!(
                    s.state,
                    TerminalState::Running
                        | TerminalState::Exited
                        | TerminalState::Closing
                        | TerminalState::CloseFailed
                )
            })
    });
    let occlusion = use_context::<octarium_ui_theme::occlusion::Occlusion>();
    let shell_composing = leaf.composing;
    let composition_observation = observed.clone();
    let owner = observed.owner;
    let grid: AnyElement = match observed.host.clone() {
        Some(host) => {
            let alive = observed.alive.clone();
            let controller = leaf.controller.clone();
            let grid = native(COMPONENT)
                .prop("focusBlocked", move || {
                    serde_json::json!(occlusion.is_some_and(|o| o.blocked()))
                })
                .element_ref(&native_ref)
                .prop("theme", move || {
                    let theme = super::presentation::Theme::new(nsh_core::element::dark());
                    controller.set_default_colors(theme.foreground, theme.background);
                    serde_json::to_value(theme).expect("terminal theme")
                })
                .prop("stroke", move || {
                    stroke
                        .get()
                        .and_then(|v| serde_json::to_value(v).ok())
                        .unwrap_or(serde_json::Value::Null)
                })
                .prop("geometry", move || {
                    geometry
                        .get()
                        .and_then(|v| serde_json::to_value(v).ok())
                        .unwrap_or(serde_json::Value::Null)
                })
                .prop("displayActive", {
                    let visible = leaf.visible.clone();
                    let composing = observed.composing;
                    move || {
                        serde_json::Value::Bool(
                            composing.get() || visible.as_ref().is_none_or(|visible| visible()),
                        )
                    }
                })
                .prop(FRAME_PROP, move || {
                    frame
                        .get()
                        .and_then(|notice| serde_json::to_value(notice).ok())
                        .unwrap_or(serde_json::Value::Null)
                })
                .on_native_event(move |event: &NativeEvent| {
                    if !alive.get() || !owner.is_live() {
                        return;
                    }
                    if event.name.as_ref() == "focused" {
                        if let Some(focus) = &focus {
                            (focus.focused)();
                        }
                        return;
                    }
                    if event.name.as_ref() == super::COMPOSITION_EVENT {
                        if let Some(marked) = event.data.as_bool() {
                            publish_composition(&composition_observation, shell_composing, marked);
                        }
                        return;
                    }
                    if event.name.as_ref() != EVENT {
                        return;
                    }
                    let result = serde_json::from_value::<protocol::Event>(event.data.clone())
                        .map_err(|error| error.to_string())
                        .and_then(|event| host.submit(event));
                    if let Err(error) = result
                        && failure_id.get().is_none()
                    {
                        // Refused keys while paused do not replace the exact
                        // failure or republish its recovery toast.
                        failure.set(Some(error));
                    }
                });
            let grid = match leaf.font.clone() {
                Some(font) => grid.prop("font", move || {
                    let font = font();
                    serde_json::to_value(protocol::Font {
                        family: font.family,
                        size: font.size,
                    })
                    .unwrap_or(serde_json::Value::Null)
                }),
                None => grid,
            };
            octarium_ui_theme::native::present(
                grid,
                view().flex_1().w_full().min_w(px(0.0)).min_h(px(0.0)),
                |grid| grid.flex_1().w_full().min_w(px(0.0)).min_h(px(0.0)),
            )
        }
        None => view().into_element(),
    };
    let confirm = view()
        .flex_col()
        .flex_none()
        .gap(px(space::SM))
        .p(px(space::MD))
        .modern_inset()
        .style_when(
            move || external_confirmation || confirmation.get().is_none(),
            |s| s.hidden(),
        )
        .child(
            text({
                let copy = copy.clone();
                move || copy(TerminalPageText::ConfirmCloseTitle)
            })
            .modern_type(typography::UI),
        )
        .child(
            text({
                let copy = copy.clone();
                move || copy(TerminalPageText::ConfirmCloseDetail)
            })
            .modern_secondary(),
        )
        .child(
            view()
                .flex_row()
                .gap(px(space::SM))
                .child(
                    style::label_action("close")
                        .accessibility_label({
                            let copy = copy.clone();
                            move || Some(copy(TerminalPageText::Cancel).into())
                        })
                        .disabled(move || !can_cancel.get())
                        .on_press({
                            let cancel = actions.cancel_close.clone();
                            move || cancel()
                        })
                        .child(text({
                            let copy = copy.clone();
                            move || copy(TerminalPageText::Cancel)
                        })),
                )
                .child(
                    style::label_action("square")
                        .text_color(style::color(ColorRole::Danger))
                        .accessibility_label({
                            let copy = copy.clone();
                            move || Some(copy(TerminalPageText::Close).into())
                        })
                        .disabled(move || !confirmable.get())
                        .on_press({
                            let confirm = actions.confirm_close.clone();
                            move || confirm()
                        })
                        .child(text({
                            let copy = copy.clone();
                            move || copy(TerminalPageText::Close)
                        })),
                ),
        );
    let notify = use_context::<super::TerminalFeedback>();
    let last = std::cell::RefCell::new(Vec::new());
    effect({
        let copy = copy.clone();
        move || {
            use octarium_ui_theme::design::FeedbackLevel;
            let mut messages = Vec::new();
            if !(external_input_recovery && failure_id.get().is_some())
                && let Some(error) = failure.get()
            {
                messages.push((copy(TerminalPageText::Error(error)), FeedbackLevel::Error));
            }
            if let Some(detail) = inline_detail.get() {
                messages.push((
                    copy(TerminalPageText::Error(detail)),
                    FeedbackLevel::Warning,
                ));
            }
            if let Some(reason) = status.get().and_then(|s| s.input_wait) {
                use crate::controller::PointerClaimError;
                messages.push((
                    copy(match reason {
                        PointerClaimError::OwnedByOtherMount => {
                            TerminalPageText::WaitingForInputOwner
                        }
                        PointerClaimError::PendingOperation => {
                            TerminalPageText::WaitingForInputOperation
                        }
                        PointerClaimError::GenerationChanged => TerminalPageText::StartingDetail,
                    }),
                    FeedbackLevel::Info,
                ));
            }
            let mut unique = Vec::new();
            messages.retain(|message| {
                if unique.contains(&message.0) {
                    false
                } else {
                    unique.push(message.0.clone());
                    true
                }
            });
            if let Some(notify) = &notify {
                for (message, level) in &messages {
                    if !message.is_empty() && !last.borrow().contains(&(message.clone(), *level)) {
                        (notify.0)(message.clone(), *level);
                    }
                }
            }
            *last.borrow_mut() = messages;
        }
    });
    // Standalone embedders without a host recovery toast retain the explicit
    // Resume action. The production host supplies that action in its toast.
    let recovery_action = view()
        .style_when(
            move || external_input_recovery || failure_id.get().is_none(),
            |s| s.hidden(),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(space::SM))
                .style_when(
                    move || external_input_recovery || failure_id.get().is_none(),
                    |s| s.hidden(),
                )
                .child(
                    text({
                        let copy = copy.clone();
                        move || copy(TerminalPageText::InputPaused)
                    })
                    .modern_secondary(),
                )
                .child(
                    style::label_action("refresh-cw")
                        .accessibility_label({
                            let copy = copy.clone();
                            move || Some(copy(TerminalPageText::Resume).into())
                        })
                        .disabled(move || !recovery.can_resume.get())
                        .on_press({
                            let resume = recovery.resume.clone();
                            move || {
                                if let Some(id) = failure_id.get() {
                                    resume(id);
                                }
                            }
                        })
                        .child(text({
                            let copy = copy.clone();
                            move || copy(TerminalPageText::Resume)
                        })),
                ),
        );
    let notice_text = computed({
        let copy = copy.clone();
        move || {
            if show_grid.get() {
                return None;
            }
            let state = status.get().map_or(TerminalState::Idle, |s| s.state);
            let title = if available {
                state_copy(state, status.get().and_then(|s| s.exit))
            } else {
                TerminalPageText::Unavailable
            };
            let detail = if !available {
                TerminalPageText::Error(failure.get().unwrap_or_default())
            } else {
                match state {
                    TerminalState::Launching => TerminalPageText::StartingDetail,
                    TerminalState::Idle if attach.is_some() => TerminalPageText::AttachDetail,
                    TerminalState::Idle => TerminalPageText::IdleDetail,
                    _ => TerminalPageText::EndedDetail,
                }
            };
            Some((copy(title), copy(detail)))
        }
    });
    let notice = dynamic(move || match notice_text.get() {
        Some((title, detail)) => style::empty_state("terminal", &title, &detail),
        None => view(),
    });
    // Entry operations live only in PaneOptions. No duplicate page/header/tab.
    view()
        .flex_col()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .modern_pane()
        // The retained Dock ancestor owns the outline and lower-corner clip.
        // An independent body radius would introduce a second top seam.
        .rounded_none()
        .when(!external_confirmation, |s| s.child(confirm))
        .child(recovery_action)
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .min_h(px(0.0))
                .style_when(move || !show_grid.get(), |s| s.hidden())
                .child(grid),
        )
        .child(notice)
}

#[cfg(test)]
mod tests;
