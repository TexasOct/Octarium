//! Bounded, read-only Git pane. Exact returned targets, never display labels,
//! are captured for history and immutable first-parent file reads.
use std::{
    cell::RefCell,
    hash::{Hash, Hasher},
    rc::Rc,
};

use nsh_core::prelude::*;
use octarium_api::git::{GitCommitFile, GitCommitTarget, GitDiffContent};
use octarium_i18n::{
    I18n,
    message::{MessageId, UiValue},
};

mod changes;
mod presentation;
mod start;
mod status;
#[cfg(test)]
mod tests;

/// The window's resolved, reactive locale; changing it preserves Git selections.
pub type GitCopy = ReadSignal<Rc<RefCell<I18n>>>;

fn tr(copy: GitCopy, id: MessageId) -> String {
    copy.with(|i18n| i18n.borrow_mut().tr(id, &[]))
}

fn count(copy: GitCopy, id: MessageId, value: usize) -> String {
    copy.with(|i18n| {
        i18n.borrow_mut()
            .tr(id, &[("count", UiValue::Unsigned(value as u64))])
    })
}
use octarium_ui_surface::{DrawerPage, Page, PageDescriptor, PageId};
use octarium_ui_theme::style::{self, ModernStyled, dimension, space};

use super::FilesModel;
use crate::git::reader::{GitAction, GitIntent, GitPresence, GitScope, GitView};
use crate::git::setup::SetupStep;
use crate::navigator::projection::TreeProjectionKind;
use crate::view::files::icons;

/// Opens a linked worktree the pane just created as an application workspace.
/// Registration and navigation belong to the host; the pane knows only the
/// exact path it asked Git to create.
#[derive(Clone)]
pub struct GitWorkspaceOpen(pub Rc<dyn Fn(std::path::PathBuf) -> Result<(), String>>);

/// Admits one exact Git intent into the reader; `Err` is shown as refusal.
pub type Submit = Rc<dyn Fn(GitIntent) -> Result<(), String>>;

pub const GIT_DRAWER: PageDescriptor = PageDescriptor {
    id: PageId("octarium.git/status"),
    title: MessageId::ShellInspectorGit,
    icon: "git-branch",
};

pub struct GitDrawerPage<M> {
    pub model: Signal<M>,
    pub submit: Submit,
    pub blocked: Memo<bool>,
    pub visible: Memo<bool>,
    pub copy: GitCopy,
}

impl<M: FilesModel> Page for GitDrawerPage<M> {
    const DESCRIPTOR: PageDescriptor = GIT_DRAWER;

    fn mount(self) -> AnyElement {
        git_panel_localized(
            self.model,
            self.submit,
            self.blocked,
            self.visible,
            self.copy,
        )
        .into_element()
    }
}

impl<M: FilesModel> DrawerPage for GitDrawerPage<M> {}

// Row ownership follows immutable authority, not an individual read operation.
#[derive(Clone, PartialEq, Eq)]
struct HistoryIdentity(GitScope, GitCommitTarget);
impl Hash for HistoryIdentity {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.workspace.hash(state);
        self.0.request.hash(state);
        self.0.incarnation.hash(state);
        self.1.workspace.hash(state);
        self.1.service.hash(state);
        self.1.repository.common_directory.hash(state);
        self.1.repository.git_directory.hash(state);
        self.1.repository.worktree_root.hash(state);
        self.1.repository.workspace_root.hash(state);
        self.1.commit.oid.hash(state);
    }
}

/// A change row belongs to a path within one commit, never to a position.
#[derive(Clone, PartialEq, Eq)]
struct ChangeIdentity(HistoryIdentity, String);
impl Hash for ChangeIdentity {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.hash(state);
        self.1.hash(state);
    }
}

#[derive(Clone, PartialEq, Eq)]
struct FileIdentity(HistoryIdentity, GitCommitFile);
impl Hash for FileIdentity {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.hash(state);
        self.1.path.as_bytes().hash(state);
        self.1
            .original_path
            .as_ref()
            .map(|path| path.as_bytes())
            .hash(state);
    }
}

fn history_available(view: &GitView, identity: &HistoryIdentity) -> bool {
    !view.loading
        && view.scope.as_ref() == Some(&identity.0)
        && view.snapshot.as_ref().is_some_and(|snapshot| {
            snapshot.workspace == identity.1.workspace
                && snapshot.service == identity.1.service
                && snapshot.repository == identity.1.repository
                && snapshot.value.log.contains(&identity.1.commit)
        })
}

fn repository<M: FilesModel>(model: &Signal<M>) -> bool {
    model.with(|m| matches!(m.git().presence, GitPresence::Repository))
}

fn file_available(view: &GitView, identity: &FileIdentity) -> bool {
    history_available(view, &identity.0)
        && view.target.as_ref() == Some(&identity.0.1)
        && view.changes.as_ref().is_some_and(|changes| {
            changes.commit == identity.0.1.commit && changes.files.contains(&identity.1)
        })
}

/// Locale-aware Git pane. The legacy entry point retains its English fallback;
/// the App should pass the same locale signal it gives the Files pane here.
pub fn git_panel_localized<M: FilesModel>(
    model: Signal<M>,
    admit: Submit,
    blocked: Memo<bool>,
    visible: Memo<bool>,
    copy: GitCopy,
) -> impl IntoElement {
    let refused = signal(None::<(GitScope, String)>);
    // Fold state is a view concern, keyed by path so a refresh cannot move it to
    // a neighbour. New directories arrive expanded.
    let folded = signal(std::collections::BTreeSet::<String>::new());
    // A form the reader asked for, not a step the repository derived. It is
    // cleared as soon as the fact it writes becomes true.
    let requested = signal(None::<SetupStep>);
    // The grip's own state: the height it settled at and the height a drag
    // started from. Both are view state, reset when the drawer closes.
    let split = signal(240.0_f32);
    let drag = signal(None::<f32>);
    let submit: Rc<dyn Fn(GitIntent) -> Result<(), String>> = Rc::new(move |intent: GitIntent| {
        let scope = intent.scope.clone();
        let result = admit(intent);
        refused.set(result.as_ref().err().map(|error| (scope, error.clone())));
        result
    });
    // Only a real failure is an error worth interrupting for. Absence, an
    // unusable repository and setup refusals stay inside the pane.
    super::observe_error(move || {
        model.with(|m| {
            let view = m.git();
            if matches!(view.presence, GitPresence::Failed) {
                return view.diagnostic.clone().or_else(|| view.error.clone());
            }
            view.error.clone()
        })
    });
    // Facts settle a request: once the worktree exists or a remote is set, the
    // form that asked for it has nothing left to say.
    effect(move || {
        let remote_set = model.with(|m| {
            m.git()
                .snapshot
                .as_ref()
                .is_some_and(|s| !s.value.remotes.is_empty())
        });
        // The worktree form stays open after it succeeds: the same card becomes
        // the receipt for what it created (the exact path and the action that
        // opens it). Closing it there would drop the only way back to the tree.
        match requested.get() {
            Some(SetupStep::Remote) if remote_set => requested.set(None),
            _ => {}
        }
        // A dismissal still closes it, and so does leaving the step behind.
        if requested.get() == Some(SetupStep::Worktree)
            && model.with(|m| m.git().setup.dismissed_worktree)
        {
            requested.set(None);
        }
    });
    let open = use_context::<GitWorkspaceOpen>();
    let drafts = start::Drafts::new();
    // Probe facts seed the drafts once; typed input always wins.
    let seeded = drafts.clone();
    effect(move || {
        let (branch, name, email) = model.with(|m| {
            let setup = &m.git().setup;
            (
                setup.branch.clone(),
                setup.identity_name.clone(),
                setup.identity_email.clone(),
            )
        });
        if seeded.branch.get().is_empty() && !branch.is_empty() {
            seeded.branch.set(branch);
        }
        if seeded.name.get().is_empty() && !name.is_empty() {
            seeded.name.set(name);
        }
        if seeded.email.get().is_empty() && !email.is_empty() {
            seeded.email.set(email);
        }
        // The worktree card derives a sibling destination from the repository
        // the pane already resolved.
        if model.with(|m| {
            m.git().setup_step() == Some(crate::git::setup::SetupStep::Worktree)
        }) && let Some(root) = model.with(|m| {
            m.git()
                .snapshot
                .as_ref()
                .map(|snapshot| snapshot.repository.worktree_root.clone())
        }) {
            seeded.seed_worktree(&root);
        }
    });
    // Facts for the guidance cards come from the probe, not from assumptions:
    // a root without a repository has no status to read. A refusal or an
    // in-flight read stops this from repeating.
    let probe_submit = submit.clone();
    effect(move || {
        let needs = model.with(|m| {
            let view = m.git();
            !matches!(
                view.presence,
                GitPresence::Repository | GitPresence::Unknown
            ) && view.probe.is_none()
                && !view.loading
                && view.setup.refusal.is_none()
        });
        if needs {
            let _ = start::admit(&model, &probe_submit, || GitAction::Probe);
        }
    });
    let observe_once = submit.clone();
    // One attempt per pane, not per frame: a failed observation leaves the
    // snapshot empty without raising loading, which would otherwise loop.
    let observed = signal(false);
    effect(move || {
        if observed.get() {
            return;
        }
        let needs = model.with(|m| {
            let view = m.git();
            matches!(view.presence, GitPresence::Repository)
                && view.snapshot.is_none()
                && !view.loading
                && view.scope.is_some()
        });
        if needs && let Some(scope) = model.with(|m| m.git().scope.clone()) {
            observed.set(true);
            let generation = model.with(|m| m.git().generation);
            let _ = observe_once(GitIntent {
                scope,
                generation,
                action: GitAction::Observe,
            });
        }
    });
    let refresh = submit.clone();
    let setup_submit = submit.clone();
    let history = submit.clone();
    let files = submit;
    let disabled = computed(move || {
        blocked.get() || model.with(|m| m.git().loading || m.git().scope.is_none())
    });
    view()
        .flex_col()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .style_when(move || !visible.get(), |s| s.hidden())
        // C60: no separate "Git" title row; a quiet toolbar with the refresh.
        .child(
            view()
                .flex_row()
                .items_center()
                .min_h(px(dimension::CONTROL_HEIGHT))
                .px(px(dimension::INSPECTOR_HEADER_INSET_X))
                .child(
                    text(move || tr(copy, MessageId::GitLocalOnly))
                        .modern_secondary()
                        .flex_1(),
                )
                .child(when(
                    move || repository(&model),
                    {
                        let form = requested;
                        move || {
                            let worktree = form;
                            let remote = form;
                            let branch_label = move || Some(tr(copy, MessageId::GitSetupWorktreeTitle).into());
                            let remote_label = move || Some(tr(copy, MessageId::GitSetupRemoteTitle).into());
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(space::XXS))
                                .child(
                                    style::icon_action("git-branch")
                                        .accessibility_label(branch_label)
                                        // A linked worktree needs a commit to branch from.
                                        .disabled(move || model.with(|m| m.git().unborn()))
                                        .selected(move || {
                                            worktree.get() == Some(SetupStep::Worktree)
                                        })
                                        .on_press(move || {
                                            worktree.set(if worktree.get_untracked()
                                                == Some(SetupStep::Worktree)
                                            {
                                                None
                                            } else {
                                                Some(SetupStep::Worktree)
                                            });
                                        }),
                                )
                                .child(
                                    style::icon_action("globe")
                                        .accessibility_label(remote_label)
                                        .selected(move || {
                                            remote.get() == Some(SetupStep::Remote)
                                        })
                                        .on_press(move || {
                                            remote.set(if remote.get_untracked()
                                                == Some(SetupStep::Remote)
                                            {
                                                None
                                            } else {
                                                Some(SetupStep::Remote)
                                            });
                                        }),
                                )
                        }
                    },
                ))
                .child(
                    style::icon_action("list")
                        .accessibility_label(move || {
                            Some(tr(copy, MessageId::GitLoadHistory).into())
                        })
                        .disabled(move || disabled.get())
                        .on_press(move || {
                            if disabled.get_untracked() {
                                return;
                            }
                            let view = model.with_untracked(|m| m.git().clone());
                            if let Some(scope) = view.scope {
                                // Presence and history are separate reads; a
                                // missing repository must not submit a history
                                // read that can only fail.
                                let action = if matches!(view.presence, GitPresence::Repository) {
                                    GitAction::Observe
                                } else {
                                    GitAction::Probe
                                };
                                let _ = refresh(GitIntent {
                                    scope,
                                    generation: view.generation,
                                    action,
                                });
                            }
                        }),
                ),
        )
        .child(
            view()
                .flex_col()
                .flex_1()
                .min_h(px(0.0))
                // Two zones, one grip: changes above, history below. The reader
                // decides which one gets the room.
                .child(
                    view()
                        .flex_col()
                        .flex_none()
                        .h(move || px(split.get()))
                        .min_h(px(0.0))
                        .child(
                            octarium_ui_theme::style::quiet_scroll()
                                .flex_1()
                                .min_h(px(0.0))
                                .child(
                            view()
                                .px(px(dimension::FILE_TREE_INSET_X))
                                .pb(px(space::SM))
                                .gap(px(space::SM))
                        .child(
                            text(move || {
                                if model.with(|m| m.git().overview_pending) {
                                    tr(copy, MessageId::GitLoading)
                                } else {
                                    String::new()
                                }
                            })
                            .modern_secondary(),
                        )
                        .child(when(
                            move || {
                                // Presence without a repository needs guidance,
                                // and so does a repository that has none of its
                                // own commits yet.
                                !repository(&model)
                                    || model.with(|m| m.git().setup_step().is_some())
                                    || requested.get().is_some()
                            },
                            move || {
                                start::body(
                                    model,
                                    requested,
                                    copy,
                                    drafts.clone(),
                                    setup_submit.clone(),
                                    open.clone(),
                                )
                            },
                        ))
                        .child(when(
                            move || repository(&model),
                            move || presentation::status(model, copy),
                        ))
                        ),
                            ),
                    ),
                )
                .child(
                    nsh_base::resize_handle()
                        .axis(nsh_core::geometry::Axis::Vertical)
                        .edge(nsh_base::HandleEdge::Trailing)
                        .accessibility_label(move || {
                            Some(tr(copy, MessageId::GitLog).into())
                        })
                        .on_drag_start(move || drag.set(Some(split.get_untracked())))
                        .on_drag_move(move |offset: &Points| {
                            if let Some(origin) = drag.get_untracked() {
                                // The band reports movement along its axis; the
                                // band sits below the zone it resizes.
                                split.set((origin - offset.0).clamp(80.0, 900.0));
                            }
                        })
                        .on_drag_end(move |_: &Points| drag.set(None))
                        .child(
                            view()
                                .w_full()
                                .h(px(dimension::BORDER))
                                .bg(style::color(style::ColorRole::SoftBorder)),
                        ),
                )
                .child(
                    view()
                        .flex_col()
                        .flex_1()
                        .min_h(px(0.0))
                        .child(
                    octarium_ui_theme::style::quiet_scroll()
                        .flex_1()
                        .min_h(px(0.0))
                        .child(
                            view()
                                .px(px(dimension::FILE_TREE_INSET_X))
                                .pb(px(space::SM))
                                .gap(px(space::SM))
                        .child(when(
                            move || repository(&model),
                            move || {
                                text(move || tr(copy, MessageId::GitLog))
                                    .modern_type(style::typography::HEADING)
                            },
                        ))
                        .child(when(
                            move || repository(&model),
                            move || {
                                text(move || tr(copy, MessageId::GitLogLimit)).modern_secondary()
                            },
                        ))
                        .child(
                            text(move || {
                                model.with(|m| {
                                    if m.git()
                                        .snapshot
                                        .as_ref()
                                        .is_some_and(|s| s.value.log.is_empty())
                                    {
                                        tr(copy, MessageId::GitEmptyLog)
                                    } else {
                                        String::new()
                                    }
                                })
                            })
                            .modern_secondary(),
                        )
                        .child(each(
                            move || {
                                model.with(|m| {
                                    m.git()
                                        .scope
                                        .as_ref()
                                        .zip(m.git().snapshot.as_ref())
                                        .map(|(scope, snapshot)| {
                                            snapshot
                                                .value
                                                .log
                                                .iter()
                                                .take(100)
                                                .map(|commit| {
                                                    (
                                                        scope.clone(),
                                                        m.git().generation,
                                                        GitCommitTarget {
                                                            service: snapshot.service.clone(),
                                                            workspace: snapshot.workspace.clone(),
                                                            repository: snapshot.repository.clone(),
                                                            commit: commit.clone(),
                                                        },
                                                    )
                                                })
                                                .collect::<Vec<_>>()
                                        })
                                        .unwrap_or_default()
                                })
                            },
                            |row| HistoryIdentity(row.0.clone(), row.2.clone()),
                            move |commit, _| {
                                let history = history.clone();
                                let row = commit.get_untracked();
                                let identity = Rc::new(HistoryIdentity(row.0, row.2));
                                let enabled_identity = identity.clone();
                                read_button()
                                    .accessibility_label(move || {
                                        let c = commit.get().2.commit;
                                        Some(
                                            format!(
                                                "{} {} · {}",
                                                tr(copy, MessageId::GitViewCommit),
                                                c.oid,
                                                c.subject
                                            )
                                            .into(),
                                        )
                                    })
                                    .disabled(move || {
                                        disabled.get()
                                            || !model.with(|m| {
                                                history_available(m.git(), &enabled_identity)
                                            })
                                    })
                                    .selected(move || {
                                        model.with(|m| {
                                            m.git()
                                                .target
                                                .as_ref()
                                                .is_some_and(|t| *t == commit.get().2)
                                        })
                                    })
                                    .on_press(move || {
                                        let row = commit.get_untracked();
                                        let current = model.with_untracked(|m| m.git().clone());
                                        if disabled.get_untracked()
                                            || row.0 != identity.0
                                            || row.2 != identity.1
                                            || row.1 != current.generation
                                            || !history_available(&current, &identity)
                                        {
                                            return;
                                        }
                                        let _ = history(GitIntent {
                                            scope: identity.0.clone(),
                                            generation: current.generation,
                                            action: GitAction::Changes(identity.1.clone()),
                                        });
                                    })
                                    // Two lines: what the commit says, then who
                                    // wrote it. One line could only ever show one.
                                    .child(
                                        view()
                                            .flex_col()
                                            .flex_1()
                                            .min_w(px(0.0))
                                            .child(
                                                text(move || {
                                                    let c = commit.get().2.commit;
                                                    format!(
                                                        "{} · {}",
                                                        c.oid.chars().take(8).collect::<String>(),
                                                        c.subject
                                                    )
                                                })
                                                .whitespace_nowrap(),
                                            )
                                            .child(
                                                text(move || commit.get().2.commit.author.clone())
                                                    .modern_type(style::typography::SECONDARY)
                                                    .text_color(style::color(
                                                        style::ColorRole::Quiet,
                                                    ))
                                                    .whitespace_nowrap(),
                                            ),
                                    )
                            },
                        ))
                        .child(
                            octarium_ui_theme::style::quiet_scroll_x()
                                .min_w(px(0.0))
                                .child(view().flex_col().min_w(px(0.0)).child(each(
                            move || {
                                model.with(|m| {
                                    m.git()
                                        .scope
                                        .as_ref()
                                        .zip(m.git().target.as_ref())
                                        .zip(m.git().changes.as_ref())
                                        .map(|((scope, target), changes)| {
                                            changes::rows(&changes.files, &folded.get())
                                                .into_iter()
                                                .take(200)
                                                .map(|row| {
                                                    (
                                                        scope.clone(),
                                                        m.git().generation,
                                                        target.clone(),
                                                        row,
                                                    )
                                                })
                                                .collect::<Vec<_>>()
                                        })
                                        .unwrap_or_default()
                                })
                            },
                            |row| {
                                ChangeIdentity(
                                    HistoryIdentity(row.0.clone(), row.2.clone()),
                                    row.3.key.clone(),
                                )
                            },
                            move |row, _| {
                                let files = files.clone();
                                let folded = folded.clone();
                                let (scope, generation, target, entry): (
                                    GitScope,
                                    u64,
                                    GitCommitTarget,
                                    changes::ChangeRow,
                                ) = row.get_untracked();
                                let key = entry.key.clone();
                                let name = entry.name.clone();
                                let directory = entry.directory;
                                let expanded = entry.expanded;
                                let change = entry.change;
                                // The row already carries the file's position; a press
                                // never rescans the list by path.
                                let file = entry.file.and_then(|index| {
                                    model.with_untracked(|m| {
                                        m.git().changes.as_ref().and_then(|changes| {
                                            changes.files.get(index).cloned()
                                        })
                                    })
                                });
                                let identity = Rc::new(HistoryIdentity(scope.clone(), target.clone()));
                                let available = {
                                    let identity = identity.clone();
                                    let file = file.clone();
                                    move || {
                                        file.clone().is_some_and(|candidate| {
                                            model.with(|m| {
                                                file_available(
                                                    m.git(),
                                                    &FileIdentity((*identity).clone(), candidate),
                                                )
                                            })
                                        })
                                    }
                                };
                                let available = Rc::new(available);
                                let enabled = available.clone();
                                let label = key.clone();

                                read_button()
                                    .h(px(dimension::FILE_TREE_ROW_HEIGHT))
                                    .gap(px(space::XS))
                                    .rounded(px(dimension::FILE_TREE_ROW_RADIUS))
                                    .accessibility_label(move || Some(label.clone().into()))
                                    .disabled(move || disabled.get() || (!directory && !enabled()))
                                    .child(when(move || directory, {
                                        let icon_name = entry.name.clone();
                                        move || {
                                            let icon_name = icon_name.clone();
                                            nsh_core::element::svg(move || {
                                                icons::source(
                                                    &TreeProjectionKind::Directory,
                                                    &icon_name,
                                                    expanded,
                                                    false,
                                                )
                                            })
                                            .size(px(dimension::FILE_TREE_ICON))
                                            .flex_none()
                                        }
                                    }))
                                    .child(when(
                                        move || !directory,
                                        move || {
                                            text(move || {
                                                change.map_or_else(String::new, |status| {
                                                    status::symbol(status).to_owned()
                                                })
                                            })
                                            .modern_secondary()
                                        },
                                    ))
                                    .child(
                                        text(move || name.clone())
                                            .flex_none()
                                            .whitespace_nowrap(),
                                    )
                                    .on_press({
                                        let files = files.clone();
                                        let folded = folded.clone();
                                        let scope = scope.clone();
                                        let target = target.clone();
                                        let key = key.clone();
                                        let file = file.clone();
                                        move || {
                                            if disabled.get_untracked() {
                                                return;
                                            }
                                            if directory {
                                                let mut next = folded.get_untracked();
                                                if !next.remove(&key) {
                                                    next.insert(key.clone());
                                                }
                                                folded.set(next);
                                                return;
                                            }
                                            let current = model.with_untracked(|m| m.git().clone());
                                            let Some(candidate) = file.clone() else {
                                                return;
                                            };
                                            if current.generation != generation
                                                || current.scope.as_ref() != Some(&scope)
                                                || current.target.as_ref() != Some(&target)
                                                || !file_available(
                                                    &current,
                                                    &FileIdentity(
                                                        HistoryIdentity(scope.clone(), target.clone()),
                                                        candidate.clone(),
                                                    ),
                                                )
                                            {
                                                return;
                                            }
                                            let _ = files(GitIntent {
                                                scope: scope.clone(),
                                                generation: current.generation,
                                                action: GitAction::Diff(target.clone(), candidate),
                                            });
                                        }
                                    })
                            },
                                ))),
                        )
                        .child(
                            view()
                                .w_full()
                                .min_w(px(0.0))
                                .modern_inset()
                                .border(px(dimension::BORDER))
                                .border_color(style::color(style::ColorRole::SoftBorder))
                                .rounded(px(style::shape::CODE))
                                .p(px(space::SM))
                                .style_when(
                                    move || model.with(|m| m.git().diff.is_none()),
                                    |s| s.hidden(),
                                )
                                .child(
                                    text(move || {
                                        model.with(|m| {
                                            m.git().diff.as_ref().map_or_else(String::new, |diff| {
                                                presentation::diff_text(&diff.content, copy)
                                            })
                                        })
                                    })
                                    .modern_type(style::typography::CODE)
                                    .font_family("monospace"),
                                ),
                        ),
                    ),
                ),
        )
}

fn read_button() -> nsh_base::ButtonElement {
    nsh_base::button()
        .w_full()
        .min_w(px(0.0))
        .min_h(px(dimension::CONTROL_HEIGHT))
        .px(px(space::SM))
        .rounded(px(style::shape::CONTROL))
        .modern_type(style::typography::TAB)
        .text_color(style::color(style::ColorRole::Text))
        .hover(|s| s.bg(style::color(style::ColorRole::Hover)))
        .active(|s| s.bg(style::color(style::ColorRole::Raised)))
        .disabled_style(|s| s.text_color(style::color(style::ColorRole::Quiet)))
        .selected_style(|s| s.bg(style::color(style::ColorRole::Selection)))
}
