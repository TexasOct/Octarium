//! Standalone pre-workspace draft page composition. Native editing custody is
//! provided by ui-sessions; document and receipt policy remain client-owned.

use super::*;

mod image_picker;

pub(crate) fn page(
    state: ViewState,
    copy: Copy,
    native_ui_family: Memo<Option<String>>,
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

    // Project/agent discovery is queued through the same worker that owns the
    // registry observation; no second control channel or engine RPC is made.
    let discovery_slot: Rc<RefCell<Option<DraftSettingsResult>>> = Rc::default();
    let requested: Rc<RefCell<Option<SettingsRequest>>> = Rc::default();
    let connection = state.connection.clone();
    let has_connection = connection.is_some();
    let model_discovery = model;
    let discovery_signal = discovery;
    let selected_for_discovery = selected_project;
    let effect_slot = discovery_slot.clone();
    let effect_requested = requested.clone();
    effect(move || {
        // A chooser may be used while local custody is still loading/Busy.
        // Do not let an early settings receipt save an empty editor over the
        // unread body; hydration will re-run discovery for the retained choice.
        let Some((backend, project)) = selected_for_discovery.get() else {
            return;
        };
        let fence = model_discovery.with(|model| {
            if !(model.connected
                && model.registry_request == Some(model.request)
                && model
                    .registry_service
                    .as_ref()
                    .is_some_and(|service| service.backend == backend)
                && model.projects.iter().any(|row| row.id == project))
            {
                return None;
            }
            model
                .registry_service
                .clone()
                .map(|service| (model.request, service))
        });
        let Some((request, service)) = fence else {
            discovery_signal.set(Discovery::Unavailable(
                "The selected project is not from the current registry observation".to_string(),
            ));
            return;
        };
        // Tracked: changing the agent re-runs discovery for the same project.
        let agent = target.get().and_then(|target| match target {
            WorkspaceDraftTarget {
                agent: octarium_api::workspace::drafts::WorkspaceDraftAgent::Session { agent },
                ..
            } => Some(agent),
            _ => None,
        });
        let key = (request, service.clone(), project.clone(), agent.clone());
        if effect_requested.borrow().as_ref() == Some(&key) {
            return;
        }
        let Some(connection) = connection.as_ref() else {
            discovery_signal.set(Discovery::Unavailable(
                "The connection worker is unavailable".to_string(),
            ));
            return;
        };
        *effect_requested.borrow_mut() = Some(key);
        match connection.discover_draft_settings(
            backend,
            service,
            request,
            project.as_path().to_path_buf(),
            agent,
        ) {
            Ok(slot) => {
                *effect_slot.borrow_mut() = Some(slot);
                discovery_signal.set(Discovery::Loading);
            }
            Err(error) => discovery_signal.set(Discovery::Unavailable(error)),
        }
    });
    if has_connection {
        let slot = discovery_slot.clone();
        let discovery_signal = discovery;
        set_interval(Duration::from_millis(16), move || {
            let receipt = {
                let borrowed = slot.borrow();
                let Some(result) = borrowed.as_ref() else {
                    return;
                };
                let Ok(guard) = result.lock() else {
                    return;
                };
                let Some(receipt) = (*guard).clone() else {
                    return;
                };
                receipt
            };
            *slot.borrow_mut() = None;
            let connection_current = model
                .with_untracked(|model| model.matches_registry(receipt.request, &receipt.service));
            if !connection_current {
                *requested.borrow_mut() = None;
                discovery_signal.set(Discovery::Unavailable(
                    "The selected project belongs to a stale connection".to_string(),
                ));
                return;
            }
            let Some((backend, project)) = selected_project.get_untracked() else {
                return;
            };
            let agent = target.get_untracked().and_then(|target| match target {
                WorkspaceDraftTarget {
                    agent: octarium_api::workspace::drafts::WorkspaceDraftAgent::Session { agent },
                    ..
                } => Some(agent),
                _ => None,
            });
            if receipt.backend != backend
                || receipt.project != project.as_path()
                || receipt.agent != agent
            {
                return;
            }
            let ready_now = model.with_untracked(|model| {
                receipt_matches(
                    &receipt,
                    model.connected,
                    model.request,
                    model.registry_request,
                    model.registry_service.as_ref(),
                    &model.projects,
                )
            });
            if !ready_now {
                *requested.borrow_mut() = None;
                discovery_signal.set(Discovery::Unavailable(
                    "The selected project belongs to a stale connection".to_string(),
                ));
                return;
            }
            // Consume the request fence only after the receipt is accepted;
            // a later reconnect can then re-request the same agent key.
            *requested.borrow_mut() = None;
            let settings = match receipt.result {
                Ok(settings) => settings,
                Err(error) => {
                    discovery_signal.set(Discovery::Unavailable(error));
                    return;
                }
            };
            let next = default_target(
                backend,
                project.clone(),
                target.get_untracked().as_ref(),
                &settings,
            );
            if let Some(next) = next
                && target.get_untracked().as_ref() != Some(&next)
            {
                target.set(Some(next));
                edited(save_error);
            }
            confirmed_settings.set(Some((
                receipt.request,
                receipt.service,
                project,
                receipt.agent,
            )));
            discovery_signal.set(Discovery::Ready(Rc::new(settings)));
        });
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
    let (add_attachment, add_attachment_disabled) = image_picker::action(
        image_picker::Input {
            page,
            composing,
            picking_images,
            sending,
            body,
            entries,
        },
        copy,
        append_attachments,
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
    );

    let project_rows = model;
    let project_select = state.clone();
    let target_view = target;
    let options = ComposerOptions {
        ui_font_family: native_ui_family,
        focus: None,
    };
    let first_send = first_send::actions(
        state,
        copy,
        first_send::Input {
            editor,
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

    view()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .flex_col()
        .items_center()
        .justify_center()
        .p(px(space::XL))
        .style_when(
            move || page_state.page.get() != crate::nsh::window::Page::LocalDraft,
            |style| style.hidden(),
        )
        .child(
            composer_column()
                .child(
                    text(move || tr(copy, MessageId::WorkspaceDraftTitle))
                        .modern_type(typography::UI),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(space::XS))
                        .child(composer_picker(
                            || ComposerPickerKind::Project,
                            copy,
                            ComposerPickerSearch::new(),
                            move || project_rows.with(|model| model.projects.is_empty()),
                            project_label,
                            project_label,
                            project_choices,
                        ))
                        .child(view().flex_1())
                        .child(composer_picker(
                            || ComposerPickerKind::Agent,
                            copy,
                            ComposerPickerSearch::new(),
                            move || !discovery.with(|value| matches!(value, Discovery::Ready(settings) if !settings.agents.is_empty())),
                            agent_label_text,
                            agent_label_text,
                            move || agent_choices(discovery, &choice_state(), copy),
                        )),
                )
                .child(
                    draft_panel(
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
                    ),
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
                            Some(error) => format!("{error} {discovery_note}"),
                            None => discovery_note,
                        }
                    })
                    .modern_secondary(),
                ),
        )
}
