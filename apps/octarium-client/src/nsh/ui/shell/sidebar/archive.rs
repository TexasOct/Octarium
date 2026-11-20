//! Workspace archive actions scoped to one connected daemon.
use octarium_api::{ServiceId, WorkspaceKey, snapshots::RegistryVersion};

use super::*;

pub(super) fn can_archive(state: &ViewState, row: &Row) -> bool {
    let Target::Workspace(project, key) = &row.target else {
        return false;
    };
    row.diagnostic.is_none()
        && row.occurrence == 0
        && state.connection.is_some()
        && !state.navigation_blocked()
        && row.service.as_ref().is_some_and(|service| {
            state.model.with(|m| {
                m.matches_registry(row.request, service)
                    && m.registry_version.is_some()
                    && m.workspaces
                        .iter()
                        .any(|row| &row.key == key && &row.project_id == project)
            })
        })
}

pub(super) fn archive(state: &ViewState, row: &Row) {
    if !can_archive(state, row) {
        return;
    }
    let (Target::Workspace(_, key), Some(service), Some(version)) = (
        &row.target,
        row.service.clone(),
        state.model.with_untracked(|m| m.registry_version.clone()),
    ) else {
        return;
    };
    state.checkpoint_archive_layout(key);
    send(
        state,
        row.request,
        service,
        Some((key.clone(), version, true)),
    );
}

fn send(
    state: &ViewState,
    request: u64,
    service: ServiceId,
    change: Option<(WorkspaceKey, RegistryVersion, bool)>,
) {
    if state.navigation_blocked()
        || !state
            .model
            .with_untracked(|m| m.matches_registry(request, &service))
    {
        return;
    }
    if let Some(connection) = &state.connection
        && let Err(error) = connection.workspace_archive(request, service, change)
    {
        state.model.update(|m| m.error = Some(error));
    }
}

pub(super) fn manager(
    state: ViewState,
    copy: ReadSignal<Rc<RefCell<octarium_i18n::I18n>>>,
) -> impl IntoElement {
    let tr = move |id| copy.with(|i| i.borrow_mut().tr(id, &[]));
    let model = state.model;
    let opened = signal(false);
    let available = state.connection.is_some();
    let scope = computed(move || {
        model.with(|m| {
            m.registry_service
                .clone()
                .filter(|s| m.matches_registry(m.request, s))
                .map(|s| (m.request, s))
        })
    });
    let open = state.clone();
    let blocked = state.composition_blocked();
    let unavailable = computed(move || !available || scope.get().is_none());
    effect(move || {
        scope.get();
        opened.set(false);
    });
    view()
        .flex_col()
        .min_h(px(0.0))
        .child(
            style::label_action("inbox")
                .w_full()
                .disabled(move || unavailable.get() || blocked.get())
                .disabled_style(|s| {
                    s.opacity(move || style::availability_opacity(unavailable.get(), 1.0))
                })
                .selected(move || opened.get())
                .selected_style(|s| s.bg(style::color(ColorRole::Hover)))
                .on_press(move || {
                    if opened.get_untracked() {
                        opened.set(false);
                    } else if let Some((request, service)) = scope.get_untracked() {
                        opened.set(true);
                        send(&open, request, service, None);
                    }
                })
                .child(text(move || tr(MessageId::NavigatorDaemonArchives))),
        )
        .child(when(
            move || opened.get(),
            move || {
                let state = state.clone();
                style::quiet_scroll()
                    .max_h(px(188.0))
                    .child(dynamic(move || {
                        let archive = model.with(|m| m.archive.clone());
                        let mut content = view().flex_col().gap(px(4.0)).p(px(4.0));
                        if archive.scope != scope.get()
                            || (archive.version.is_none() && archive.error.is_none())
                        {
                            return content
                                .child(
                                    text(tr(MessageId::NavigatorArchiveLoading)).modern_secondary(),
                                )
                                .into_element();
                        }
                        if let Some(error) = archive.error {
                            content = content.child(text(error).modern_secondary());
                        }
                        let (Some((request, service)), Some(version)) =
                            (archive.scope, archive.version)
                        else {
                            return content.into_element();
                        };
                        if archive.rows.is_empty() {
                            return content
                                .child(
                                    text(tr(MessageId::NavigatorArchiveEmpty)).modern_secondary(),
                                )
                                .into_element();
                        }
                        for row in archive.rows {
                            let restore = state.clone();
                            let name = row.name;
                            let title = name.clone();
                            let key = WorkspaceKey {
                                backend: service.backend.clone(),
                                workspace: row.id,
                            };
                            let service = service.clone();
                            let version = version.clone();
                            content = content.child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.0))
                                    .min_w(px(0.0))
                                    .child(
                                        view()
                                            .min_w(px(0.0))
                                            .flex_1()
                                            .tooltip(presentation::hint(move || title.clone()))
                                            .child(text(name).modern_secondary().truncate()),
                                    )
                                    .child(
                                        style::compact_icon_action("undo-2")
                                            .accessibility_label(move || {
                                                Some(
                                                    tr(MessageId::NavigatorRestoreWorkspace).into(),
                                                )
                                            })
                                            .disabled(move || blocked.get())
                                            .disabled_style(|s| s.opacity(1.0))
                                            .on_press(move || {
                                                send(
                                                    &restore,
                                                    request,
                                                    service.clone(),
                                                    Some((key.clone(), version.clone(), false)),
                                                )
                                            }),
                                    ),
                            );
                        }
                        content.into_element()
                    }))
            },
        ))
}
