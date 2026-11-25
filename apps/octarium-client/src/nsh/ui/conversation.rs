//! Reading surface: the selected session's transcript and input frame.
//!
//! The retained native composer is mounted once below the reading column;
//! model and layout updates change its proposal, not its native identity.

#[cfg(test)]
mod tests;
mod flight;

use nsh_core::prelude::*;
use octarium_i18n::message::MessageId;
use octarium_ui_message::navigation::PublishedProjection;
use octarium_ui_sessions::{
    composer::view::{ComposerCardRef, panel},
    history_feedback::history_feedback,
    transcript::{
        HistoryLoad, HistoryPaging, HistoryReadStatus, MessageNavigation, ReadingState,
        TranscriptContext, admitted_source, captured_reading, jump_latest,
        transcript_with_handoff_autofill,
    },
};
use octarium_ui_theme::style::{self, ModernStyled};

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
        None,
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
    instance: Option<octarium_api::SessionKey>,
    ui_font_family: Memo<Option<String>>,
    copy: ReadSignal<std::rc::Rc<std::cell::RefCell<octarium_i18n::I18n>>>,
) -> impl IntoElement {
    // Reactive reads are captured as `Memo`s: the layout itself is not `'static`.
    let inset = layout.inset;
    let short = layout.short;
    let available_height = signal(0.0_f32);
    let conversation_visible = layout.conversation_visible;
    let model = state.model;
    let mount_hosts = instance.is_some();
    let session_key = computed(move || {
        instance
            .clone()
            .or_else(|| hosts.with(|hosts| hosts.first().map(|host| host.id.key.clone())))
    });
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
    let transcript_ref = element_ref();
    let reading = ReadingState::new(transcript_ref);
    effect(move || {
        let Some(session) = session.get() else { return };
        reading.retire_disclosures(&session.key, session.reading_namespace, &session.transcript);
    });
    let source = computed(move || {
        session.get().map(|row| {
            // Runtime/opening epochs fence operations, not reading ownership.
            // The namespace is the window owner's published identity: it exists
            // before the first message and changes only on explicit replacement.
            (row.key.clone(), None, Some(row.reading_namespace))
        })
    });
    let live = state.connection.is_some();
    let reading_active = computed(move || {
        reading_visible.get()
            && (!live
                || session_key.get().is_some_and(|key| {
                    model.with(|model| model.service.is_some() && model.history.contains_key(&key))
                }))
    });
    let admitted = admitted_source(source, reading_active);
    // A selected composer can be ready before its exact detail baseline. An
    // already mounted (parked) transcript continues to own the reading space.
    let waiting_for_detail = computed(move || {
        live && reading_visible.get() && session.get().is_some() && admitted.get().is_none()
    });
    let preview_connection = state.connection.clone();
    let preview = computed(move || {
        if !waiting_for_detail.get() {
            return None;
        }
        let key = session_key.get()?;
        model.with(|model| {
            model
                .viewport_previews
                .get(&key)
                .filter(|preview| {
                    model.service.as_ref() == Some(&preview.entry.source.service)
                        && preview_connection.as_ref().is_some_and(|connection| {
                            connection.preview_is_current(model.request, &key, preview)
                        })
                })
                .cloned()
        })
    });
    // Only the pane that actually mounted this preview can transfer its anchor.
    let shown = signal(None);
    let preview_moved = signal(false);
    effect(move || {
        if !reading_visible.get() {
            shown.set(None);
        }
    });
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
    let history_has_newer = computed(move || {
        history_key.get().is_some_and(|source| {
            model.with(|model| {
                model
                    .history
                    .get(&source.0)
                    .is_some_and(|view| view.has_newer)
            })
        })
    });
    let history_gap_row = computed(move || {
        history_key.get().and_then(|source| {
            model.with(|model| model.history.get(&source.0).and_then(|view| view.gap_row))
        })
    });
    let navigation_view = computed(move || {
        history_key.get().and_then(|source| {
            model.with(|model| model.history.get(&source.0).map(|view| view.navigation))
        })
    });
    let projection = computed(move || {
        session.with(|session| {
            session
                .as_ref()
                .map(|row| PublishedProjection::new(&row.transcript))
        })
    });
    let navigating = state.clone();
    let message_navigation = MessageNavigation::new(navigation_view, projection, move |action| {
        if reading_active.get_untracked()
            && let Some(source) = history_key.get_untracked()
        {
            navigating.navigate_messages(&source, action);
        }
    });
    let history_request = state.clone();
    let history_newer_request = state.clone();
    let request_generation = computed(move || model.with(|model| model.request));
    let paging = HistoryPaging {
        status: computed(move || {
            history_status.get().map(|status| HistoryReadStatus {
                load: match status.load {
                    crate::HistoryLoad::NotLoaded | crate::HistoryLoad::Ready => HistoryLoad::Idle,
                    crate::HistoryLoad::LoadingTail | crate::HistoryLoad::LoadingOlder => {
                        HistoryLoad::Loading
                    }
                    crate::HistoryLoad::LoadingNewer => HistoryLoad::LoadingNewer,
                    crate::HistoryLoad::Failed(code) => HistoryLoad::Failed(code),
                },
                stale: status.stale,
                cache_revision: status.cache_revision,
                reader_revision: status.reader_revision,
            })
        }),
        has_earlier: history_has_earlier,
        has_newer: history_has_newer,
        gap_row: history_gap_row,
        request_generation,
        // A history request carries its dispatch generation: the worker must
        // not enqueue a demand admitted under an older publication.
        request: std::rc::Rc::new(move |generation: u64| {
            let Some(source) = history_key
                .get_untracked()
                .filter(|_| reading_active.get_untracked())
            else {
                return Err(octarium_api::ErrorCode::StaleGeneration);
            };
            let status = history_status.get_untracked();
            let demand = match status {
                Some(status) if !status.stale && status.pages > 0 => crate::HistoryDemand::Older,
                _ => crate::HistoryDemand::Tail,
            };
            history_request.request_history(&source, demand, generation)
        }),
        request_newer: std::rc::Rc::new(move |generation: u64| {
            let Some(source) = history_key
                .get_untracked()
                .filter(|_| reading_active.get_untracked())
            else {
                return Err(octarium_api::ErrorCode::StaleGeneration);
            };
            history_newer_request.request_history(&source, crate::HistoryDemand::Newer, generation)
        }),
    };
    let registering = state.clone();
    effect(move || {
        let Some(key) = session_key.get() else {
            return;
        };
        let restoring = registering.clone();
        let focus_key = key.clone();
        registering.register_content_focus(
            key.workspace.clone(),
            crate::nsh::window::pane::item::PaneItem::Session(key),
            crate::nsh::window::FocusTarget::Reading,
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
                &crate::nsh::window::pane::item::PaneItem::Session(host.id.key.clone()),
                crate::nsh::window::FocusTarget::Reading,
            );
        }
    });
    let creating_blocked = state.creating_blocked();
    let creating_unavailable = state.creating_unavailable();
    let opening = computed(move || {
        model.with(|model| {
            matches!(
                model.status,
                crate::nsh::window::model::Status::OpeningWorkspace
            )
        })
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
    let link_feedback =
        use_context::<crate::nsh::ui::notifications::Notifications>().map(|notifications| {
            std::rc::Rc::new(move |message, level| notifications.publish_at(message, level))
                as crate::nsh::window::LinkFeedback
        });
    let transcript_navigation = message_navigation.clone();
    let stage_ref = element_ref();
    let flight = flight::SendFlight::new(
        state.clone(),
        stage_ref.clone(),
        transcript_ref,
        hosts,
        session_key,
        reading_active,
    );
    provide_context(flight.host);
    let root = view()
        .element_ref(&stage_ref)
        .relative()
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
                        .disabled_style(|s| {
                            s.opacity(move || {
                                style::availability_opacity(creating_unavailable.get(), 1.0)
                            })
                        })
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
                (waiting_for_detail.get() && !opening.get() && preview.get().is_none())
                    .then_some(())
                    .into_iter()
                    .collect::<Vec<_>>()
            },
            |()| (),
            move |_, _| {
                view()
                    .flex_1()
                    .min_h(px(0.0))
                    .items_center()
                    .justify_center()
                    .child(
                        text(move || {
                            copy.with(|i18n| {
                                i18n.borrow_mut().tr(MessageId::SessionReadingLoading, &[])
                            })
                        })
                        .modern_secondary(),
                    )
            },
        ))
        .child({
            let preview_state = state.clone();
            each(
                move || {
                    preview
                        .get()
                        .filter(|_| !opening.get())
                        .into_iter()
                        .collect::<Vec<_>>()
                },
                |preview| preview.since,
                move |preview, _| {
                    let preview = preview.get_untracked();
                    let since = preview.since;
                    let key = session_key
                        .get_untracked()
                        .expect("visible preview has a session");
                    preview_moved.set(false);
                    let mount_state = preview_state.clone();
                    captured_reading(
                        preview.entry.capture.clone(),
                        inset,
                        move || {
                            shown.set(Some((key.clone(), since)));
                            mount_state.mark_preview_mounted(&preview);
                        },
                        move || preview_moved.set(true),
                    )
                },
            )
        })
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
                let link_source = captured.get_untracked();
                let link_feedback = link_feedback.clone();
                let window = link_window.clone();
                provide_context(octarium_ui_text::markdown::FileOpenHost {
                    label: "session".into(),
                    anchor: None,
                    open: std::rc::Rc::new(move |target| {
                        if admitted.get_untracked().as_ref() != Some(&link_source)
                            || opening.get_untracked()
                        {
                            return false;
                        }
                        let leaf = hosts.with_untracked(|hosts| {
                            hosts.iter().find_map(|host| {
                                if host.id.key != link_source.0 || !window.can_focus_host(host) {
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
                        leaf.open_file_link(&link_source.0.workspace, target, link_feedback.clone())
                    }),
                });
                let captured = captured.get_untracked();
                let handoff = shown
                    .get_untracked()
                    .filter(|_| !preview_moved.get_untracked())
                    .and_then(|(key, since)| {
                        model.with_untracked(|model| {
                            let handoff = model.viewport_handoffs.get(&captured.0)?;
                            (key == captured.0
                                && handoff.since == since
                                && Some(handoff.anchor.row.namespace()) == captured.2)
                                .then_some(handoff.anchor)
                        })
                    });
                shown.set(None);
                view()
                    .flex_col()
                    .flex_1()
                    .min_h(px(0.0))
                    .child(transcript_with_handoff_autofill(
                        captured,
                        TranscriptContext {
                            source,
                            rows,
                            reading,
                            active: Some(reading_active),
                            paging: Some(paging.clone()),
                            message_navigation: Some(transcript_navigation.clone()),
                            inset,
                            copy,
                            probe: None,
                        },
                        handoff,
                        history_feedback,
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
                        crate::nsh::window::pane::item::PaneItem::Session(key.clone()),
                        crate::nsh::window::FocusTarget::Composer,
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
                            &crate::nsh::window::pane::item::PaneItem::Session(
                                observed_key.clone(),
                            ),
                            crate::nsh::window::FocusTarget::Composer,
                        );
                    }
                }),
            };
            let visible_host = host.clone();
            let card_ref = element_ref();
            flight.register_card(host.id.key.clone(), card_ref.clone());
            provide_context(ComposerCardRef(card_ref));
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
                    view()
                        .style_when(move || !reading_active.get(), |style| style.hidden())
                        .child(jump_latest(
                            source,
                            rows,
                            reading,
                            message_navigation.clone(),
                            computed(move || {
                                session_key.get().and_then(|key| {
                                    model.with(|m| {
                                        m.history.get(&key).and_then(|v| v.restore_failure)
                                    })
                                })
                            }),
                            copy,
                        )),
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
    .child(flight.overlay_view())
}
