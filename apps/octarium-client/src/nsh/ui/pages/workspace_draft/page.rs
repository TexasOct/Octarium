//! Standalone pre-workspace draft page composition. Native editing custody is
//! provided by ui-sessions; document and receipt policy remain client-owned.

use super::*;

mod image_picker;

pub(crate) fn page(
    state: ViewState,
    copy: Copy,
    native_ui_family: Memo<Option<String>>,
    session_inset: Memo<f32>,
) -> impl IntoElement {
    let model = state.model;
    let page_state = state.clone();
    let dirty = signal(false);
    // Only user-originated body/attachment edits raise this barrier. A project
    // choice marks the draft dirty but must still adopt the saved body.
    let touched = signal(false);
    let body = signal(String::new());
    let entries = signal_with(Vec::<DraftAttachment>::new(), SignalEquals::Never);
    let target = signal_with(None::<WorkspaceDraftTarget>, SignalEquals::Never);
    let selected_project = signal_with(None::<(BackendId, ProjectId)>, SignalEquals::Never);
    let discovery = signal_with(Discovery::Idle, SignalEquals::Never);
    let confirmed_settings = signal(None::<SettingsRequest>);
    let save_error = SaveFeedback {
        revision: signal(0),
        error: signal_with(None::<String>, SignalEquals::Never),
    };
    let next_occurrence = signal(0_u64);
    let editor = LocalDraftEditor::new(
        body.get_untracked(),
        &tr(copy, MessageId::WorkspaceDraftEditorLabel),
    );

    // A project-scoped sidebar action is a one-shot choice, not a pin on the picker.
    {
        let state = state.clone();
        effect(move || {
            let Some((request, service, project)) = state.draft_project.get() else {
                return;
            };
            state.draft_project.set(None);
            let row = model.with_untracked(|model| {
                if !model.matches_registry(request, &service) {
                    return None;
                }
                model.projects.iter().find(|row| row.id == project).cloned()
            });
            if let Some(row) = row {
                choose_project(&state, selected_project, target, dirty, row);
            }
        });
    }

    // Default to the current workspace's project, else the first one. A later
    // explicit choice always wins.
    {
        let state = state.clone();
        effect(move || {
            if selected_project.get().is_some() {
                return;
            }
            let row = model.with(|model| {
                model
                    .selected
                    .as_ref()
                    .and_then(|key| model.workspaces.iter().find(|row| &row.key == key))
                    .and_then(|workspace| {
                        model
                            .projects
                            .iter()
                            .find(|row| row.id == workspace.project_id)
                    })
                    .or_else(|| model.projects.first())
                    .cloned()
            });
            if let Some(row) = row {
                choose_project(&state, selected_project, target, dirty, row);
            }
        });
    }

    // Use the same worker that owns the registry observation.
    let connection = state.connection.clone();
    let has_connection = connection.is_some();
    let poll_settings = super::discovery::install(
        model,
        selected_project,
        target,
        discovery,
        confirmed_settings,
        save_error,
        move |(request, service, project, agent)| {
            connection
                .as_ref()
                .ok_or_else(|| "The connection worker is unavailable".to_owned())?
                .discover_draft_settings(
                    service.backend.clone(),
                    service,
                    request,
                    project.as_path().to_path_buf(),
                    agent,
                )
        },
    );
    if has_connection {
        set_interval(Duration::from_millis(16), poll_settings);
    }

    let save_from_editor = move |text| {
        body.set(text);
        dirty.set(true);
        touched.set(true);
        edited(save_error);
    };
    let page = state.page;
    let composing = state.draft_composing;
    let image_label = tr(copy, MessageId::WorkspaceDraftImage);
    let event_image_label = image_label.clone();
    let append_attachments = move |added: Vec<WorkspaceDraftAttachment>| {
        if added.is_empty() {
            return;
        }
        let mut next = next_occurrence.get_untracked();
        entries.update(|entries| {
            for attachment in added {
                next = next.saturating_add(1);
                entries.push(DraftAttachment {
                    occurrence: next,
                    attachment,
                });
            }
        });
        next_occurrence.set(next);
        save_from_editor(body.get_untracked());
    };
    let picking_images = signal(false);
    let sending = signal(false);
    let editor_ref = nsh_core::element::element_ref();
    let (add_attachment, add_attachment_disabled) = image_picker::action(
        image_picker::Input {
            page,
            picking_images,
            sending,
            body,
            entries,
        },
        copy,
        append_attachments,
    );
    let (first_send, send) = first_send::actions(
        state.clone(),
        copy,
        first_send::Input {
            editor,
            editor_ref,
            body,
            entries,
            target,
            save: save_error,
            discovery,
            confirmed_settings,
            picking_images,
            sending,
        },
    );
    let source = editor.source(
        save_from_editor,
        move |marked| composing.set(marked),
        move |error| save_error.error.set(Some(error)),
        move |paste| {
            if page.get_untracked() != crate::nsh::window::Page::LocalDraft {
                return;
            }
            if let Some(failure) = paste.failure {
                save_error.error.set(Some(format!("{failure:?}")));
                return;
            }
            let mut added = Vec::new();
            for url in paste.files {
                if let Some(path) = local_path(&url) {
                    match read_text_attachment(&path) {
                        Ok(text) => added.push(WorkspaceDraftAttachment::TextFile {
                            name: path
                                .file_name()
                                .and_then(|name| name.to_str())
                                .unwrap_or("attachment")
                                .to_string(),
                            text,
                        }),
                        Err(error) => save_error.error.set(Some(error)),
                    }
                } else {
                    save_error
                        .error
                        .set(Some("The clipboard contains a nonlocal file".to_string()));
                }
            }
            if let Some(image) = paste.image
                && let Some(attachment) = image_attachment(&image, event_image_label.as_str())
            {
                added.push(attachment);
            }
            append_attachments(added);
        },
        move || send(),
    );

    let project_rows = model;
    let project_select = state.clone();
    let target_view = target;
    let options = ComposerOptions {
        ui_font_family: native_ui_family,
        focus: None,
    };

    let project_choices = move || {
        let state = project_select.clone();
        let rows = project_rows.with(|model| model.projects.clone());
        let current = selected_project.get();
        rows.into_iter()
            .map(|row| {
                let state = state.clone();
                let choose = row.clone();
                ComposerPickerOption {
                    id: row.id.as_path().to_string_lossy().into_owned(),
                    label: row.title.clone(),
                    description: None,
                    tooltip: None,
                    aria_label: None,
                    group: None,
                    selected: current
                        .as_ref()
                        .is_some_and(|(_, project)| project == &row.id),
                    enabled: Rc::new(|| true),
                    select: Rc::new(move || {
                        if choose_project(
                            &state,
                            selected_project,
                            target_view,
                            dirty,
                            choose.clone(),
                        ) {
                            edited(save_error);
                        }
                    }),
                }
            })
            .collect::<Vec<_>>()
    };
    let project_label = move || {
        let current = selected_project.get();
        project_rows
            .with(|model| {
                model
                    .projects
                    .iter()
                    .find(|row| current.as_ref().is_some_and(|(_, id)| id == &row.id))
                    .map(|row| row.title.clone())
            })
            .unwrap_or_else(|| tr(copy, MessageId::WorkspaceDraftProject))
    };
    let choice_state = move || ChoiceState {
        target: target_view,
        save_error,
        dirty,
    };
    let agent_label_text = move || {
        target_view
            .get()
            .map(|target| agent_label(&target.agent))
            .unwrap_or_else(|| tr(copy, MessageId::WorkspaceDraftAgent))
    };
    let model_label = move || {
        target_view
            .get()
            .and_then(|target| target.settings.model.map(|model| model.id))
            .unwrap_or_else(|| tr(copy, MessageId::WorkspaceDraftModel))
    };
    let thinking_label = move || {
        target_view
            .get()
            .and_then(|target| target.settings.thinking)
            .unwrap_or_else(|| tr(copy, MessageId::WorkspaceDraftThinking))
    };

    let shortcuts = use_context::<octarium_ui_sessions::composer::view::ComposerShortcuts>();
    let host_label = move || {
        let backend = target_view
            .get()
            .map(|target| target.backend)
            .or_else(|| selected_project.get().map(|(backend, _)| backend));
        model.with(|model| {
            backend
                .as_ref()
                .and_then(|backend| {
                    model.daemons.iter().find(|daemon| {
                        daemon
                            .service
                            .as_ref()
                            .is_some_and(|service| &service.backend == backend)
                    })
                })
                .or_else(|| model.daemons.iter().find(|daemon| daemon.primary))
                .map(|daemon| {
                    if !daemon.label.is_empty() {
                        daemon.label.clone()
                    } else {
                        daemon.hostname.clone().unwrap_or_default()
                    }
                })
                .filter(|name| !name.is_empty())
                .or_else(|| {
                    model
                        .server_hostname
                        .clone()
                        .filter(|name| !name.is_empty())
                })
        })
    };
    let host_connected = move || model.with(|model| model.connected);
    let agent_kind = computed(move || {
        target_view
            .get()
            .and_then(|target| draft_agent_icon_kind(&target.agent))
    });

    let motion = state.clone();
    let docking = computed(move || {
        motion
            .first_send_dock_progress()
            .map(|progress| if reduce_motion() { 1.0 } else { progress })
    });
    let progress = move || docking.get().unwrap_or(0.0);
    let horizontal_inset = move || space::LG + (session_inset.get() - space::LG) * progress();
    view()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .flex_col()
        .items_center()
        .pl(move || px(horizontal_inset()))
        .pr(move || px(horizontal_inset()))
        .pt(px(space::XL))
        .pb(move || px(space::XL * (1.0 - progress())))
        .style_when(
            move || page_state.page.get() != crate::nsh::window::Page::LocalDraft
                && !page_state.first_send_held(),
            |style| style.hidden(),
        )
        // Live flex layout moves the already-mounted card, including its native
        // hitbox. Never snapshot, reparent or transform the editor itself.
        .child(
            view()
                .relative()
                .w_full()
                .flex_grow(move || 1.0 + progress())
                .min_h(px(0.0))
                .child(
                    view()
                        .absolute()
                        .inset_0()
                        .justify_center()
                        .items_center()
                        .pointer_events(PointerEvents::None)
                        .style_when(move || progress() < 1.0, |s| s.hidden())
                        .child(
                            text(move || tr(copy, MessageId::WorkspaceDraftSendPending))
                                .modern_type(typography::SECONDARY)
                                .text_color(style::color(style::ColorRole::Quiet)),
                        ),
                ),
        )
        .child(
            composer_column()
                .gap(move || {
                    px(space::SM
                        + (style::dimension::COMPOSER_HINT_INSET_TOP - space::SM) * progress())
                })
                .child(
                    view()
                        .flex_col()
                        .gap(px(space::XS))
                        .pb(px(space::XS))
                        .opacity(move || 1.0 - progress())
                        .style_when(move || progress() == 1.0, |s| s.hidden())
                        .child(
                            text(move || {
                                let project = project_label();
                                match host_label() {
                                    Some(host) => copy.with(|i18n| {
                                        i18n.borrow_mut().tr(
                                            MessageId::WorkspaceDraftHero,
                                            &[
                                                (
                                                    "host",
                                                    octarium_i18n::message::UiValue::Text(host),
                                                ),
                                                (
                                                    "project",
                                                    octarium_i18n::message::UiValue::Text(project),
                                                ),
                                            ],
                                        )
                                    }),
                                    None => copy.with(|i18n| {
                                        i18n.borrow_mut().tr(
                                            MessageId::WorkspaceDraftHeroProjectOnly,
                                            &[(
                                                "project",
                                                octarium_i18n::message::UiValue::Text(project),
                                            )],
                                        )
                                    }),
                                }
                            })
                            .modern_type(typography::HEADING)
                            .font_weight(style::weight::STRONG)
                            .text_color(style::color(style::ColorRole::Text))
                            .truncate(),
                        )
                        .child(
                            text(move || tr(copy, MessageId::WorkspaceDraftSubtitle))
                                .modern_type(typography::SECONDARY)
                                .text_color(style::color(style::ColorRole::Quiet)),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap(px(space::XS))
                        .opacity(move || 1.0 - progress())
                        .style_when(move || progress() == 1.0, |s| s.hidden())
                        .pointer_events(move || if docking.get().is_some() {
                            PointerEvents::None
                        } else {
                            PointerEvents::Auto
                        })
                        .child(when(
                            move || host_label().is_some(),
                            move || {
                                draft_pill()
                                    .px(px(style::dimension::COMPOSER_PICKER_INSET_X + 2.0))
                                    .gap(px(space::XS))
                                    .child(
                                        text(move || tr(copy, MessageId::NavigatorContextHost))
                                            .modern_type(typography::COMPOSER_PICKER)
                                            .text_color(style::color(style::ColorRole::Quiet)),
                                    )
                                    .child(
                                        view()
                                            .flex_none()
                                            .w(px(6.0))
                                            .h(px(6.0))
                                            .rounded_full()
                                            .bg(move || {
                                                style::color(if host_connected() {
                                                    style::ColorRole::Accent
                                                } else {
                                                    style::ColorRole::Muted
                                                })
                                            }),
                                    )
                                    .child(
                                        text(move || host_label().unwrap_or_default())
                                            .modern_type(typography::COMPOSER_PICKER)
                                            .text_color(style::color(style::ColorRole::Body))
                                            .truncate(),
                                    )
                            },
                        ))
                        .child(composer_pill_picker(
                            || ComposerPickerKind::Project,
                            copy,
                            ComposerPickerSearch::new(),
                            move || project_rows.with(|model| model.projects.is_empty()),
                            project_label,
                            project_label,
                            project_choices,
                            || false,
                            || view().into_element(),
                        ))
                        .child(composer_pill_picker(
                            || ComposerPickerKind::Agent,
                            copy,
                            ComposerPickerSearch::new(),
                            move || !discovery.with(|value| matches!(value, Discovery::Ready(settings) if !settings.agents.is_empty())),
                            agent_label_text,
                            agent_label_text,
                            move || agent_choices(discovery, &choice_state(), copy),
                            move || agent_kind.get().is_some(),
                            move || {
                                dynamic(move || {
                                    let Some(kind) = agent_kind.get() else {
                                        return view().into_element();
                                    };
                                    octarium_ui_terminal::view::agent_icon(kind)
                                        .w(px(14.0))
                                        .h(px(14.0))
                                        .into_element()
                                })
                                .into_element()
                            },
                        )),
                )
                .child(
                    text(move || {
                        let discovery_note = match discovery.get() {
                            Discovery::Unavailable(reason) => format!(
                                "{}: {reason}",
                                tr(copy, MessageId::WorkspaceDraftDiscoveryUnavailable)
                            ),
                            _ => String::new(),
                        };
                        match save_error.error.get() {
                            Some(error) => {
                                if discovery_note.is_empty() {
                                    error
                                } else {
                                    format!("{error} · {discovery_note}")
                                }
                            }
                            None if !discovery_note.is_empty() => discovery_note,
                            None => tr(copy, MessageId::WorkspaceDraftHint),
                        }
                    })
                    .modern_type(typography::SECONDARY)
                    .text_color(move || {
                        style::color(if save_error.error.get().is_some() {
                            style::ColorRole::Danger
                        } else {
                            style::ColorRole::Quiet
                        })
                    }),
                )
                .child(
                    draft_panel_with_ref(
                        DraftComposerPanel {
                            source,
                            measurement: editor.measurement(),
                            options,
                            copy,
                            attachments: entries.read_only(),
                            image_label,
                            add_attachment,
                            add_attachment_disabled,
                            remove_attachment: Rc::new(move |occurrence| {
                                entries.update(|entries| entries.retain(|entry| entry.occurrence != occurrence));
                                touched.set(true);
                                edited(save_error);
                            }),
                        },
                        composer_picker(
                                        || ComposerPickerKind::Model,
                                        copy,
                                        ComposerPickerSearch::new(),
                                        move || !discovery.with(|value| matches!(value, Discovery::Ready(settings) if !settings.settings.models.is_empty())),
                                        model_label,
                                        model_label,
                                        move || model_choices(discovery, &choice_state()),
                                    ),
                        composer_picker(
                                        || ComposerPickerKind::Thinking,
                                        copy,
                                        ComposerPickerSearch::new(),
                                        move || !discovery.with(|value| matches!(value, Discovery::Ready(settings) if !settings.settings.levels.is_empty())),
                                        thinking_label,
                                        thinking_label,
                                        move || thinking_choices(discovery, &choice_state()),
                                    ),
                        first_send,
                        editor_ref,
                    ),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_end()
                        .px(px(style::dimension::COMPOSER_HINT_INSET_X))
                        .child(
                            text(move || {
                                match shortcuts.and_then(|keys| keys.hint()) {
                                    Some(hint) => copy.with(|i18n| {
                                        i18n.borrow_mut().tr(
                                            MessageId::SessionShortcutSendHint,
                                            &[(
                                                "shortcut",
                                                octarium_i18n::message::UiValue::Text(hint),
                                            )],
                                        )
                                    }),
                                    None => tr(copy, MessageId::SessionExplicitSendHint),
                                }
                            })
                            .flex_none()
                            .modern_type(typography::COMPOSER_HINT)
                            .text_color(style::color(style::ColorRole::Quiet)),
                        ),
                ),
        )
        .child(view().flex_grow(move || 1.0 - progress()).min_h(px(0.0)))
}

fn draft_pill() -> View {
    view()
        .flex_row()
        .flex_none()
        .items_center()
        .min_h(px(style::dimension::CONTROL_HEIGHT))
        .rounded_full()
        .bg(style::surface_tint())
        .border(px(style::dimension::BORDER))
        .border_color(style::color(style::ColorRole::SoftBorder))
        .overflow_hidden()
}

fn draft_agent_icon_kind(
    agent: &octarium_api::workspace::drafts::WorkspaceDraftAgent,
) -> Option<octarium_api::terminal_agents::TerminalAgentKind> {
    use octarium_api::{
        terminal_agents::TerminalAgentKind, workspace::drafts::WorkspaceDraftAgent,
    };
    match agent {
        WorkspaceDraftAgent::Terminal { product } => Some(*product),
        WorkspaceDraftAgent::Session { agent } => {
            match agent.trim().to_ascii_lowercase().as_str() {
                "pi" => Some(TerminalAgentKind::Pi),
                "claude" | "claude-code" | "claude_code" => Some(TerminalAgentKind::ClaudeCode),
                "codex" => Some(TerminalAgentKind::Codex),
                "opencode" => Some(TerminalAgentKind::OpenCode),
                _ => None,
            }
        }
    }
}
