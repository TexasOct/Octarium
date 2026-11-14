//! Reading surface: the selected session's transcript and input frame.
//!
//! The retained native composer is mounted once below the reading column;
//! model and layout updates change its proposal, not its native identity.

use nsh_core::prelude::*;
use octarium_i18n::message::MessageId;
use octarium_ui_message::{
    rows::{TranscriptRow, find_row},
    view::{Disclosures, RowStyle, message_row},
};
use octarium_ui_sessions::composer::view::panel;
use octarium_ui_theme::style::{self, ModernStyled, dimension, space};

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
    host: Option<crate::nsh::window::session::hosts::SessionHost>,
    ui_font_family: Memo<Option<String>>,
    copy: ReadSignal<std::rc::Rc<std::cell::RefCell<octarium_i18n::I18n>>>,
) -> impl IntoElement {
    // Reactive reads are captured as `Memo`s: the layout itself is not `'static`.
    let inset = layout.inset;
    let short = layout.short;
    let available_height = signal(0.0_f32);
    let conversation_visible = layout.conversation_visible;
    let model = state.model;
    let host_model = host.as_ref().map(|host| host.model);
    let session_host = host.clone();
    let session = computed(move || {
        session_host
            .as_ref()
            .and_then(|host| host.composer.current().get())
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
        let Some(namespace) = session.transcript.first().map(|row| row.id.namespace()) else {
            // A temporarily empty projection is not proof of source retirement.
            return;
        };
        let previous = namespaces.with_untracked(|known| known.get(&session.key).copied());
        if previous != Some(namespace) {
            namespaces.update(|known| {
                known.insert(session.key.clone(), namespace);
            });
        }
        disclosures.update(|states| {
            states.retain(|id, _| {
                // Only this observed source's rows (or its replaced incarnation)
                // may retire state. Inactive sessions/workspaces remain untouched.
                if previous.is_some_and(|old| old != namespace && id.namespace() == old) {
                    return false;
                }
                id.namespace() != namespace || find_row(&session.transcript, *id).is_some()
            })
        });
    });
    let source = computed(move || {
        session.get().map(|row| {
            let namespace = row
                .transcript
                .first()
                .map(|row| row.id.namespace())
                .or_else(|| namespaces.with(|known| known.get(&row.key).copied()));
            (row.key, row.incarnation, namespace)
        })
    });
    let follow_intents = signal(std::collections::HashMap::new());
    // One ref for the live reading scroll: a replacement source re-attaches it,
    // so the composer's footer can drive the scroll the transcript owns.
    let transcript_ref = element_ref();
    if let Some(host) = &host {
        let workspace = host.id.key.workspace.clone();
        let item = crate::nsh::ui::dock::pane::PaneItem::Session(host.id.key.clone());
        let restoring = state.clone();
        let focus_host = host.clone();
        state.register_content_focus(
            workspace.clone(),
            item.clone(),
            octarium_store::workspaces::layout::FocusTarget::Reading,
            std::rc::Rc::new(move || {
                if restoring.can_focus_host(&focus_host) {
                    transcript_ref.focus();
                }
            }),
        );
        let observing = state.clone();
        let observed_host = host.clone();
        transcript_ref.on_focus_in(move || {
            if observing.can_focus_host(&observed_host) {
                observing.observe_content_focus(
                    &workspace,
                    &item,
                    octarium_store::workspaces::layout::FocusTarget::Reading,
                );
            }
        });
    }
    let jump_follow = computed(move || {
        source.get().is_none_or(|source| {
            follow_intents.with(|states| states.get(&source).copied().unwrap_or(true))
        })
    });
    let jump_source = source;
    let jump_intents = follow_intents;
    let jump_ref = transcript_ref;
    let jump_copy = copy;
    // The composer anchors this content-sized action on the shared reading
    // right edge; the transcript's final inset clears its floating hit region.
    let jump_latest = style::label_action("arrow-down")
        .style_when(
            move || jump_follow.get() || rows.get().is_empty(),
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
            jump_intents.update(|states| {
                states.insert(source, true);
            });
            jump_ref.scroll_to_end(false);
        })
        .child(
            text(move || copy.with(|i18n| i18n.borrow_mut().tr(MessageId::SessionJumpLatest, &[])))
                .modern_secondary(),
        );
    let creating_blocked = state.creating_blocked();
    let opening = computed(move || {
        model.with(|model| matches!(model.status, crate::nsh::model::Status::OpeningWorkspace))
    });
    let transition_state = state.clone();
    let transition_host = host.clone();
    let transition =
        computed(move || conversation_transition(&transition_state, transition_host.as_ref()));
    let empty_reason = computed(move || {
        let (selected, empty) = if let Some(model) = host_model {
            model.with(|model| (model.selected.is_some(), model.sessions.is_empty()))
        } else {
            model.with(|model| (model.selected.is_some(), model.sessions.is_empty()))
        };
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
                source
                    .get()
                    .filter(|_| !opening.get())
                    .into_iter()
                    .collect::<Vec<_>>()
            },
            |source| source.clone(),
            move |captured, _| {
                transcript(
                    captured.get_untracked(),
                    TranscriptContext {
                        source,
                        rows,
                        disclosures,
                        intents: follow_intents,
                        transcript_ref,
                        inset,
                        copy,
                    },
                )
            },
        ));
    if let Some(host) = host {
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
        root.child(
            view()
                .flex_none()
                .min_w(px(0.0))
                .style_when(move || opening.get(), |s| s.hidden())
                .px(move || px(inset.get()))
                .child(panel(
                    host.composer.clone(),
                    state.host_agent_actions(&host),
                    jump_latest,
                    available_height,
                    short,
                    copy,
                    octarium_ui_sessions::composer::view::ComposerOptions {
                        ui_font_family,
                        focus: Some(focus),
                    },
                )),
        )
    } else {
        root
    }
}

pub(crate) type ReadingSource = (octarium_api::SessionKey, Option<u64>, Option<u64>);

/// Shared rendering handles for one retained reading column. The complete
/// `ReadingSource` remains the keyed lifetime boundary, not this context.
pub(crate) struct TranscriptContext {
    pub(crate) source: Memo<Option<ReadingSource>>,
    pub(crate) rows: Memo<Vec<TranscriptRow>>,
    pub(crate) disclosures: Disclosures,
    pub(crate) intents: Signal<std::collections::HashMap<ReadingSource, bool>>,
    pub(crate) transcript_ref: ElementRef,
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
        transcript_ref,
        inset,
        copy,
    } = context;
    let last_offset = signal(Point::<Points>::default());
    let follow_source = captured.clone();
    // New sources follow initially; returning to a paused source never silently
    // resumes. These are intents only, not a claim of restored reading geometry.
    let follow = computed(move || {
        intents.with(|states| states.get(&follow_source).copied().unwrap_or(true))
    });
    let scroll_source = captured.clone();
    let layout_source = captured.clone();
    #[cfg(feature = "scroll-memory")]
    let memory_probe = use_context::<crate::nsh::scroll_memory::Probe>();
    #[cfg(feature = "scroll-memory")]
    let layout_probe = memory_probe.clone();
    #[cfg(feature = "scroll-memory")]
    let protocol_controls_scroll = memory_probe.is_some();
    #[cfg(not(feature = "scroll-memory"))]
    let protocol_controls_scroll = false;
    scroll()
        .focusable(true)
        .element_ref(&transcript_ref)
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
            // Size-only events during content growth must not pause follow.
            if last_offset.get_untracked() != event.offset {
                let remaining =
                    event.content_size.height.0 - event.size.height.0 - event.offset.y.0;
                intents.update(|states| {
                    states.insert(scroll_source.clone(), remaining <= space::LG);
                });
                last_offset.set(event.offset);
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
                        transcript_ref.scroll_to_end(false);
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
                        // The floating reading controls hang over the end of the
                        // stream, so its final inset clears them: the last row
                        // ends above the controls instead of sliding under them.
                        .pb(px(dimension::COMPOSER_ACTION
                            + dimension::COMPOSER_WRAP_INSET_TOP
                            + space::XS))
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
                        .child(each(
                            move || rows.get(),
                            |row| row.id,
                            move |row, _| {
                                #[cfg(feature = "scroll-memory")]
                                crate::nsh::scroll_memory::mount_row_probe();
                                message_row(row, disclosures, rows, RowStyle::Session, copy)
                            },
                        )),
                ),
        )
}
