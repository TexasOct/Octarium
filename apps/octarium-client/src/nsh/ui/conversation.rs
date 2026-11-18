//! Reading surface: the selected session's transcript and input frame.
//!
//! The retained native composer is mounted once below the reading column;
//! model and layout updates change its proposal, not its native identity.

mod paging;
mod state;

use nsh_core::prelude::*;
use octarium_i18n::message::MessageId;
use octarium_ui_message::{
    rows::TranscriptRow,
    view::{Disclosures, Reading, RowStyle},
};
use octarium_ui_sessions::composer::view::panel;
use octarium_ui_theme::style::{self, ModernStyled, dimension, space};

use self::state::{retire_disclosures, set_follow};
use crate::nsh::{
    ui::shell::layout::Layout,
    window::{ViewState, session::hosts::SessionHost},
};

/// Presentation shared by the real retained panel and its lifecycle probes.
/// All reads must remain reactive: retained hosts can change placement owners.
pub(crate) fn conversation_transition(
    state: &ViewState,
    host: Option<&SessionHost>,
) -> Option<MessageId> {
    let Some(host) = host else {
        return state.session_transition(); // Pane fallback remains leaf-local.
    };
    let owner = state.for_leaf(state.host_leaf(&host.id)?.0);
    if owner.selected.get().as_ref() != Some(&host.id.key) || !owner.session_surface.get() {
        return None;
    }
    owner.session_transition()
}

/// The reading pane: one scrollable column, inserted by the Modern reading measure.
pub(crate) fn conversation(
    state: ViewState,
    layout: Layout,
    reading_visible: Memo<bool>,
    host: Option<crate::nsh::window::session::hosts::SessionHost>,
    ui_font_family: Memo<Option<String>>,
    copy: ReadSignal<std::rc::Rc<std::cell::RefCell<octarium_i18n::I18n>>>,
) -> impl IntoElement {
    let hosts = computed(move || host.clone().into_iter().collect());
    conversation_reading(
        state,
        layout,
        reading_visible,
        hosts,
        false,
        ui_font_family,
        copy,
    )
}

/// Stable reading owner; native composer hosts remain independently keyed.
pub(crate) fn conversation_reading(
    state: ViewState,
    layout: Layout,
    reading_visible: Memo<bool>,
    hosts: Memo<Vec<SessionHost>>,
    mount_hosts: bool,
    ui_font_family: Memo<Option<String>>,
    copy: ReadSignal<std::rc::Rc<std::cell::RefCell<octarium_i18n::I18n>>>,
) -> impl IntoElement {
    // Reactive reads are captured as `Memo`s: the layout itself is not `'static`.
    let inset = layout.inset;
    let short = layout.short;
    let available_height = signal(0.0_f32);
    let conversation_visible = layout.conversation_visible;
    let model = state.model;
    let session_key =
        computed(move || hosts.with(|hosts| hosts.first().map(|host| host.id.key.clone())));
    let session = computed(move || {
        let key = session_key.get()?;
        model.with(|model| model.sessions.iter().find(|row| row.key == key).cloned())
    });
    let rows = computed(move || {
        session
            .get()
            .map(|row| row.transcript.as_ref().clone())
            .unwrap_or_default()
    });
    let disclosures: Disclosures = signal(std::collections::HashMap::new());
    let namespaces = signal(std::collections::HashMap::new());
    effect(move || {
        let Some(session) = session.get() else { return };
        // A temporarily empty projection is not proof of source retirement.
        if session.transcript.is_empty() {
            return;
        }
        let namespace = session.reading_namespace;
        let previous = namespaces.with_untracked(|known| known.get(&session.key).copied());
        if previous != Some(namespace) {
            namespaces.update(|known| {
                known.insert(session.key.clone(), namespace);
            });
        }
        retire_disclosures(disclosures, &session.transcript, namespace, previous);
    });
    let source = computed(move || {
        session.get().map(|row| {
            // Runtime/opening epochs fence operations, not reading ownership.
            // The namespace is the window owner's published identity: it exists
            // before the first message and changes only on explicit replacement.
            (row.key.clone(), None, Some(row.reading_namespace))
        })
    });
    let admitted = state::admitted_source(source, reading_visible);
    let history_key = source;
    let history_status = computed(move || {
        history_key.get().and_then(|source| {
            model.with(|model| model.history.get(&source.0).map(|view| view.status.clone()))
        })
    });
    let history_has_earlier = computed(move || {
        history_key.get().is_some_and(|source| {
            model.with(|model| {
                model
                    .history
                    .get(&source.0)
                    .is_some_and(|view| view.has_earlier)
            })
        })
    });
    let navigation_view = computed(move || {
        history_key.get().and_then(|source| {
            model.with(|model| model.history.get(&source.0).map(|view| view.navigation))
        })
    });
    let navigating = state.clone();
    let message_navigation = MessageNavigation {
        state: navigation_view,
        generation: signal(0),
        // Local epoch for the user's JumpLatest control: it advances before the
        // command round-trip so the pager, restore and failure fences cannot
        // mistake an in-flight jump for the previous reading position.
        local_jump: signal(0),
        send: std::rc::Rc::new(move |action| {
            if let Some(source) = history_key.get_untracked() {
                navigating.navigate_messages(&source, action);
            }
        }),
    };
    let history_request = state.clone();
    let request_generation = computed(move || model.with(|model| model.request));
    let paging = HistoryPaging {
        status: history_status,
        has_earlier: history_has_earlier,
        request_generation,
        // A history request carries its dispatch generation: the worker must
        // not enqueue a demand admitted under an older publication.
        request: std::rc::Rc::new(move |generation: u64| {
            let Some(source) = history_key.get_untracked() else {
                return Err(octarium_api::ErrorCode::StaleGeneration);
            };
            let status = history_status.get_untracked();
            let demand = match status {
                Some(status)
                    if !status.stale
                        && status.pages > 0
                        && !matches!(status.load, crate::HistoryLoad::Failed(_)) =>
                {
                    crate::HistoryDemand::Older
                }
                _ => crate::HistoryDemand::Tail,
            };
            history_request.request_history(&source, demand, generation)
        }),
    };
    let follow_intents = signal(std::collections::HashMap::new());
    // One ref for the live reading scroll: a replacement source re-attaches it,
    // so the composer's footer can drive the scroll the transcript owns.
    let transcript_ref = element_ref();
    let list_ref = element_ref();
    let registering = state.clone();
    effect(move || {
        let Some(key) = session_key.get() else {
            return;
        };
        let restoring = registering.clone();
        let focus_key = key.clone();
        registering.register_content_focus(
            key.workspace.clone(),
            crate::nsh::ui::dock::pane::PaneItem::Session(key),
            octarium_store::workspaces::layout::FocusTarget::Reading,
            std::rc::Rc::new(move || {
                if hosts.with_untracked(|hosts| {
                    hosts
                        .iter()
                        .any(|host| host.id.key == focus_key && restoring.can_focus_host(host))
                }) {
                    transcript_ref.focus();
                }
            }),
        );
    });
    let observing = state.clone();
    transcript_ref.on_focus_in(move || {
        if let Some(host) = hosts.with_untracked(|hosts| {
            hosts
                .iter()
                .find(|host| observing.can_focus_host(host))
                .cloned()
        }) {
            observing.observe_content_focus(
                &host.id.key.workspace,
                &crate::nsh::ui::dock::pane::PaneItem::Session(host.id.key.clone()),
                octarium_store::workspaces::layout::FocusTarget::Reading,
            );
        }
    });
    // Whether the final row is actually on screen, independent of follow intent:
    // reading back through the stream must never be answered by a control that
    // claims the tail is visible when it is not.
    let at_latest = signal(true);
    let jump_source = source;
    let jump_intents = follow_intents;
    let jump_list = list_ref.clone();
    let jump_navigation = message_navigation.clone();
    let jump_copy = copy;
    // The composer anchors this content-sized action on the shared reading
    // right edge; the transcript's final inset clears its floating hit region.
    let jump_latest = move || {
        let jump_navigation = jump_navigation.clone();
        style::label_action("arrow-down")
            .style_when(
                move || at_latest.get() || rows.get().is_empty(),
                |s| s.hidden(),
            )
            .h(px(dimension::COMPOSER_ACTION))
            .min_h(px(dimension::COMPOSER_ACTION))
            // Shared small-control recipe, independently anchored from Agent.
            .px(px(dimension::COMPOSER_PICKER_INSET_X))
            .gap(px(dimension::COMPOSER_PICKER_GAP))
            .accessibility_label(move || {
                Some(
                    jump_copy
                        .with(|i18n| i18n.borrow_mut().tr(MessageId::SessionJumpLatest, &[]))
                        .into(),
                )
            })
            .on_press(move || {
                let Some(source) = jump_source.get_untracked() else {
                    return;
                };
                // Advance the local jump epoch before changing follow or
                // scrolling: the restore and demand fences see the user's
                // jump immediately, without waiting for the command round-trip.
                (jump_navigation.local_jump).update(|epoch| *epoch = epoch.wrapping_add(1));
                // Follow is a scroll policy, not a history rewrite: keep every
                // loaded row and its disclosure so jumping cannot fold anything.
                set_follow(jump_intents, source, true);
                // The scroll gesture that settles at the end would publish this
                // too, but an already-following intent would suppress it. Tell
                // the pager explicitly; following is not a history rewrite.
                (jump_navigation.send)(crate::nsh::runtime::history::Navigation::Follow(true));
                jump_list.scroll_to_end(false);
            })
            .child(
                text(move || {
                    copy.with(|i18n| i18n.borrow_mut().tr(MessageId::SessionJumpLatest, &[]))
                })
                .modern_secondary(),
            )
    };
    let creating_blocked = state.creating_blocked();
    let opening = computed(move || {
        model.with(|model| matches!(model.status, crate::nsh::model::Status::OpeningWorkspace))
    });
    let transition_state = state.clone();
    let transition = computed(move || {
        let host = hosts.with(|hosts| hosts.first().cloned());
        conversation_transition(&transition_state, host.as_ref())
    });
    let empty_reason = computed(move || {
        let (selected, empty) =
            model.with(|model| (model.selected.is_some(), model.sessions.is_empty()));
        if !selected {
            (
                MessageId::ShellNoWorkspace,
                MessageId::ShellNoWorkspaceDetail,
            )
        } else if empty {
            (MessageId::ShellNoSessions, MessageId::ShellNoSessionsDetail)
        } else {
            (
                MessageId::ShellChooseSession,
                MessageId::ShellChooseSessionDetail,
            )
        }
    });
    let create = state.clone();
    let link_window = state.clone();
    let link_feedback = use_context::<crate::nsh::ui::notifications::Notifications>();
    let root = view()
        .flex_col()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .h_full()
        .on_layout(move |bounds: &Bounds<Points>| {
            let height = bounds.size.height.0;
            if available_height.get_untracked() != height {
                available_height.set(height);
            }
        })
        .style_when(move || !conversation_visible.get(), |s| s.hidden())
        .child(
            view()
                .flex_1()
                .items_center()
                .justify_center()
                .style_when(move || !opening.get(), |s| s.hidden())
                .child(
                    text(move || {
                        copy.with(|i18n| {
                            i18n.borrow_mut().tr(MessageId::StatusOpeningWorkspace, &[])
                        })
                    })
                    .modern_secondary(),
                ),
        )
        .child(
            text(move || {
                copy.with(|i18n| {
                    transition
                        .get()
                        .map(|message| i18n.borrow_mut().tr(message, &[]))
                        .unwrap_or_default()
                })
            })
            .modern_secondary()
            .style_when(move || transition.get().is_none(), |s| s.hidden()),
        )
        .child(each(
            move || {
                if opening.get() || session.get().is_some() || transition.get().is_some() {
                    return Vec::new();
                }
                copy.with(|i18n| {
                    let mut i18n = i18n.borrow_mut();
                    vec![(
                        i18n.tr(empty_reason.get().0, &[]),
                        i18n.tr(empty_reason.get().1, &[]),
                    )]
                })
            },
            |labels| labels.clone(),
            move |labels, _| {
                let (title, detail) = labels.get_untracked();
                let create = create.clone();
                style::empty_state("message-square", &title, &detail).child(
                    style::label_action("plus")
                        .disabled(move || creating_blocked.get())
                        .accessibility_label(move || {
                            Some(
                                copy.with(|i18n| {
                                    i18n.borrow_mut().tr(MessageId::ShellCreateSession, &[])
                                })
                                .into(),
                            )
                        })
                        .on_press(move || create.create_session())
                        .child(text(move || {
                            copy.with(|i18n| {
                                i18n.borrow_mut().tr(MessageId::ShellCreateSession, &[])
                            })
                        })),
                )
            },
        ))
        .child(each(
            move || {
                admitted
                    .get()
                    .filter(|_| !opening.get())
                    .into_iter()
                    .collect::<Vec<_>>()
            },
            |source| source.clone(),
            move |captured, _| {
                let reading = captured.get_untracked();
                let window = link_window.clone();
                provide_context(octarium_ui_text::markdown::FileOpenHost {
                    label: "session".into(),
                    anchor: None,
                    open: std::rc::Rc::new(move |target| {
                        if admitted.get_untracked().as_ref() != Some(&reading)
                            || opening.get_untracked()
                        {
                            return false;
                        }
                        let leaf = hosts.with_untracked(|hosts| {
                            hosts.iter().find_map(|host| {
                                if host.id.key != reading.0 || !window.can_focus_host(host) {
                                    return None;
                                }
                                let id = window.host_leaf(&host.id)?;
                                let leaf = window.for_leaf(id.0);
                                (leaf.session_surface.get_untracked()
                                    && leaf
                                        .selected_host()
                                        .is_some_and(|current| current.id == host.id))
                                .then_some(leaf)
                            })
                        });
                        let Some(leaf) = leaf else {
                            return false;
                        };
                        leaf.open_file_link(&reading.0.workspace, target, link_feedback)
                    }),
                });
                view().flex_col().flex_1().min_h(px(0.0)).child(transcript(
                    captured.get_untracked(),
                    TranscriptContext {
                        source,
                        rows,
                        disclosures,
                        intents: follow_intents,
                        at_latest,
                        transcript_ref,
                        list_ref,
                        paging: Some(paging.clone()),
                        message_navigation: Some(message_navigation.clone()),
                        inset,
                        copy,
                    },
                ))
            },
        ));
    root.child(each(
        move || hosts.get(),
        |host| host.id.clone(),
        move |host, _| {
            let host = host.get_untracked();
            if mount_hosts {
                host.mount();
            }
            let registration = state.clone();
            let observation = state.clone();
            let key = host.id.key.clone();
            let observed_key = key.clone();
            let registering_host = host.clone();
            let observing_host = host.clone();
            let focus = octarium_ui_sessions::composer::view::ComposerFocus {
                register: std::rc::Rc::new(move |element| {
                    let state = registration.clone();
                    let host = registering_host.clone();
                    registration.register_content_focus(
                        key.workspace.clone(),
                        crate::nsh::ui::dock::pane::PaneItem::Session(key.clone()),
                        octarium_store::workspaces::layout::FocusTarget::Composer,
                        std::rc::Rc::new(move || {
                            if state.can_focus_host(&host) {
                                element.command("restoreFocus", serde_json::Value::Null);
                            }
                        }),
                    );
                }),
                focused: std::rc::Rc::new(move || {
                    if observation.can_focus_host(&observing_host) {
                        observation.observe_content_focus(
                            &observed_key.workspace,
                            &crate::nsh::ui::dock::pane::PaneItem::Session(observed_key.clone()),
                            octarium_store::workspaces::layout::FocusTarget::Composer,
                        );
                    }
                }),
            };
            let visible_host = host.clone();
            view()
                .flex_none()
                .min_w(px(0.0))
                .style_when(
                    move || {
                        opening.get()
                            || !(visible_host.composer.composing().get()
                                || session.get().is_some_and(|row| {
                                    row.incarnation == visible_host.id.incarnation
                                }))
                    },
                    |s| s.hidden(),
                )
                .px(move || px(inset.get()))
                .child(panel(
                    host.composer.clone(),
                    jump_latest(),
                    available_height,
                    short,
                    copy,
                    octarium_ui_sessions::composer::view::ComposerOptions {
                        ui_font_family,
                        focus: Some(focus),
                    },
                ))
        },
    ))
}

pub(crate) type ReadingSource = (octarium_api::SessionKey, Option<u64>, Option<u64>);

/// Shared rendering handles for one retained reading column. The complete
/// `ReadingSource` remains the keyed lifetime boundary, not this context.
#[derive(Clone)]
pub(crate) struct HistoryPaging {
    pub(crate) status: Memo<Option<crate::HistoryStatus>>,
    pub(crate) has_earlier: Memo<bool>,
    /// Dispatch generation published with the status. A request admitted under
    /// an older generation is rejected without enqueueing.
    pub(crate) request_generation: Memo<u64>,
    pub(crate) request: std::rc::Rc<dyn Fn(u64) -> Result<(), octarium_api::ErrorCode>>,
}

#[derive(Clone)]
pub(crate) struct MessageNavigation {
    pub(crate) state: Memo<Option<crate::nsh::runtime::history::NavigationView>>,
    pub(crate) generation: Signal<u64>,
    /// Local epoch advanced by the JumpLatest control before its command and
    /// scroll are issued, so effects need not wait for the round-trip.
    pub(crate) local_jump: Signal<u64>,
    pub(crate) send: std::rc::Rc<dyn Fn(crate::nsh::runtime::history::Navigation)>,
}

pub(crate) struct TranscriptContext {
    pub(crate) source: Memo<Option<ReadingSource>>,
    pub(crate) rows: Memo<Vec<TranscriptRow>>,
    pub(crate) disclosures: Disclosures,
    pub(crate) intents: Signal<std::collections::HashMap<ReadingSource, bool>>,
    /// True while the final transcript row is actually inside the viewport.
    pub(crate) at_latest: Signal<bool>,
    pub(crate) transcript_ref: ElementRef,
    pub(crate) list_ref: ElementRef,
    pub(crate) paging: Option<HistoryPaging>,
    pub(crate) message_navigation: Option<MessageNavigation>,
    pub(crate) inset: Memo<f32>,
    pub(crate) copy: ReadSignal<std::rc::Rc<std::cell::RefCell<octarium_i18n::I18n>>>,
}

/// Scroll callbacks are owned by one complete source, independently of the
/// composer. Source replacement disposes queued callbacks on the old scroll.
pub(crate) fn transcript(captured: ReadingSource, context: TranscriptContext) -> impl IntoElement {
    let TranscriptContext {
        source,
        rows,
        disclosures,
        intents,
        at_latest,
        transcript_ref,
        list_ref,
        paging,
        message_navigation,
        inset,
        copy,
    } = context;
    // A replacement source starts at its own reading position; the first scroll
    // event corrects this before it can hide a needed jump control.
    at_latest.set(true);
    let reading = Reading::new(rows);
    let last_offset = signal(Point::<Points>::default());
    let last_shape = signal(None);
    let scroll_paging = paging.clone();
    let feedback_paging = paging.clone();
    let at_start = signal(false);
    let navigation = message_navigation
        .as_ref()
        .map_or_else(|| signal(0_u64), |navigation| navigation.generation);
    let local_jump = message_navigation
        .as_ref()
        .map_or_else(|| signal(0_u64), |navigation| navigation.local_jump);
    let restoring_position = std::rc::Rc::new(std::cell::Cell::new(false));
    let follow_source = captured.clone();
    if let Some(saved) = message_navigation
        .as_ref()
        .and_then(|navigation| navigation.state.get_untracked())
    {
        set_follow(intents, captured.clone(), saved.following);
    }
    // New sources follow initially; returning to a paused source never silently
    // resumes. These are intents only, not a claim of restored reading geometry.
    let follow = computed(move || {
        intents.with(|states| states.get(&follow_source).copied().unwrap_or(true))
    });
    let scroll_source = captured.clone();
    let layout_source = captured.clone();
    #[cfg(feature = "scroll-memory")]
    let memory_probe = use_context::<crate::nsh::diagnostics::scroll_memory::Probe>();
    #[cfg(feature = "scroll-memory")]
    let layout_probe = memory_probe.clone();
    #[cfg(feature = "scroll-memory")]
    let protocol_controls_scroll = memory_probe.is_some();
    #[cfg(not(feature = "scroll-memory"))]
    let protocol_controls_scroll = false;
    // Parent-list splices compensate nonzero offsets. At the exact top there
    // is no native anchor: retain the old first visible row before page I/O.
    let edge_anchor = signal(None::<paging::EdgeAnchor>);
    let edge_request = std::rc::Rc::new(std::cell::Cell::new(0_u64));
    let restore_source = captured.clone();
    let restore_paging = scroll_paging.clone();
    let restore_navigation = message_navigation.clone();
    let reading_owner = Owner::current();
    effect(move || {
        let Some(anchor) = edge_anchor.get() else {
            return;
        };
        // The JumpLatest click advances its epoch before the command or the
        // splice, so drop the old anchor here instead of keeping it alive until
        // the page arrives.
        let local_jump_epoch = restore_navigation
            .as_ref()
            .map_or(0, |navigation| navigation.local_jump.get());
        if anchor.local_jump_epoch != local_jump_epoch {
            edge_anchor.set(None);
            return;
        }
        let status = restore_paging
            .as_ref()
            .and_then(|paging| paging.status.get());
        let Some(status) = status else { return };
        if paging::loading(status.load) {
            return;
        }
        if matches!(status.load, crate::HistoryLoad::Failed(_)) {
            // Explicit retry captures before Loading is published; the old
            // Failed observation must not immediately discard that new anchor.
            return;
        }
        if status.cache_revision == anchor.revision {
            return;
        }
        let restore_source = restore_source.clone();
        let restore_navigation = restore_navigation.clone();
        // Let the keyed splice finish before installing a measured index pin;
        // a pin issued before that splice would be cleared by list mutation.
        // The effect clears its own pending signal and reruns. Put the task
        // under the source owner, not the computation that is about to clean up.
        reading_owner.run(|| {
            spawn(async move {
                let _ = list_ref.measure_scroll_position().await;
                let local_jump_epoch = restore_navigation
                    .as_ref()
                    .map_or(0, |navigation| navigation.local_jump.get_untracked());
                let jumped = restore_navigation
                    .as_ref()
                    .and_then(|navigation| navigation.state.get_untracked())
                    .is_some_and(|state| state.latest_revision > anchor.latest_revision)
                    || local_jump_epoch != anchor.local_jump_epoch;
                if source.get_untracked().as_ref() != Some(&restore_source)
                    || jumped
                    || anchor.scroll_y > 1.0
                    || last_offset.get_untracked().y.0 > 1.0
                {
                    // A nonzero offset is already compensated by the parent
                    // list's native splice. Only the hard top has no native
                    // anchor, so only that case may install an index pin.
                    if edge_anchor
                        .get_untracked()
                        .is_some_and(|current| current.request == anchor.request)
                    {
                        edge_anchor.set(None);
                    }
                    return;
                }
                if let Some(index) =
                    rows.with_untracked(|rows| rows.iter().position(|row| row.id == anchor.row))
                    && index > 0
                {
                    list_ref.scroll_to_index(
                        index as u32,
                        percentage(0.0),
                        px(-anchor.intra),
                        false,
                    );
                }
                // A newer request may have adopted this anchor while the
                // splice was settling; leave it for that page's restore.
                if edge_anchor
                    .get_untracked()
                    .is_some_and(|current| current.request == anchor.request)
                {
                    edge_anchor.set(None);
                }
            })
        });
    });
    let saved_navigation = message_navigation.clone();
    let saved_source = captured.clone();
    let restored = std::rc::Rc::new(std::cell::Cell::new(false));
    let latest_revision = std::rc::Rc::new(std::cell::Cell::new(
        saved_navigation
            .as_ref()
            .and_then(|navigation| navigation.state.get_untracked())
            .map_or(0, |state| state.latest_revision),
    ));
    let restoring = restoring_position.clone();
    let restore_attempt = signal(0_u64);
    let restore_user_generation = navigation.get_untracked();
    effect(move || {
        let _ = restore_attempt.get();
        let Some(saved) = saved_navigation
            .as_ref()
            .and_then(|navigation| navigation.state.get())
        else {
            return;
        };
        let current_keys = rows.with(|rows| rows.iter().map(|row| row.id).collect::<Vec<_>>());
        if current_keys.is_empty() {
            return;
        }
        let jump = saved.latest_revision > latest_revision.get();
        if (!jump && restored.get()) || restoring.replace(true) {
            return;
        }
        let source_id = saved_source.clone();
        if jump {
            edge_anchor.set(None);
            set_follow(intents, source_id.clone(), true);
        }
        let generation = navigation.get_untracked();
        let restoring = restoring.clone();
        let restored = restored.clone();
        let latest_revision = latest_revision.clone();
        let saved_navigation = saved_navigation.clone();
        reading_owner.run(|| {
            spawn(async move {
                let _ = list_ref.measure_scroll_position().await;
                restoring.set(false);
                if source.get_untracked().as_ref() != Some(&source_id) {
                    return;
                }
                if navigation.get_untracked() != generation {
                    // A later JumpLatest still needs its own post-splice command;
                    // direct user navigation cancels only the old restoration.
                    if saved_navigation
                        .as_ref()
                        .and_then(|navigation| navigation.state.get_untracked())
                        .is_some_and(|next| next.latest_revision > saved.latest_revision)
                    {
                        restore_attempt.update(|attempt| *attempt = attempt.wrapping_add(1));
                    } else {
                        restored.set(true);
                    }
                    return;
                }
                if !jump && generation != restore_user_generation {
                    if saved_navigation
                        .as_ref()
                        .and_then(|navigation| navigation.state.get_untracked())
                        .is_some_and(|next| next.latest_revision > saved.latest_revision)
                    {
                        restore_attempt.update(|attempt| *attempt = attempt.wrapping_add(1));
                    } else {
                        restored.set(true);
                    }
                    return;
                }
                if !rows.with_untracked(|rows| rows.iter().map(|row| row.id).eq(current_keys)) {
                    restore_attempt.update(|attempt| *attempt = attempt.wrapping_add(1));
                    return;
                }
                if edge_anchor.get_untracked().is_some() {
                    // The cache-revision effect owns this splice; its measured
                    // edge anchor is newer than the debounced navigation report.
                } else if jump || saved.following {
                    list_ref.scroll_to_end(false);
                    latest_revision.set(saved.latest_revision);
                    restored.set(true);
                } else if let Some(anchor) = saved.anchor
                    && let Some(index) =
                        rows.with_untracked(|rows| rows.iter().position(|row| row.id == anchor.row))
                {
                    list_ref.scroll_to_index(
                        index as u32,
                        percentage(0.0),
                        px(-anchor.intra),
                        false,
                    );
                    latest_revision.set(saved.latest_revision);
                    restored.set(true);
                }
            })
        });
    });
    // Report a logical row + intra-row offset, never a historical pixel offset.
    // Coalesce wheel/layout bursts and reject asynchronous results after a newer
    // navigation, source switch or JumpLatest.
    let viewable = signal(None::<(usize, usize)>);
    let reporting = std::rc::Rc::new(std::cell::Cell::new(false));
    let report_navigation = message_navigation.clone();
    let report_source = captured.clone();
    let report_viewport: std::rc::Rc<dyn Fn()> = std::rc::Rc::new(move || {
        if protocol_controls_scroll || follow.get_untracked() || reporting.replace(true) {
            return;
        }
        let reporting = reporting.clone();
        let report_navigation = report_navigation.clone();
        let report_source = report_source.clone();
        let generation = navigation.get_untracked();
        let current_keys =
            rows.with_untracked(|rows| rows.iter().map(|row| row.id).collect::<Vec<_>>());
        reading_owner.run(|| {
            spawn(async move {
                nsh_core::element::timer(std::time::Duration::from_millis(100)).await;
                if navigation.get_untracked() != generation
                    || source.get_untracked().as_ref() != Some(&report_source)
                {
                    reporting.set(false);
                    return;
                }
                let before = last_offset.get_untracked();
                let position = list_ref.measure_scroll_position().await;
                reporting.set(false);
                if follow.get_untracked()
                    || source.get_untracked().as_ref() != Some(&report_source)
                    || navigation.get_untracked() != generation
                    || last_offset.get_untracked() != before
                    || !rows.with_untracked(|rows| rows.iter().map(|row| row.id).eq(current_keys))
                {
                    return;
                }
                let Some(position) = position else { return };
                let Some((row, visible)) = rows.with_untracked(|rows| {
                    let row = rows.get(position.index as usize)?.id;
                    let visible = viewable
                        .get_untracked()
                        .map(|(start, end)| {
                            rows.iter()
                                .skip(start)
                                .take(end.saturating_sub(start).saturating_add(1))
                                .map(|row| row.id)
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_else(|| vec![row]);
                    Some((row, visible))
                }) else {
                    return;
                };
                if let Some(navigation) = report_navigation {
                    (navigation.send)(crate::nsh::runtime::history::Navigation::Viewport {
                        anchor: crate::nsh::runtime::history::ViewportAnchor {
                            row,
                            intra: position.offset.0,
                        },
                        visible,
                    });
                }
            })
        });
    });
    let demand_source = captured.clone();
    let demand_paging = scroll_paging.clone();
    let demand_navigation = message_navigation.clone();
    let requested_at = std::rc::Rc::new(std::cell::Cell::new(None::<(std::time::Instant, u64)>));
    // Direction is its own revision: continued upward motion advances the
    // general navigation generation, but only a downward reversal may cancel
    // an automatic demand.
    let direction_revision = std::rc::Rc::new(std::cell::Cell::new(0_u64));
    let request_direction = direction_revision.clone();
    let measuring = std::rc::Rc::new(std::cell::Cell::new(false));
    // A refused admission never reaches the pager lane, so its retry surface
    // reads this scope instead of a load status. It names the generation, cache
    // revision and local JumpLatest epoch that refused: a later page, connection
    // or user jump makes it stale and dismisses the surface.
    let local_failure = signal(None::<paging::FailureScope>);
    let failure_paging = scroll_paging.clone();
    let failure_navigation = message_navigation.clone();
    let local_failed = computed(move || {
        let Some(stored) = local_failure.get() else {
            return false;
        };
        let Some(paging) = failure_paging.as_ref() else {
            return false;
        };
        let status = paging.status.get();
        stored
            == paging::FailureScope {
                request: paging.request_generation.get(),
                cache_revision: status.as_ref().map_or(0, |status| status.cache_revision),
                reader_revision: status.as_ref().map(|status| status.reader_revision),
                jump_epoch: failure_navigation
                    .as_ref()
                    .and_then(|navigation| navigation.state.get())
                    .map_or(0, |state| state.latest_revision),
                local_jump_epoch: local_jump.get(),
            }
    });
    let request: std::rc::Rc<dyn Fn(bool)> = std::rc::Rc::new(move |explicit_retry| {
        // One measurement per source: overlapping wheel and offset callbacks,
        // including explicit retry, must not queue a second page demand.
        let Some(measurement) = paging::MeasurementGuard::acquire(measuring.clone()) else {
            return;
        };
        let Some(paging) = demand_paging.clone() else {
            return;
        };
        if source.get_untracked().as_ref() != Some(&demand_source)
            || !paging::can_request(
                paging.has_earlier.get_untracked(),
                paging.status.get_untracked().map(|status| status.load),
                explicit_retry,
            )
        {
            return;
        }
        let revision = paging
            .status
            .get_untracked()
            .map(|status| status.cache_revision)
            .unwrap_or(0);
        // Wheel and offset callbacks can describe the same gesture before the
        // worker publishes Loading. The same cache revision inside the window
        // is still one gesture; a page that advances the revision is new
        // progress and lets the next upward gesture demand immediately. The
        // cooldown is stamped after an accepted send, so an attempt cancelled
        // by its measurement cannot silence the reader's next one.
        if !explicit_retry
            && paging::within_cooldown(requested_at.get(), std::time::Instant::now(), revision)
        {
            return;
        }
        // Everything one demand is fenced by is snapshotted here, before the
        // measurement awaits: the published JumpLatest epoch, the local one the
        // jump button advances synchronously, the dispatch generation the
        // command must carry, and the cache revision the measurement names.
        let admission = paging::DemandFence {
            jump_epoch: demand_navigation
                .as_ref()
                .and_then(|navigation| navigation.state.get_untracked())
                .map_or(0, |state| state.latest_revision),
            local_jump_epoch: local_jump.get_untracked(),
            request: paging.request_generation.get_untracked(),
            cache_revision: revision,
            reader_revision: paging
                .status
                .get_untracked()
                .map(|status| status.reader_revision),
            direction_revision: request_direction.get(),
        };
        let scope = paging::FailureScope {
            request: admission.request,
            cache_revision: admission.cache_revision,
            reader_revision: admission.reader_revision,
            jump_epoch: admission.jump_epoch,
            local_jump_epoch: admission.local_jump_epoch,
        };
        // A refusal stays refused for its own scope; re-demanding it on every
        // wheel tick would just refill the mailbox. Explicit retry is the
        // reader's decision and bypasses this gate.
        if paging::locally_failed(local_failure.get_untracked(), scope, explicit_retry) {
            return;
        }
        let demand_navigation = demand_navigation.clone();
        let demand_source = demand_source.clone();
        let demand_direction = request_direction.clone();
        let demand_edge_request = edge_request.clone();
        let demand_requested_at = requested_at.clone();
        // The reading owner, not the admitting callback, owns the measurement.
        reading_owner.run(|| {
            spawn(async move {
                // Cleared on every exit, including this task's cancellation.
                let _measurement = measurement;
                // One admission retry: a mailbox that was full when the demand
                // was measured may have space by now.
                let mut attempts = 0_u32;
                // One fence test for this demand, reused at each asynchronous
                // boundary. The current optional status is read once per check
                // so its fences and eligibility come from one observation.
                let still_wanted = || {
                    let status = paging.status.get_untracked();
                    paging::demand_accepted(
                        admission,
                        paging::DemandFence {
                            jump_epoch: demand_navigation
                                .as_ref()
                                .and_then(|navigation| navigation.state.get_untracked())
                                .map_or(0, |state| state.latest_revision),
                            local_jump_epoch: local_jump.get_untracked(),
                            request: paging.request_generation.get_untracked(),
                            cache_revision: status
                                .as_ref()
                                .map_or(0, |status| status.cache_revision),
                            reader_revision: status.as_ref().map(|status| status.reader_revision),
                            direction_revision: demand_direction.get(),
                        },
                        source.get_untracked().as_ref() == Some(&demand_source),
                        explicit_retry,
                        at_start.get_untracked(),
                        paging.has_earlier.get_untracked(),
                        status.map(|status| status.load),
                    )
                };
                loop {
                    let mut before_y = last_offset.get_untracked().y.0;
                    let mut measured_ids = rows
                        .with_untracked(|rows| rows.iter().map(|row| row.id).collect::<Vec<_>>());
                    let mut measured_revision = paging
                        .status
                        .get_untracked()
                        .map(|status| status.cache_revision)
                        .unwrap_or(0);
                    let mut remeasured = false;
                    let position = loop {
                        let position = list_ref.measure_scroll_position().await;
                        if !still_wanted() {
                            return;
                        }
                        // Reaching the hard top while the sample was pending leaves
                        // it naming a row from the old offset. Only the hard top
                        // lacks native splice compensation, so remeasure once; the
                        // next iteration retests every fence above.
                        let current_y = last_offset.get_untracked().y.0;
                        if paging::needs_remeasurement(before_y, current_y, remeasured) {
                            remeasured = true;
                            before_y = current_y;
                            measured_revision = paging
                                .status
                                .get_untracked()
                                .map(|status| status.cache_revision)
                                .unwrap_or(0);
                            measured_ids = rows.with_untracked(|rows| {
                                rows.iter().map(|row| row.id).collect::<Vec<_>>()
                            });
                            continue;
                        }
                        break position;
                    };
                    // The admission is attempted before the anchor, the follow
                    // mode or the cooldown move: a refused demand leaves all
                    // three exactly as the reader left them.
                    match (paging.request)(admission.request) {
                        Ok(()) => {}
                        Err(code) if paging::may_retry_admission(attempts, code) => {
                            attempts = attempts.saturating_add(1);
                            // 50 ms is only a delay, not a deadline: the mailbox
                            // may still be full. Recheck every fence after it,
                            // then remeasure while keeping this one guard.
                            nsh_core::element::timer(std::time::Duration::from_millis(50)).await;
                            if !still_wanted() {
                                return;
                            }
                            continue;
                        }
                        Err(_) => {
                            local_failure.set(Some(scope));
                            return;
                        }
                    }
                    // An anchor from another JumpLatest epoch, published or
                    // local, names a row the new epoch may have replaced; do
                    // not restore it.
                    if edge_anchor.get_untracked().is_some_and(|anchor| {
                        anchor.latest_revision != admission.jump_epoch
                            || anchor.local_jump_epoch != admission.local_jump_epoch
                    }) {
                        edge_anchor.set(None);
                    }
                    // A valid demand sends even when the measurement cannot safely
                    // name a row. The earliest un-restored anchor wins across rapid
                    // page loads: it names the row the reader actually held before
                    // the first splice, and a later request adopts it for cleanup.
                    let request_id = demand_edge_request.get().wrapping_add(1);
                    let mut anchor = edge_anchor.get_untracked();
                    if let Some(anchor) = &mut anchor {
                        anchor.request = request_id;
                        demand_edge_request.set(request_id);
                    } else if let Some(position) = position
                        && (last_offset.get_untracked().y.0 - before_y).abs() <= 1.0
                        && paging
                            .status
                            .get_untracked()
                            .map(|status| status.cache_revision)
                            .unwrap_or(0)
                            == measured_revision
                        && let Some(row) = rows.with_untracked(|rows| {
                            let index = position.index as usize;
                            let current = rows.iter().map(|row| row.id).collect::<Vec<_>>();
                            paging::anchor_row_preserved(&measured_ids, &current, index)
                                .then(|| current[index])
                        })
                    {
                        demand_edge_request.set(request_id);
                        anchor = Some(paging::EdgeAnchor {
                            row,
                            intra: position.offset.0,
                            scroll_y: before_y,
                            revision: measured_revision,
                            latest_revision: admission.jump_epoch,
                            local_jump_epoch: admission.local_jump_epoch,
                            request: request_id,
                        });
                    }
                    if let Some(anchor) = anchor {
                        edge_anchor.set(Some(anchor));
                    }
                    // The pause rides the accepted history command itself, so
                    // this action never enqueues a second command here.
                    set_follow(intents, demand_source.clone(), false);
                    demand_requested_at.set(Some((std::time::Instant::now(), revision)));
                    local_failure.set(None);
                    return;
                }
            })
        });
    });
    let prefetch = request.clone();
    let wheel_prefetch = request.clone();
    let wheel_source = captured.clone();
    let wheel_direction = direction_revision.clone();
    let scroll_reporting = report_viewport.clone();
    let scroll_navigation = message_navigation.clone();
    let scroll_direction = direction_revision.clone();
    let scroll_restoring = restoring_position;
    let stream = scroll()
        .scrollbar(true)
        .focusable(true)
        .element_ref(&transcript_ref)
        .on_wheel(move |event: &WheelEvent| {
            if event.delta.xy().1 > 0.0 {
                navigation.update(|generation| *generation = generation.wrapping_add(1));
                wheel_direction.set(wheel_direction.get().wrapping_add(1));
            }
            if !protocol_controls_scroll
                && source.get_untracked().as_ref() == Some(&wheel_source)
                && event.delta.xy().1 < 0.0
                && at_start.get_untracked()
            {
                // Also works at offset zero / without overflow, when folded
                // messages leave too little content to emit another Scroll.
                wheel_prefetch(false);
            }
        })
        .on_scroll(move |event: &nsh_core::element::ScrollEvent| {
            if source.get_untracked().as_ref() != Some(&scroll_source) {
                return;
            }
            #[cfg(feature = "scroll-memory")]
            if let Some(probe) = &memory_probe {
                probe.observe_scroll(event);
                // The isolated canary owns every scroll command. Ordinary
                // product follow semantics are unchanged without this context.
                return;
            }
            let shape = (event.content_size, event.size, event.zoom_scale);
            let stable_geometry = last_shape.get_untracked() == Some(shape);
            last_shape.set(Some(shape));
            let old_offset = last_offset.get_untracked();
            if stable_geometry && old_offset != event.offset && !scroll_restoring.get() {
                // Also invalidate an old top anchor for keyboard/scrollbar
                // navigation, even when the reader later returns to that offset.
                navigation.update(|generation| *generation = generation.wrapping_add(1));
            }
            if stable_geometry && event.offset.y.0 > old_offset.y.0 && !scroll_restoring.get() {
                // Downward movement is the only reading reversal that cancels
                // an automatic demand; continued upward motion keeps its value.
                scroll_direction.set(scroll_direction.get().wrapping_add(1));
            }
            // A top approach is demand. Layout, page arrival and background
            // revisions alone must not drain every page of a large session.
            at_start.set(event.offset.y.0 <= (event.size.height.0 * 0.75).max(space::LG * 4.0));
            if let Some(paging) = &scroll_paging
                && paging::should_prefetch(
                    stable_geometry,
                    old_offset.y.0,
                    event.offset.y.0,
                    event.size.height.0,
                    paging.has_earlier.get_untracked(),
                    paging.status.get_untracked().map(|status| status.load),
                )
            {
                prefetch(false);
            }
            let remaining = event.content_size.height.0 - event.size.height.0 - event.offset.y.0;
            if !scroll_restoring.get() {
                // Actual geometry, updated on size-only events too: a fold or a
                // new row can push the tail away without any scroll offset move.
                at_latest.set(remaining <= space::XS);
            }
            // Size-only events during content growth must not pause follow.
            if old_offset != event.offset {
                let was_following = follow.get_untracked();
                if !scroll_restoring.get() {
                    set_follow(
                        intents,
                        scroll_source.clone(),
                        remaining <= space::LG && event.offset.y.0 >= old_offset.y.0,
                    );
                }
                last_offset.set(event.offset);
                if was_following != follow.get_untracked()
                    && let Some(navigation) = &scroll_navigation
                {
                    (navigation.send)(crate::nsh::runtime::history::Navigation::Follow(
                        follow.get_untracked(),
                    ));
                }
                scroll_reporting();
            }
        })
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .child(
            view()
                .w_full()
                .min_w(px(0.0))
                .on_layout(move |bounds: &Bounds<Points>| {
                    #[cfg(feature = "scroll-memory")]
                    if let Some(probe) = &layout_probe {
                        probe.observe_content_layout(bounds);
                    }
                    #[cfg(not(feature = "scroll-memory"))]
                    let _ = bounds;
                    if !protocol_controls_scroll
                        && source.get_untracked().as_ref() == Some(&layout_source)
                        && follow.get_untracked()
                    {
                        list_ref.scroll_to_end(false);
                    }
                })
                .px(move || px(inset.get()))
                // The composer's measure, not a second reading boundary: the
                // messages' left and right edges land on the surface's edges.
                .child(
                    view()
                        .flex_col()
                        .w_full()
                        .max_w(px(dimension::READING_MAX))
                        .mx(auto())
                        .min_w(px(0.0))
                        .px(px(dimension::READING_INSET_X))
                        .gap(px(space::LG))
                        .pt(px(space::LG))
                        .child(each(
                            move || {
                                if !rows.get().is_empty() {
                                    return Vec::new();
                                }
                                copy.with(|i18n| {
                                    let mut i18n = i18n.borrow_mut();
                                    vec![(
                                        i18n.tr(MessageId::SessionNoConversation, &[]),
                                        i18n.tr(MessageId::ConversationEmptyDetail, &[]),
                                    )]
                                })
                            },
                            |labels| labels.clone(),
                            move |labels, _| {
                                let (title, detail) = labels.get_untracked();
                                style::empty_state("message-square", &title, &detail)
                            },
                        ))
                        .child(
                            virtual_list(
                                move || rows.with(Vec::len),
                                move |position| {
                                    let bound = computed(move || {
                                        rows.with(|rows| rows.get(position.index()).cloned())
                                    });
                                    // A recycled cell position is not message identity:
                                    // callbacks and disclosure ownership rebind under RowId.
                                    each(
                                        move || bound.get().into_iter().collect::<Vec<_>>(),
                                        |row| row.id,
                                        move |row, _| {
                                            #[cfg(feature = "scroll-memory")]
                                            crate::nsh::diagnostics::scroll_memory::mount_row_probe(
                                            );
                                            reading.message_row(
                                                row,
                                                disclosures,
                                                RowStyle::Session,
                                                copy,
                                            )
                                        },
                                    )
                                },
                            )
                            .element_ref(&list_ref)
                            .on_viewable_items_change(
                                move |event: &nsh_core::element::ViewableItems| {
                                    viewable.set(event.viewable);
                                    report_viewport();
                                },
                            )
                            .keys(move || {
                                rows.with(|rows| rows.iter().map(|row| row.id).collect::<Vec<_>>())
                            })
                            // The floating reading controls hang over the end of
                            // the stream. A list footer is part of the list's own
                            // scroll extent, unlike parent padding, so the last row
                            // (including the work footer) can clear the controls.
                            .footer(view().h(px(dimension::COMPOSER_ACTION
                                + dimension::COMPOSER_WRAP_INSET_TOP
                                + space::XS)))
                            .viewport(ListViewport::Parent)
                            .estimated_item_size(px(180.0))
                            .row_gap(px(space::LG)),
                        ),
                ),
        );
    view()
        .relative()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .child(stream)
        .child(paging::feedback(
            feedback_paging,
            local_failed,
            at_start,
            std::rc::Rc::new(move || request(true)),
            copy,
        ))
}
