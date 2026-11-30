//! Project actions shared by the row context menu and its trailing button.
use octarium_api::{ServiceId, snapshots::RegistryVersion};
use octarium_domain::workspace::ProjectId;
use octarium_ui_surface::dialog::{self, Action};

use super::*;

#[derive(Clone, PartialEq)]
pub(crate) struct TargetProject {
    request: u64,
    service: ServiceId,
    project: ProjectId,
    title: String,
    version: RegistryVersion,
}

#[derive(Clone, Copy)]
pub(crate) struct Removal(pub(crate) Signal<Option<TargetProject>>);

fn capture(state: &ViewState, row: &Row) -> Option<TargetProject> {
    let (Target::Project(project), Some(service)) = (&row.target, &row.service) else {
        return None;
    };
    if row.diagnostic.is_some() || row.occurrence != 0 {
        return None;
    }
    state.model.with(|model| {
        if model.request != row.request {
            return None;
        }
        let version = model
            .draft_projects(service)?
            .iter()
            .find(|row| &row.id == project)?
            .version
            .clone()?;
        Some(TargetProject {
            request: row.request,
            service: service.clone(),
            project: project.clone(),
            title: row.title.clone(),
            version,
        })
    })
}

pub(super) fn can_remove(state: &ViewState, row: &Row) -> bool {
    state.connection.is_some() && !state.navigation_blocked() && capture(state, row).is_some()
}

pub(super) fn can_open(state: &ViewState, row: &Row) -> bool {
    cfg!(target_os = "macos")
        && capture(state, row).is_some_and(|target| {
            state.model.with(|model| {
                model.daemons.iter().any(|host| {
                    host.connected
                        && host.service.as_ref() == Some(&target.service)
                        && matches!(
                            host.endpoint,
                            crate::runtime::snapshot::DaemonEndpointSummary::Unix { .. }
                        )
                })
            })
        })
}

pub(super) fn confirm(state: &ViewState, row: &Row, removal: Removal) {
    if can_remove(state, row) {
        removal.0.set(capture(state, row));
    }
}

pub(super) fn open(state: &ViewState, row: &Row) {
    if !can_open(state, row) {
        return;
    }
    let Some(target) = capture(state, row) else {
        return;
    };
    // Keep Finder startup off the UI thread. The action has no registry effects.
    crate::async_runtime::spawn_blocking(move || {
        let path = target.project.as_path();
        path.is_dir()
            && std::process::Command::new("/usr/bin/open")
                .arg(path)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .is_ok_and(|status| status.success())
    });
}

pub(crate) fn modal(
    state: ViewState,
    removal: Removal,
    copy: ReadSignal<Rc<RefCell<octarium_i18n::I18n>>>,
) -> impl IntoElement {
    let tr = move |id| copy.with(|i| i.borrow_mut().tr(id, &[]));
    when(
        move || removal.0.with(Option::is_some),
        move || {
            let cancel = element_ref();
            let focused = std::cell::Cell::new(false);
            let submit = state.clone();
            dialog::overlay(55)
                .test_id("remove-project-dialog")
                .label(move || SharedString::from(tr(MessageId::NavigatorRemoveProject)))
                .child(when(|| true, octarium_ui_theme::occlusion::modal))
                .child(dialog::backdrop().on_press(move || removal.0.set(None)))
                .child(
                    dialog::card(460.0)
                        .p(px(dimension::DIALOG_INSET))
                        .gap(px(style::space::MD))
                        .on_layout({
                            let cancel = cancel.clone();
                            move |_: &Bounds<Points>| {
                                if !focused.replace(true) {
                                    cancel.focus();
                                }
                            }
                        })
                        .child(dialog::heading("trash-2", move || {
                            tr(MessageId::NavigatorRemoveProject)
                        }))
                        .child(dialog::notice(
                            "alert-circle",
                            move || {
                                let title = removal.0.with(|target| {
                                    target
                                        .as_ref()
                                        .map(|target| target.title.clone())
                                        .unwrap_or_default()
                                });
                                copy.with(|i| {
                                    i.borrow_mut().tr(
                                        MessageId::NavigatorRemoveProjectConfirm,
                                        &[("project", UiValue::Text(title))],
                                    )
                                })
                            },
                            ColorRole::Danger,
                        ))
                        .child(
                            dialog::actions()
                                .child(
                                    dialog::text_action(|| Action::Neutral)
                                        .element_ref(&cancel)
                                        .accessibility_label(move || {
                                            Some(tr(MessageId::NavigatorCancel).into())
                                        })
                                        .on_press(move || removal.0.set(None))
                                        .child(text(move || tr(MessageId::NavigatorCancel))),
                                )
                                .child(
                                    dialog::action("trash-2", Action::Danger)
                                        .on_press(move || {
                                            let Some(target) = removal.0.get_untracked() else {
                                                return;
                                            };
                                            removal.0.set(None);
                                            if submit.navigation_blocked() {
                                                return;
                                            }
                                            if let Some(connection) = &submit.connection
                                                && let Err(error) = connection.remove_project(
                                                    crate::runtime::archive::RemoveProject {
                                                        request: target.request,
                                                        service: target.service,
                                                        project: target.project,
                                                        version: target.version,
                                                    },
                                                )
                                            {
                                                submit.model.update(|m| m.error = Some(error));
                                            }
                                        })
                                        .child(text(move || tr(MessageId::NavigatorRemoveProject))),
                                ),
                        ),
                )
        },
    )
}
