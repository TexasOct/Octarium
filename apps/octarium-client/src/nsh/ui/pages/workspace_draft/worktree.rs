//! Inline options for the checkout prepared by the daemon on first send.
use std::sync::mpsc::TryRecvError;

use octarium_ui_theme::style::{ColorRole, dimension};

use super::*;
use crate::nsh::window::{DraftProjectAdd, Page, draft_checkout as git, model::Model};

#[derive(Clone, Debug, Eq, PartialEq)]
struct Capture {
    visit: u64,
    source: git::Source,
}

fn source(model: &Model, project: Option<(BackendId, ProjectId)>, visit: u64) -> Option<Capture> {
    let (backend, project) = project?;
    let service = model.draft_service(&backend)?;
    let host = model
        .daemons
        .iter()
        .find(|host| host.connected && host.service.as_ref() == Some(service))?;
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
    receipt: git::Receipt,
}

/// A two-way choice uses the same pill and popup as the draft target pickers.
fn mode_pill(
    copy: Copy,
    label: MessageId,
    labels: [MessageId; 2],
    icons: [&'static str; 2],
    current: Signal<bool>,
    locked: impl Fn() -> bool + std::marker::Copy + 'static,
    allowed: impl Fn(bool) -> bool + std::marker::Copy + 'static,
    choose: impl Fn(bool) + 'static,
) -> impl IntoElement {
    let choose = Rc::new(choose);
    composer_pill_picker(
        || ComposerPickerKind::Options,
        copy,
        ComposerPickerSearch::new(),
        locked,
        move || tr(copy, label),
        move || tr(copy, labels[usize::from(current.get())]),
        move || {
            [false, true]
                .into_iter()
                .map(|mode| {
                    let choose = choose.clone();
                    let label = tr(copy, labels[usize::from(mode)]);
                    ComposerPickerOption {
                        id: mode.to_string(),
                        aria_label: Some(label.clone()),
                        label,
                        mark: None,
                        description: None,
                        tooltip: None,
                        group: None,
                        selected: current.get() == mode,
                        enabled: Rc::new(move || !locked() && allowed(mode)),
                        select: Rc::new(move || {
                            if !locked() && allowed(mode) {
                                choose(mode);
                            }
                        }),
                    }
                })
                .collect()
        },
        || true,
        move || {
            dynamic(move || {
                style::icon(icons[usize::from(current.get())])
                    .size(px(dimension::COMPOSER_THINKING_ICON))
            })
            .into_element()
        },
    )
}

pub(super) fn controls(
    state: ViewState,
    project: Signal<Option<(BackendId, ProjectId)>>,
    project_add: Signal<DraftProjectAdd>,
    sending: Signal<bool>,
    copy: Copy,
) -> (
    impl IntoElement,
    impl IntoElement,
    impl IntoElement,
    Memo<Option<String>>,
    Signal<bool>,
) {
    let model = state.model;
    let page = state.page;
    let visit = state.draft_visit();
    let capture = computed(move || model.with(|model| source(model, project.get(), visit.get())));
    let isolated = signal(false);
    let job = stored(RefCell::new(None::<Job>));
    let busy = signal(false);
    let branches = signal(Vec::<git::Branch>::new());
    let loaded_from = signal(None::<Capture>);
    let branch = signal(None::<String>);
    let feedback = signal(None::<String>);
    let blocked = state.composition_blocked();
    let locked =
        move || sending.get() || blocked.get() || project_add.get() == DraftProjectAdd::Pending;
    effect(move || {
        page.get();
        visit.get();
        project.get();
        isolated.set(false);
    });
    effect(move || {
        let source = capture.get();
        let active = isolated.get();
        loaded_from.set(None);
        branch.set(None);
        branches.set(Vec::new());
        feedback.set(None);
        busy.set(false);
        job.with(|slot| {
            slot.borrow_mut().take();
        });
        if !active || page.get() != Page::LocalDraft {
            return;
        }
        let Some(capture) = source else {
            feedback.set(Some(tr(copy, MessageId::WorkspaceDraftCheckoutUnavailable)));
            return;
        };
        match state.read_draft_branches(capture.source.clone()) {
            Ok(receipt) => {
                job.with(|slot| *slot.borrow_mut() = Some(Job { capture, receipt }));
                busy.set(true);
            }
            Err(error) => feedback.set(Some(error)),
        }
    });
    set_interval(Duration::from_millis(32), move || {
        let result = job.with(|slot| {
            let mut slot = slot.borrow_mut();
            let pending = slot.as_ref()?;
            let result = match pending.receipt.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => {
                    Err(tr(copy, MessageId::WorkspaceDraftCheckoutUnavailable))
                }
            };
            Some((slot.take().unwrap().capture, result))
        });
        let Some((completed, result)) = result else {
            return;
        };
        if !isolated.get_untracked() || capture.get_untracked().as_ref() != Some(&completed) {
            return;
        }
        busy.set(false);
        match result {
            Ok(rows) if !rows.is_empty() => {
                branch.set(
                    rows.iter()
                        .find(|row| row.current)
                        .or(rows.first())
                        .map(|row| row.name.clone()),
                );
                branches.set(rows);
                loaded_from.set(Some(completed));
            }
            Err(error) => feedback.set(Some(error)),
            _ => feedback.set(Some(tr(copy, MessageId::WorkspaceDraftCheckoutUnavailable))),
        }
    });
    let current_branches =
        move || capture.with(|scope| scope.is_some() && loaded_from.with(|loaded| loaded == scope));
    let base = computed(move || {
        if !isolated.get() || busy.get() || !current_branches() {
            return None;
        }
        let name = branch.get()?;
        branches.with(|rows| {
            rows.iter()
                .find(|row| row.name == name)
                .map(|row| row.oid.clone())
        })
    });
    let folder = view().flex_none().child(mode_pill(
        copy,
        MessageId::WorkspaceDraftCheckoutFolder,
        [
            MessageId::WorkspaceDraftFolderProject,
            MessageId::WorkspaceDraftFolderWorktree,
        ],
        ["folder", "worktree"],
        isolated,
        locked,
        move |mode| !mode || capture.with(Option::is_some),
        move |mode| isolated.set(mode),
    ));
    let branch_label = move || tr(copy, MessageId::WorkspaceDraftBranchBase);
    let branch_picker = view()
        .flex_none()
        .style_when(move || !isolated.get(), |s| s.hidden())
        .child(composer_pill_picker(
            || ComposerPickerKind::Options,
            copy,
            ComposerPickerSearch::new(),
            move || locked() || busy.get() || !current_branches(),
            branch_label,
            move || branch.get().unwrap_or_else(branch_label),
            move || {
                let scope = capture.get();
                branches.with(|rows| {
                    rows.iter()
                        .map(|row| {
                            let name = row.name.clone();
                            let choice = name.clone();
                            let scope = scope.clone();
                            let valid =
                                move || !locked() && isolated.get() && capture.get() == scope;
                            let enabled = valid.clone();
                            ComposerPickerOption {
                                id: name.clone(),
                                aria_label: Some(name.clone()),
                                selected: branch.with(|value| value.as_ref() == Some(&name)),
                                label: name,
                                mark: None,
                                description: None,
                                tooltip: None,
                                group: None,
                                enabled: Rc::new(enabled),
                                select: Rc::new(move || {
                                    if valid() {
                                        branch.set(Some(choice.clone()));
                                    }
                                }),
                            }
                        })
                        .collect()
                })
            },
            || true,
            || {
                style::icon("git-branch")
                    .size(px(dimension::COMPOSER_THINKING_ICON))
                    .into_element()
            },
        ));
    let error = when(
        move || isolated.get() && feedback.with(Option::is_some),
        move || {
            text(move || feedback.get().unwrap_or_default())
                .modern_secondary()
                .text_color(style::color(ColorRole::Danger))
        },
    );
    (folder, branch_picker, error, base, isolated)
}
