//! Retained file/Git inspector. The injected service performs all blocking work.
mod changes;
pub(crate) mod context;
mod details;
mod diff;
pub mod host;
pub(crate) mod model;
mod port;
#[cfg(test)]
mod tests;

use std::{rc::Rc, sync::Arc};

use changes::{ChangeRow, ChangeTree};
use gpui_kit::{
    App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Task,
    TestSupportExt as _, Window, component::StyledExt as _, div, prelude::FluentBuilder as _,
};
use octarium_api::{
    BackendError, ErrorCode,
    git::{GitMutation, GitObservation, GitSnapshot},
};
use octarium_domain::{settings::locale::SupportedLocale, workspace::WorkspaceFileId};
use octarium_i18n::{
    I18n,
    message::{MessageId, UiValue},
};
use octarium_ui_theme::MaterialTokens;
pub use port::{GitCancel, GitCompletion, GitJob, GitReadJob, GitService};

use crate::navigator::FilesNavigator;

pub(crate) type OpenFile = Rc<dyn Fn(WorkspaceFileId, &mut Window, &mut App)>;
pub(crate) type DirtyFile = Rc<dyn Fn(&WorkspaceFileId, &App) -> bool>;
pub(crate) type DockOpen = Rc<dyn Fn(host::CommitOpenRequest, &mut Window, &mut App)>;
pub(crate) struct GitScope {
    pub workspace: octarium_api::WorkspaceKey,
    pub root: std::path::PathBuf,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GitPage {
    Status,
    Log,
    Branches,
}

pub(crate) struct GitPane {
    service: Arc<dyn GitService>,
    navigator: Entity<FilesNavigator>,
    root: std::path::PathBuf,
    workspace: octarium_api::WorkspaceKey,
    open: OpenFile,
    dirty: DirtyFile,
    locale: SupportedLocale,
    observation: Option<Arc<GitObservation<GitSnapshot>>>,
    error: Option<BackendError>,
    notice: Option<MessageId>,
    unavailable: bool,
    page: GitPage,
    active: bool,
    visible: bool,
    generation: u64,
    pending: Option<Pending>,
    refresh_queued: bool,
    changes: Entity<ChangeTree>,
    log_scroll: gpui_kit::UniformListScrollHandle,
    branch_scroll: gpui_kit::UniformListScrollHandle,
    pub(crate) dock_open: Option<DockOpen>,
    diff_windows: diff::NativeWindows,
}
struct Pending {
    cancel: GitCancel,
    writing: bool,
    discard: bool,
    _task: Task<()>,
}
impl Drop for Pending {
    fn drop(&mut self) {
        (self.cancel)();
    }
}

impl GitPane {
    pub(crate) fn new(
        service: Arc<dyn GitService>,
        navigator: Entity<FilesNavigator>,
        scope: GitScope,
        open: OpenFile,
        dirty: DirtyFile,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let GitScope { root, workspace } = scope;
        let changes = cx.new(ChangeTree::new);
        // The tree receives this pane's weak identity after construction.
        Self {
            service,
            navigator,
            root,
            workspace,
            open,
            dirty,
            locale: SupportedLocale::EnUs,
            observation: None,
            error: None,
            notice: None,
            unavailable: false,
            page: GitPage::Status,
            active: false,
            visible: true,
            generation: 0,
            pending: None,
            refresh_queued: false,
            changes,
            log_scroll: Default::default(),
            branch_scroll: Default::default(),
            diff_windows: Default::default(),
            dock_open: None,
        }
    }
    pub(crate) fn initialize(&mut self, cx: &mut Context<Self>) {
        let pane = cx.weak_entity();
        self.changes
            .update(cx, |changes, _| changes.pane = Some(pane));
    }
    fn text(&self, id: MessageId) -> String {
        I18n::new(self.locale).tr(id, &[])
    }
    fn count(&self, id: MessageId, count: usize) -> String {
        I18n::new(self.locale).tr(id, &[("count", UiValue::Unsigned(count as u64))])
    }
    pub(crate) fn set_locale(&mut self, locale: SupportedLocale, cx: &mut Context<Self>) {
        self.locale = locale;
        self.changes
            .update(cx, |changes, cx| changes.set_locale(locale, cx));
        cx.notify();
    }
    pub(crate) fn set_active(&mut self, active: bool, window: &mut Window, cx: &mut Context<Self>) {
        let entering = active && !self.active;
        self.active = active;
        if !active {
            if let Some(pending) = self.pending.as_mut().filter(|p| !p.writing) {
                (pending.cancel)();
                pending.discard = true;
            }
            self.refresh_queued = false;
        }
        if entering {
            self.refresh(window, cx);
        }
    }
    pub(crate) fn set_visible(
        &mut self,
        visible: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let entering = visible && !self.visible;
        self.visible = visible;
        if entering && self.active {
            self.refresh(window, cx);
        }
    }
    pub(crate) fn is_writing(&self) -> bool {
        self.pending.as_ref().is_some_and(|pending| pending.writing)
    }
    pub(crate) fn retire(&mut self) {
        self.active = false;
        self.generation += 1;
        self.pending.take();
        self.refresh_queued = false;
    }
    pub(crate) fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.active {
            return;
        }
        if !self.visible || self.pending.is_some() {
            self.refresh_queued = true;
            return;
        }
        self.refresh_queued = false;
        self.dispatch(None, window, cx);
    }
    pub(super) fn refresh_explicit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.active {
            return;
        }
        if self.pending.is_some() {
            self.refresh_queued = true;
        } else {
            self.dispatch(None, window, cx);
        }
    }
    fn dispatch(
        &mut self,
        mutation: Option<GitMutation>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.active || self.pending.is_some() {
            return;
        }
        self.generation += 1;
        let generation = self.generation;
        let writing = mutation.is_some();
        let job = self.service.prepare(mutation);
        let cancel = job.cancellation();
        let work = cx.background_executor().spawn(job.into_future());
        self.notice = None;
        let task = cx.spawn_in(window, async move |pane, cx| {
            let completion = work.await;
            let _ = pane.update_in(cx, |pane, window, cx| {
                if generation != pane.generation {
                    return;
                }
                let discard = pane.pending.take().is_some_and(|pending| pending.discard);
                if !discard {
                    pane.apply(completion, window, cx);
                }
                if std::mem::take(&mut pane.refresh_queued) {
                    pane.refresh(window, cx);
                }
            });
        });
        self.pending = Some(Pending {
            cancel,
            writing,
            discard: false,
            _task: task,
        });
        self.sync_changes(cx);
        cx.notify();
    }
    fn apply(&mut self, completion: GitCompletion, _window: &mut Window, cx: &mut Context<Self>) {
        if completion
            .mutation
            .as_ref()
            .and_then(|outcome| outcome.as_ref().ok())
            .is_some_and(|receipt| {
                receipt.workspace != self.workspace
                    || receipt.repository.workspace_root != self.root
                    || self.observation.as_ref().is_some_and(|old| {
                        old.service != receipt.service || old.repository != receipt.repository
                    })
            })
        {
            self.error = Some(BackendError::new(
                ErrorCode::WrongBackend,
                "Git write receipt belongs to another owner",
            ));
            self.sync_changes(cx);
            cx.notify();
            return;
        }
        self.notice = match completion.mutation.as_ref() {
            Some(Err(_)) => Some(MessageId::GitMutationUncertain),
            Some(Ok(_)) if completion.observation.is_err() => {
                Some(MessageId::GitWriteRefreshFailed)
            }
            _ => None,
        };
        let mutation_error = completion.mutation.and_then(Result::err);
        match completion.observation {
            Ok(observation)
                if observation.repository.workspace_root == self.root
                    && observation.workspace == self.workspace =>
            {
                let valid = self.observation.as_ref().is_none_or(|old| {
                    old.workspace == observation.workspace
                        && old.service == observation.service
                        && old.repository == observation.repository
                        && old.revision < observation.revision
                });
                if !valid {
                    self.error = Some(BackendError::new(
                        ErrorCode::StaleGeneration,
                        "Git owner changed; reopen workspace",
                    ));
                } else {
                    let decorations = model::decorations(&observation);
                    self.navigator
                        .update(cx, |navigator, cx| navigator.set_git(decorations, cx));
                    self.observation = Some(Arc::new(observation));
                    self.error = mutation_error;
                    self.unavailable = false;
                }
            }
            Ok(_) => {
                self.error = Some(BackendError::new(
                    ErrorCode::WrongBackend,
                    "Git root does not match file owner",
                ))
            }
            Err(error) => {
                self.unavailable = error.code == ErrorCode::NotFound && self.observation.is_none();
                self.error = Some(error);
            }
        }
        self.sync_changes(cx);
        cx.notify();
    }
    fn sync_changes(&self, cx: &mut Context<Self>) {
        let rows = self
            .observation
            .as_ref()
            .map(|o| model::rows(o))
            .unwrap_or_default();
        let busy = self.pending.is_some() || self.error.is_some() || !self.active;
        let empty = if self.unavailable {
            MessageId::GitNotRepository
        } else if self.pending.is_some() {
            MessageId::GitLoading
        } else if self.error.is_some() {
            MessageId::GitStale
        } else {
            MessageId::GitClean
        };
        let locale = self.locale;
        self.changes.update(cx, |changes, cx| {
            changes.sync(rows, busy, empty, locale, cx);
        });
    }
    fn open_row(&mut self, row: &ChangeRow, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(file) = &row.file {
            (self.open)(file.clone(), window, cx);
        }
    }
    fn mutate_row(&mut self, row: &ChangeRow, window: &mut Window, cx: &mut Context<Self>) {
        if !self.active || self.pending.is_some() || self.error.is_some() || !row.mutable {
            return;
        }
        let current = self
            .observation
            .as_ref()
            .map(|o| model::rows(o))
            .unwrap_or_default();
        if !current.iter().any(|entry| {
            entry.id == row.id
                && entry.path == row.path
                && entry.change == row.change
                && entry.mutable
        }) {
            return;
        }
        if row
            .disk_file
            .as_ref()
            .is_some_and(|file| (self.dirty)(file, cx))
        {
            self.notice = Some(MessageId::GitDraftBlocked);
            cx.notify();
            return;
        }
        self.dispatch(
            Some(if row.staged {
                GitMutation::Unstage {
                    paths: vec![row.path.clone()],
                }
            } else {
                GitMutation::Stage {
                    paths: vec![row.path.clone()],
                }
            }),
            window,
            cx,
        );
    }
}
impl Render for GitPane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use gpui_kit::component::{Disableable as _, IconName};
        use octarium_component::controls::{action, icon_action, segmented_choice};
        let tokens = MaterialTokens::current(cx);
        let count = self
            .observation
            .as_ref()
            .map_or(0, |o| o.value.status.paths.len());
        let staged = self.observation.as_ref().map_or(0, |o| {
            o.value
                .status
                .paths
                .iter()
                .filter(|p| p.index != octarium_api::git::GitChange::Unchanged)
                .count()
        });
        let message = if let Some(notice) = self.notice {
            Some(self.text(notice))
        } else if self.pending.is_some() {
            Some(self.text(if self.observation.is_none() {
                MessageId::GitLoading
            } else {
                MessageId::GitWorking
            }))
        } else if self.unavailable {
            Some(self.text(MessageId::GitNotRepository))
        } else {
            self.error
                .as_ref()
                .map(|error| format!("{} {}", self.text(MessageId::GitStale), error.detail))
        };
        let subtree = self
            .observation
            .as_ref()
            .is_some_and(|o| o.repository.workspace_root != o.repository.worktree_root);
        div()
            .id("files-git-pane")
            .test_support()
            .v_flex()
            .size_full()
            .min_h_0()
            .min_w_0()
            .bg(tokens.surface_container_high)
            .child(
                div()
                    .id("git-toolbar")
                    .test_support()
                    .h_flex()
                    .min_w_0()
                    .px_3()
                    .py_2()
                    .gap_2()
                    .flex_shrink_0()
                    .child(
                        div()
                            .h_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_0p5()
                            .p_0p5()
                            .rounded(octarium_ui_theme::shape::SEGMENTED_CONTAINER)
                            .bg(tokens.surface_container)
                            .child(
                                segmented_choice(
                                    "git-status",
                                    self.page == GitPage::Status,
                                    &tokens,
                                    cx,
                                )
                                .label(self.count(MessageId::GitChanges, count))
                                .on_click(cx.listener(
                                    |pane, _, _, cx| {
                                        pane.page = GitPage::Status;
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                segmented_choice("git-log", self.page == GitPage::Log, &tokens, cx)
                                    .label(self.text(MessageId::GitLog))
                                    .on_click(cx.listener(|pane, _, _, cx| {
                                        pane.page = GitPage::Log;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                segmented_choice(
                                    "git-branches",
                                    self.page == GitPage::Branches,
                                    &tokens,
                                    cx,
                                )
                                .label(self.text(MessageId::GitBranches))
                                .on_click(cx.listener(
                                    |pane, _, _, cx| {
                                        pane.page = GitPage::Branches;
                                        cx.notify();
                                    },
                                )),
                            ),
                    )
                    .child(
                        icon_action(
                            "git-refresh",
                            IconName::RefreshCw,
                            self.text(MessageId::GitRefresh),
                        )
                        .flex_shrink_0()
                        .disabled(self.pending.is_some())
                        .on_click(cx.listener(|pane, _, window, cx| pane.refresh(window, cx))),
                    ),
            )
            .when_some(self.observation.as_ref(), |body, observation| {
                let head = &observation.value.status.head;
                let branch = head
                    .branch
                    .clone()
                    .unwrap_or_else(|| self.text(MessageId::GitDetached));
                let tracking = match (&head.upstream, head.ahead, head.behind) {
                    (Some(upstream), Some(ahead), Some(behind)) => {
                        format!(" · {upstream} ↑{ahead} ↓{behind}")
                    }
                    (Some(upstream), _, _) => format!(" · {upstream}"),
                    _ => String::new(),
                };
                let primary = octarium_ui_theme::typography::INTERFACE_PRIMARY;
                let secondary = octarium_ui_theme::typography::INTERFACE_SECONDARY;
                body.child(
                    div()
                        .id("git-head")
                        .test_support()
                        .v_flex()
                        .min_w_0()
                        .px_3()
                        .pb_2()
                        .gap_1()
                        .child(
                            div()
                                .h_flex()
                                .gap_2()
                                .min_w_0()
                                .child(
                                    gpui_kit::component::Icon::new(
                                        gpui_kit::assets::IconName::GitBranch,
                                    )
                                    .size(octarium_ui_theme::typography::INTERFACE_ICON)
                                    .text_color(tokens.on_surface_variant),
                                )
                                .child(
                                    div()
                                        .id("git-head-branch")
                                        .test_support()
                                        .aria_label(branch.clone())
                                        .tooltip({
                                            let name = branch.clone();
                                            move |window, cx| {
                                                octarium_component::overlay::tooltip(name.clone())
                                                    .build(window, cx)
                                            }
                                        })
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(primary.size)
                                        .line_height(primary.line_height)
                                        .font_medium()
                                        .text_color(tokens.on_surface)
                                        .child(branch),
                                )
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .text_size(secondary.size)
                                        .line_height(secondary.line_height)
                                        .font_family(octarium_ui_theme::fonts::family(
                                            octarium_ui_theme::fonts::FontTarget::File,
                                            cx,
                                        ))
                                        .text_color(tokens.on_surface_variant)
                                        .child(
                                            head.oid
                                                .as_ref()
                                                .map(|oid| oid.chars().take(8).collect::<String>())
                                                .unwrap_or_else(|| self.text(MessageId::GitUnborn)),
                                        ),
                                ),
                        )
                        .when(!tracking.is_empty(), |body| {
                            body.child(
                                div()
                                    .pl_6()
                                    .text_size(secondary.size)
                                    .line_height(secondary.line_height)
                                    .text_color(tokens.on_surface_variant)
                                    .truncate()
                                    .child(tracking.trim_start_matches(" · ").to_owned()),
                            )
                        }),
                )
            })
            .when_some(message, |body, message| {
                body.child(
                    div()
                        .id("git-status-message")
                        .test_support()
                        .role(gpui_kit::Role::Status)
                        .px_3()
                        .pb_2()
                        .text_sm()
                        .text_color(tokens.on_surface_variant)
                        .child(message),
                )
            })
            .when(
                self.page == GitPage::Status && self.observation.is_some(),
                |body| {
                    body.child(
                        div()
                            .px_3()
                            .pb_2()
                            .text_xs()
                            .text_color(tokens.on_surface_variant)
                            .child(self.text(MessageId::GitDiskOnly)),
                    )
                },
            )
            .when(subtree, |body| {
                body.child(
                    div()
                        .px_3()
                        .pb_2()
                        .text_xs()
                        .text_color(tokens.on_surface_variant)
                        .child(self.text(MessageId::GitSubtreeScope)),
                )
            })
            .child(div().flex_1().min_h_0().min_w_0().child(match self.page {
                GitPage::Status => self.changes.clone().into_any_element(),
                GitPage::Log => self.render_log(cx),
                GitPage::Branches => self.render_branches(cx),
            }))
            .child(
                div()
                    .id("git-commit-footer")
                    .test_support()
                    .h_flex()
                    .flex_shrink_0()
                    .px_3()
                    .py_2()
                    .gap_2()
                    .border_t_1()
                    .border_color(tokens.outline_variant)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .text_color(tokens.on_surface_variant)
                            .child(self.count(MessageId::GitStaged, staged)),
                    )
                    .child(
                        action("git-commit")
                            .outline()
                            .label(self.text(MessageId::GitCommit))
                            .disabled(true)
                            .tooltip(self.text(MessageId::GitCommitUnavailable))
                            .accessibility_label(self.text(MessageId::GitCommitUnavailable)),
                    ),
            )
    }
}
