//! Draft folder choice. The original checkout is the default; creating a
//! linked checkout is an explicit action before the first message is sent.
use std::{path::PathBuf, sync::mpsc::TryRecvError};

use octarium_ui_surface::dialog;
use octarium_ui_theme::style::{ColorRole, dimension};

use super::*;
use crate::nsh::window::{
    DraftProjectAdd, Page, draft_checkout as git,
    model::{DaemonEndpointSummary, Model},
};

#[derive(Clone, Debug, Eq, PartialEq)]
struct Capture {
    visit: u64,
    source: git::Source,
}

impl Capture {
    fn matches_draft(&self, visit: u64, project: Option<&(BackendId, ProjectId)>) -> bool {
        self.visit == visit
            && project.is_some_and(|(backend, project)| {
                backend == &self.source.service.backend && project == &self.source.project
            })
    }
}

fn source(model: &Model, project: Option<(BackendId, ProjectId)>, visit: u64) -> Option<Capture> {
    let (backend, project) = project?;
    let service = model.draft_service(&backend)?;
    let host = model.daemons.iter().find(|host| {
        host.connected
            && host.service.as_ref() == Some(service)
            && matches!(host.endpoint, DaemonEndpointSummary::Unix { .. })
    })?;
    let workspaces = if model.matches_registry(model.request, service) {
        &model.workspaces
    } else {
        &host.workspaces
    };
    let workspace = workspaces
        .iter()
        .find(|row| row.project_id == project && row.key.backend == backend)?;
    Some(Capture {
        visit,
        source: git::Source {
            request: model.request,
            service: service.clone(),
            project,
            workspace: workspace.key.clone(),
        },
    })
}

struct Job {
    capture: Capture,
    creating: bool,
    receipt: git::Receipt,
}

pub(super) fn panel(
    state: ViewState,
    project: Signal<Option<(BackendId, ProjectId)>>,
    project_add: Signal<DraftProjectAdd>,
    sending: Signal<bool>,
    open: Signal<bool>,
    copy: Copy,
) -> impl IntoElement {
    let model = state.model;
    let page = state.page;
    let visit = state.draft_visit();
    let capture = computed(move || model.with(|model| source(model, project.get(), visit.get())));
    let job = stored(RefCell::new(None::<Job>));
    let busy = signal(false);
    let branches = signal(Vec::<git::Branch>::new());
    let branch = signal(None::<String>);
    let name = signal(String::new());
    let new_branch = signal(true);
    let composing = signal(false);
    let feedback = signal(None::<String>);
    let prepared = signal(None::<(Capture, PathBuf)>);
    let blocked = state.composition_blocked();
    let unavailable = move || {
        busy.get()
            || sending.get()
            || blocked.get()
            || project_add.get() == DraftProjectAdd::Pending
    };
    let same_draft =
        move |scope: &Capture| project.with(|p| scope.matches_draft(visit.get(), p.as_ref()));
    let prepared_here = computed(move || {
        prepared
            .get()
            .and_then(|(scope, path)| same_draft(&scope).then_some(path))
    });

    let dispatch_state = state.clone();
    let dispatch = Rc::new(move |action: git::Request| {
        if unavailable() || page.get_untracked() != Page::LocalDraft {
            return;
        }
        let Some(capture) = capture.get_untracked() else {
            return;
        };
        let creating = matches!(action, git::Request::Create(_));
        feedback.set(None);
        match dispatch_state.start_draft_checkout(capture.source.clone(), action) {
            Ok(receipt) => {
                job.with(|job| {
                    *job.borrow_mut() = Some(Job {
                        capture,
                        creating,
                        receipt,
                    })
                });
                busy.set(true);
                if creating {
                    project_add.set(DraftProjectAdd::Pending);
                }
            }
            Err(error) => feedback.set(Some(error)),
        }
    });
    {
        // A new draft or project replaces the folder choice. Losing the lease
        // only invalidates branch facts; it must not unblock the original folder.
        effect(move || {
            page.get();
            visit.get();
            project.get();
            batch(|| {
                open.set(false);
                prepared.set(None);
                name.set(String::new());
                composing.set(false);
                feedback.set(None);
            });
        });
        effect(move || {
            capture.get();
            batch(|| {
                branches.set(Vec::new());
                branch.set(None);
                feedback.set(None);
            });
        });
        let state = state.clone();
        set_interval(Duration::from_millis(32), move || {
            let ready = job.with(|slot| {
                let mut slot = slot.borrow_mut();
                let pending = slot.as_ref()?;
                let result = match pending.receipt.try_recv() {
                    Ok(result) => result,
                    Err(TryRecvError::Disconnected) => {
                        Err(tr(copy, MessageId::WorkspaceDraftCheckoutUnavailable))
                    }
                    Err(TryRecvError::Empty) => return None,
                };
                Some((slot.take().unwrap(), result))
            });
            let Some((completed, result)) = ready else {
                return;
            };
            busy.set(false);
            if completed.creating {
                project_add.set(DraftProjectAdd::Idle);
            }
            let still_here =
                page.get_untracked() == Page::LocalDraft && same_draft(&completed.capture);
            let same_lease =
                still_here && capture.get_untracked().as_ref() == Some(&completed.capture);
            match result {
                Ok(git::ResultValue::Created(path)) if still_here => {
                    // Keep the path for a registration-only retry, including
                    // after a reconnect. Never auto-register on a newer lease.
                    prepared.set(Some((completed.capture.clone(), path.clone())));
                    if same_lease {
                        state.register_draft_worktree(
                            completed.capture.visit,
                            completed.capture.source.service,
                            path,
                            project_add,
                        );
                    }
                }
                Ok(git::ResultValue::Branches(rows)) if same_lease => {
                    branch.set(
                        rows.iter()
                            .find(|b| b.current)
                            .or(rows.first())
                            .map(|b| b.name.clone()),
                    );
                    branches.set(rows);
                }
                Err(error) if still_here => feedback.set(Some(error)),
                _ => {}
            }
        });
    }

    let choice = move || {
        let selected = branch.get()?;
        branches.with(|rows| {
            let base = rows.iter().find(|row| row.name == selected)?;
            if new_branch.get() {
                let name = name.get().trim().to_owned();
                (!name.is_empty() && !rows.iter().any(|row| row.name == name)).then(|| {
                    git::Checkout::New {
                        name,
                        base: base.oid.clone(),
                    }
                })
            } else {
                (!base.checked_out).then_some(git::Checkout::Existing(selected))
            }
        })
    };
    let retry_state = state.clone();
    let toggle_dispatch = dispatch.clone();
    let refresh_dispatch = dispatch.clone();
    let can_read = move || !unavailable() && !composing.get() && capture.with(Option::is_some);
    let read_label = move || {
        tr(
            copy,
            if new_branch.get() {
                MessageId::WorkspaceDraftBranchBase
            } else {
                MessageId::WorkspaceDraftBranchExisting
            },
        )
    };
    let fold = move || {
        if unavailable() || composing.get() {
            return;
        }
        open.set(false);
        feedback.set(None);
        composing.set(false);
    };
    view()
        .flex_col()
        .min_w(px(0.0))
        .gap(px(space::XS))
        .style_when(move || page.get() != Page::LocalDraft || sending.get(), |s| s.hidden())
        .child(
            view().flex_row().flex_wrap().items_center().gap(px(space::XS))
                .child(style::ghost_label_button("folder")
                    .accessibility_label(move || Some(tr(copy, MessageId::WorkspaceDraftFolderProject).into()))
                    .selected(move || !open.get())
                    .disabled(move || unavailable() || composing.get())
                    .on_press(fold)
                    .child(text(move || tr(copy, MessageId::WorkspaceDraftFolderProject))))
                .child(style::ghost_label_button("worktree")
                    .accessibility_label(move || Some(tr(copy, MessageId::WorkspaceDraftFolderWorktree).into()))
                    .selected(move || open.get())
                    .disabled(move || !can_read())
                    .on_press(move || {
                        if !can_read() { return; }
                        open.set(true);
                        if prepared_here.with_untracked(Option::is_none) { toggle_dispatch(git::Request::Read); }
                    })
                    .child(text(move || tr(copy, MessageId::WorkspaceDraftFolderWorktree))))
        )
        .child(when(
            move || project.with(Option::is_some) && capture.with(Option::is_none),
            move || text(move || tr(copy, MessageId::WorkspaceDraftCheckoutUnavailable)).modern_secondary(),
        ))
        .child(when(move || open.get(), move || {
            let dispatch = dispatch.clone();
            let refresh = refresh_dispatch.clone();
            let retry = retry_state.clone();
            view().flex_col().gap(px(space::SM)).min_w(px(0.0)).modern_card().p(px(space::SM))
                .child(when(move || prepared_here.with(Option::is_none), move || {
                    let refresh = refresh.clone();
                    view().flex_col().gap(px(space::XS))
                        .child(text(move || tr(copy, MessageId::WorkspaceDraftCheckoutHint)).modern_secondary())
                        .child(view().flex_row().flex_wrap().items_center().gap(px(space::XS))
                            .child(style::ghost_button()
                                .selected(move || new_branch.get())
                                .disabled(move || unavailable() || composing.get())
                                .on_press(move || new_branch.set(true))
                                .child(text(move || tr(copy, MessageId::WorkspaceDraftBranchNew))))
                            .child(style::ghost_button()
                                .selected(move || !new_branch.get())
                                .disabled(move || unavailable() || composing.get())
                                .on_press(move || new_branch.set(false))
                                .child(text(move || tr(copy, MessageId::WorkspaceDraftBranchExisting))))
                            .child(composer_pill_picker(
                                || ComposerPickerKind::Options, copy, ComposerPickerSearch::new(),
                                move || busy.get(), read_label,
                                move || branch.get().unwrap_or_else(read_label),
                                move || branches.with(|rows| rows.iter().map(|row| {
                                    let id = row.name.clone();
                                    let selected = branch.with(|selected| selected.as_ref() == Some(&id));
                                    let checked_out = row.checked_out;
                                    let key = id.clone();
                                    ComposerPickerOption {
                                        id: id.clone(), label: id, mark: None,
                                        description: checked_out.then(|| tr(copy, MessageId::WorkspaceDraftBranchInUse)),
                                        tooltip: None, aria_label: None, group: None, selected,
                                        enabled: Rc::new(move || !unavailable() && !composing.get() && (new_branch.get() || !checked_out)),
                                        select: Rc::new(move || branch.set(Some(key.clone()))),
                                    }
                                }).collect()),
                                || true, || style::icon("git-branch").size(px(dimension::COMPACT_ICON)).into_element(),
                            ))
                            .child(style::ghost_label_button("refresh-cw")
                                .accessibility_label(move || Some(tr(copy, MessageId::GitRefresh).into()))
                                .disabled(move || !can_read())
                                .on_press(move || { if can_read() { refresh(git::Request::Read); } })
                                .child(text(move || tr(copy, MessageId::GitRefresh))))
                        )
                        .child(when(move || new_branch.get(), move || {
                            dialog::field()
                                .label(move || tr(copy, MessageId::WorkspaceDraftBranchName))
                                .placeholder(move || tr(copy, MessageId::WorkspaceDraftBranchName))
                                .value(move || name.get())
                                .on_change(move |value: &str| name.set(value.to_owned()))
                                .on_composition_change(move |event: &nsh_core::element::Composition| composing.set(event.composing))
                        }))
                }))
                .child(when(move || prepared_here.with(Option::is_some), move || {
                    text(move || prepared_here.get().map(|p| p.display().to_string()).unwrap_or_default()).modern_secondary().truncate()
                }))
                .child(view().flex_row().items_center().gap(px(space::XS))
                    .child(style::action_button()
                        .disabled(move || !can_read() || (prepared_here.with(Option::is_none) && choice().is_none()))
                        .on_press(move || {
                            if !can_read() { return; }
                            if let (Some(scope), Some(path)) = (capture.get_untracked(), prepared_here.get_untracked()) {
                                retry.register_draft_worktree(scope.visit, scope.source.service, path, project_add);
                            } else if let Some(checkout) = choice() {
                                dispatch(git::Request::Create(checkout));
                            }
                        })
                        .child(text(move || tr(copy, if prepared_here.with(Option::is_some) { MessageId::NavigatorAddProject } else { MessageId::WorkspaceDraftCheckoutPrepare }))))
                    .child(style::ghost_button().disabled(move || unavailable() || composing.get())
                        .on_press(fold).child(text(move || tr(copy, MessageId::NavigatorCancel)))))
                .child(when(move || busy.get(), move || text(move || tr(copy, MessageId::WorkspaceDraftCheckoutBusy)).modern_secondary()))
        }))
        .child(when(move || feedback.with(Option::is_some), move || {
            text(move || feedback.get().unwrap_or_default()).modern_secondary().text_color(style::color(ColorRole::Danger))
        }))
}
