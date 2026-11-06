//! Independent, captured-commit window. Its lifetime never stops a session,
//! changes a workspace selection or writes editor/disk state.
mod alignment;
mod sides;
#[cfg(test)]
mod tests;
mod tree;
use std::{cell::RefCell, collections::HashMap, rc::Rc, sync::Arc};

use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Task, TestSupportExt as _, WeakEntity, Window,
    WindowOptions,
    component::{
        ActiveTheme as _, Icon, IconName, StyledExt as _,
        list::ListItem,
        scroll::ScrollableElement as _,
        tree::{Tree, TreeState},
    },
    div,
    prelude::FluentBuilder as _,
    rems,
};
use octarium_api::{BackendError, ErrorCode, git::*};
use octarium_component::{clipboard::CopyButton, controls::quiet_action};
use octarium_domain::settings::locale::SupportedLocale;
use octarium_i18n::{I18n, message::MessageId};
use octarium_ui_framework::{CloseResolution, WindowHost, WindowSpec};
use octarium_ui_theme::{
    MaterialTokens,
    fonts::{self, FontTarget},
    typography,
};

use super::{GitCancel, GitPane, GitService};

pub(super) type NativeWindows = Rc<RefCell<Vec<(String, WeakEntity<CommitDiffWindow>)>>>;
fn open_native(
    windows: &NativeWindows,
    service: Arc<dyn GitService>,
    target: GitCommitTarget,
    locale: SupportedLocale,
    cx: &mut App,
) -> Result<(), String> {
    windows
        .borrow_mut()
        .retain(|(_, view)| view.upgrade().is_some_and(|view| !view.read(cx).closed));
    if let Some(view) = windows
        .borrow()
        .iter()
        .find(|(oid, _)| oid == &target.commit.oid)
        .and_then(|(_, view)| view.upgrade())
    {
        let host = view
            .read(cx)
            .host
            .clone()
            .ok_or("standalone window host unavailable")?;
        let _ = host
            .window()
            .update(cx, |_, window, _| window.activate_window());
        return Ok(());
    }
    if windows.borrow().len() >= 4 {
        return Err(I18n::new(locale).tr(MessageId::GitCommitWindowLimit, &[]));
    }
    let oid = target.commit.oid.clone();
    let (_, view) = CommitDiffWindow::open(service, target, locale, cx)?;
    windows.borrow_mut().push((oid, view.downgrade()));
    Ok(())
}

enum ReadOutcome {
    Files(Result<GitObservation<GitCommitChanges>, BackendError>),
    Patch(
        Box<GitCommitFile>,
        Result<GitObservation<GitCommitDiff>, BackendError>,
        Option<Result<Box<alignment::Aligned>, String>>,
    ),
}
struct Pending {
    cancel: GitCancel,
    _task: Task<()>,
}
impl Drop for Pending {
    fn drop(&mut self) {
        (self.cancel)();
    }
}

pub(super) struct CommitDiffWindow {
    host: Option<WindowHost>,
    pub(super) native_windows: NativeWindows,
    service: Arc<dyn GitService>,
    target: GitCommitTarget,
    locale: SupportedLocale,
    tree: Entity<TreeState>,
    files: Arc<Vec<GitCommitFile>>,
    lookup: Rc<HashMap<SharedString, usize>>,
    selected: Option<GitCommitFile>,
    queued: Option<GitCommitFile>,
    pending: Option<Pending>,
    generation: u64,
    closed: bool,
    error: Option<String>,
    document: Option<octarium_ui_text::TextDocument>,
    aligned: Option<alignment::Aligned>,
    syntax: Option<sides::SideSyntax>,
    unified: bool,
    diff_scroll: gpui_kit::UniformListScrollHandle,
    horizontal_offset: f32,
    side_width: Rc<std::cell::Cell<f32>>,
    message: Option<String>,
    focus: FocusHandle,
}
impl Focusable for CommitDiffWindow {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
impl GitPane {
    pub(super) fn open_commit_diff(
        &self,
        commit: GitCommit,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<(), String> {
        if let Some(open) = &self.dock_open {
            let observation = self
                .observation
                .as_ref()
                .ok_or("Git observation unavailable")?;
            if !observation.value.log.contains(&commit) {
                return Err("Commit is not in this history observation".into());
            }
            open(
                super::host::CommitOpenRequest {
                    target: GitCommitTarget {
                        service: observation.service.clone(),
                        workspace: observation.workspace.clone(),
                        repository: observation.repository.clone(),
                        commit,
                    },
                    service: self.service.clone(),
                    locale: self.locale,
                    owner: Rc::new(()),
                    windows: self.diff_windows.clone(),
                },
                window,
                cx,
            );
            return Ok(());
        }
        self.open_commit_window(commit, cx)
    }
    fn open_commit_window(&self, commit: GitCommit, cx: &mut App) -> Result<(), String> {
        let observation = self
            .observation
            .as_ref()
            .ok_or("Git observation unavailable")?;
        if !observation.value.log.iter().any(|entry| entry == &commit) {
            return Err("Commit is no longer in this history observation".into());
        }
        let target = GitCommitTarget {
            service: observation.service.clone(),
            workspace: observation.workspace.clone(),
            repository: observation.repository.clone(),
            commit,
        };
        open_native(
            &self.diff_windows,
            self.service.clone(),
            target,
            self.locale,
            cx,
        )
    }
}
impl CommitDiffWindow {
    #[cfg(test)]
    pub(super) fn test_window(&self) -> gpui_kit::AnyWindowHandle {
        self.host.as_ref().expect("standalone test window").window()
    }
    #[cfg(test)]
    pub(super) fn test_ready(&self) -> bool {
        self.document.is_some()
    }
    fn text(&self, id: MessageId) -> String {
        I18n::new(self.locale).tr(id, &[])
    }
    pub(super) fn open(
        service: Arc<dyn GitService>,
        target: GitCommitTarget,
        locale: SupportedLocale,
        cx: &mut App,
    ) -> Result<(WindowHost, Entity<Self>), String> {
        let owner: Rc<RefCell<Option<WeakEntity<Self>>>> = Rc::default();
        let close = owner.clone();
        let options = WindowOptions {
            window_bounds: Some(gpui_kit::WindowBounds::Windowed(
                gpui_kit::Bounds::centered(
                    None,
                    gpui_kit::size(gpui_kit::px(1100.), gpui_kit::px(760.)),
                    cx,
                ),
            )),
            window_min_size: Some(gpui_kit::size(gpui_kit::px(720.), gpui_kit::px(480.))),
            titlebar: Some(gpui_kit::TitlebarOptions {
                title: Some(
                    format!(
                        "{} · {}",
                        I18n::new(locale).tr(MessageId::GitViewCommit, &[]),
                        target.commit.oid.chars().take(8).collect::<String>()
                    )
                    .into(),
                ),
                ..Default::default()
            }),
            ..Default::default()
        };
        WindowHost::open(
            WindowSpec::new(options),
            Rc::new(move |request, window, cx| {
                if let Some(owner) = close.borrow().clone() {
                    window.defer(cx, move |window, cx| {
                        let _ = owner.update(cx, |view, cx| {
                            view.retire();
                            view.host.as_ref().expect("standalone host").resolve_close(
                                &request,
                                CloseResolution::Accepted,
                                window,
                                cx,
                            );
                        });
                    });
                }
            }),
            cx,
            move |host, window, cx| {
                let tree = cx.new(|cx| TreeState::new(cx));
                let view = cx.new(|cx| Self {
                    host: Some(host.clone()),
                    native_windows: Default::default(),
                    service,
                    target,
                    locale,
                    tree,
                    files: Arc::new(Vec::new()),
                    lookup: Rc::new(HashMap::new()),
                    selected: None,
                    queued: None,
                    pending: None,
                    generation: 0,
                    closed: false,
                    error: None,
                    document: None,
                    aligned: None,
                    syntax: None,
                    unified: false,
                    diff_scroll: Default::default(),
                    horizontal_offset: 0.,
                    side_width: Default::default(),
                    message: None,
                    focus: cx.focus_handle(),
                });
                *owner.borrow_mut() = Some(view.downgrade());
                view.update(cx, |view, cx| view.load_files(window, cx));
                view
            },
        )
        .map_err(|error| error.to_string())
    }
    pub(crate) fn new_docked(
        service: Arc<dyn GitService>,
        target: GitCommitTarget,
        locale: SupportedLocale,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            host: None,
            native_windows: Default::default(),
            service,
            target,
            locale,
            tree: cx.new(|cx| TreeState::new(cx)),
            files: Arc::new(Vec::new()),
            lookup: Rc::new(HashMap::new()),
            selected: None,
            queued: None,
            pending: None,
            generation: 0,
            closed: false,
            error: None,
            document: None,
            aligned: None,
            syntax: None,
            unified: false,
            diff_scroll: Default::default(),
            horizontal_offset: 0.,
            side_width: Default::default(),
            message: None,
            focus: cx.focus_handle(),
        }
    }
    pub(crate) fn initialize(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.load_files(window, cx);
    }
    pub(crate) fn retire(&mut self) {
        self.closed = true;
        self.generation += 1;
        self.pending.take();
        self.queued = None;
        self.syntax = None;
    }
    fn load_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.closed || self.pending.is_some() {
            return;
        }
        let job = match self.service.prepare_commit_files(self.target.clone()) {
            Ok(job) => job,
            Err(error) => {
                self.error = Some(error.to_string());
                cx.notify();
                return;
            }
        };
        let cancel = job.cancellation();
        let work = cx.background_executor().spawn(job.into_future());
        self.start(
            cancel,
            async move { ReadOutcome::Files(work.await) },
            window,
            cx,
        );
    }
    fn select(&mut self, file: GitCommitFile, window: &mut Window, cx: &mut Context<Self>) {
        if self.closed || !self.files.contains(&file) {
            return;
        }
        if let Some(index) = self.files.iter().position(|entry| entry == &file) {
            let id = tree::file_id(index, &file);
            self.tree.update(cx, |tree, cx| {
                let ix = tree.index_of(&id);
                tree.set_selected_index(ix, cx);
            });
        }
        self.selected = Some(file.clone());
        self.document = None;
        self.aligned = None;
        self.syntax = None;
        self.horizontal_offset = 0.;
        self.message = None;
        self.error = None;
        if let Some(pending) = &self.pending {
            (pending.cancel)();
            self.queued = Some(file);
            cx.notify();
            return;
        }
        let job = match self
            .service
            .prepare_commit_diff(self.target.clone(), file.clone())
        {
            Ok(job) => job,
            Err(error) => {
                self.error = Some(error.to_string());
                cx.notify();
                return;
            }
        };
        let cancel = job.cancellation();
        let text_system = cx.text_system().clone();
        let font = fonts::family(FontTarget::File, cx);
        let rem = window.rem_size();
        let work = cx.background_executor().spawn(async move {
            let mut result = job.into_future().await;
            let aligned = match &mut result {
                Ok(GitObservation {
                    value:
                        GitCommitDiff {
                            content:
                                GitDiffContent::Sides {
                                    before,
                                    after,
                                    patch,
                                },
                            ..
                        },
                    ..
                }) => Some(
                    alignment::align(std::mem::take(before), std::mem::take(after), patch).map(
                        |mut aligned| {
                            aligned.measure(text_system, font, rem);
                            Box::new(aligned)
                        },
                    ),
                ),
                _ => None,
            };
            (result, aligned)
        });
        self.start(
            cancel,
            async move {
                let (result, aligned) = work.await;
                ReadOutcome::Patch(Box::new(file), result, aligned)
            },
            window,
            cx,
        );
    }
    fn start(
        &mut self,
        cancel: GitCancel,
        work: impl std::future::Future<Output = ReadOutcome> + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.generation += 1;
        let generation = self.generation;
        let task = cx.spawn_in(window, async move |view, cx| {
            let result = work.await;
            let _ = view.update_in(cx, |view, window, cx| {
                if view.closed || generation != view.generation {
                    return;
                }
                view.pending.take();
                if let Some(next) = view.queued.take() {
                    view.select(next, window, cx);
                    return;
                }
                view.apply(result, window, cx);
            });
        });
        self.pending = Some(Pending {
            cancel,
            _task: task,
        });
        cx.notify();
    }
    fn matches<T>(&self, result: &GitObservation<T>) -> bool {
        result.service == self.target.service
            && result.workspace == self.target.workspace
            && result.repository == self.target.repository
    }
    fn apply(&mut self, result: ReadOutcome, window: &mut Window, cx: &mut Context<Self>) {
        match result {
            ReadOutcome::Files(Ok(result))
                if self.matches(&result)
                    && result.value.commit == self.target.commit
                    && result.value.base == self.target.commit.parents.first().cloned() =>
            {
                self.lookup = Rc::new(
                    result
                        .value
                        .files
                        .iter()
                        .enumerate()
                        .map(|(ix, file)| (tree::file_id(ix, file), ix))
                        .collect(),
                );
                self.tree.update(cx, |tree, cx| {
                    tree.set_items(tree::items(&result.value.files), cx)
                });
                self.files = Arc::new(result.value.files);
                if let Some(first) = self.files.first().cloned() {
                    self.select(first, window, cx);
                } else {
                    self.message = Some(self.text(MessageId::GitNoCommitChanges));
                }
            }
            ReadOutcome::Patch(file, Ok(result), aligned)
                if self.matches(&result)
                    && result.value.oid == self.target.commit.oid
                    && result.value.base == self.target.commit.parents.first().cloned()
                    && result.value.file == *file
                    && self.selected.as_ref() == Some(file.as_ref()) =>
            {
                match result.value.content {
                    GitDiffContent::Sides { patch, .. } => {
                        match aligned.unwrap_or_else(|| Err("Missing aligned source result".into()))
                        {
                            Ok(aligned) => {
                                self.syntax = Some(sides::SideSyntax::new(&file, cx));
                                self.aligned = Some(*aligned);
                            }
                            Err(error) => self.error = Some(error),
                        }
                        self.document = Some(octarium_ui_text::TextDocument::new(
                            format!(
                                "commit-diff-{}-{:?}",
                                self.target.commit.oid,
                                file.path.as_bytes()
                            ),
                            patch.into(),
                        ));
                    }
                    GitDiffContent::Text(source) => {
                        self.document = Some(octarium_ui_text::TextDocument::new(
                            format!(
                                "commit-diff-{}-{:?}",
                                self.target.commit.oid,
                                file.path.as_bytes()
                            ),
                            source.into(),
                        ))
                    }
                    GitDiffContent::Binary { .. } => {
                        self.message = Some(self.text(MessageId::GitDiffBinary))
                    }
                    GitDiffContent::TooLarge { .. } => {
                        self.message = Some(self.text(MessageId::GitDiffTooLarge))
                    }
                    GitDiffContent::UnsupportedEncoding => {
                        self.message = Some(self.text(MessageId::GitDiffEncoding))
                    }
                    GitDiffContent::Submodule => {
                        self.message = Some(self.text(MessageId::GitDiffSubmodule))
                    }
                    GitDiffContent::MetadataOnly => {
                        self.message = Some(self.text(MessageId::GitDiffMetadata))
                    }
                }
            }
            ReadOutcome::Files(Err(error)) | ReadOutcome::Patch(_, Err(error), _) => {
                self.error = Some(error.to_string())
            }
            _ => {
                self.error = Some(
                    BackendError::new(
                        ErrorCode::StaleRevision,
                        "diff result belongs to another commit/file/window",
                    )
                    .to_string(),
                )
            }
        }
        cx.notify();
    }
}
impl Render for CommitDiffWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let (Some(syntax), Some(aligned)) = (&mut self.syntax, &self.aligned) {
            syntax.refresh(aligned, cx.theme().mode.is_dark(), cx);
        }
        let tokens = MaterialTokens::current(cx);
        let primary = typography::INTERFACE_PRIMARY;
        let secondary = typography::INTERFACE_SECONDARY;
        let weak = cx.weak_entity();
        let files = self.files.clone();
        let lookup = self.lookup.clone();
        let locale = self.locale;
        let tree = Tree::new(&self.tree, move |_, entry, selected, window, cx| {
            let id = entry.item().id.clone();
            let label = entry.item().label.clone();
            let file = lookup.get(&id).map(|ix| files[*ix].clone());
            let folder = file.is_none();
            let owner = weak.clone();
            let accessible = file
                .as_ref()
                .map(|file| {
                    format!(
                        "{} — {}",
                        String::from_utf8_lossy(file.path.as_bytes()),
                        I18n::new(locale).tr(super::model::description(file.change), &[])
                    )
                })
                .unwrap_or_else(|| label.to_string());
            let mut row = ListItem::new(id.clone())
                .selected(selected)
                .h(typography::INTERFACE_CONTROL_HEIGHT)
                .px_2()
                .py_0()
                .min_w_0()
                .accessibility_label(accessible.clone())
                .tooltip(move |window, cx| {
                    octarium_component::overlay::tooltip(accessible.clone()).build(window, cx)
                })
                .child(
                    div()
                        .h_flex()
                        .w_full()
                        .gap_1()
                        .min_w_0()
                        .child(
                            div()
                                .h_flex()
                                .min_w_0()
                                .flex_shrink_1()
                                // Unlike drawer headings, every depth here is
                                // a real ancestor. Use the same half-rem step.
                                .child(div().w(rems(entry.depth() as f32 * 0.5)).flex_shrink_1())
                                .child(div().w_3().h_4().flex_shrink_0().children(folder.then(
                                    || {
                                        Icon::new(if entry.is_expanded() {
                                            IconName::ChevronDown
                                        } else {
                                            IconName::ChevronRight
                                        })
                                        .size(typography::INTERFACE_ICON)
                                        .text_color(tokens.on_surface_variant)
                                    },
                                ))),
                        )
                        .child(
                            div()
                                .id(format!("commit-tree-icon-{id}"))
                                .test_support()
                                .size(typography::INTERFACE_ICON)
                                .flex_shrink_0()
                                .children(crate::navigator::tree_icon_element(
                                    &label,
                                    folder,
                                    entry.is_expanded(),
                                    window,
                                    cx,
                                )),
                        )
                        .child(
                            div()
                                .id(format!("commit-tree-name-{id}"))
                                .test_support()
                                .flex_1()
                                .min_w(rems(1.5))
                                .truncate()
                                .text_size(typography::FILE_TREE_LABEL.size)
                                .line_height(typography::FILE_TREE_LABEL.line_height)
                                .when_some(
                                    file.as_ref()
                                        .and_then(|f| super::model::tone(f.change, false)),
                                    |name, tone| name.text_color(tone.color(&tokens)),
                                )
                                .child(label),
                        )
                        .when_some(file.as_ref(), |row, file| {
                            row.child(
                                div()
                                    .id(format!("commit-tree-status-{id}"))
                                    .test_support()
                                    .w_3()
                                    .flex_shrink_0()
                                    .text_center()
                                    .text_size(typography::INTERFACE_SECONDARY.size)
                                    .line_height(typography::INTERFACE_SECONDARY.line_height)
                                    .when_some(
                                        super::model::tone(file.change, false),
                                        |badge, tone| badge.text_color(tone.color(&tokens)),
                                    )
                                    .child(super::model::symbol(file.change)),
                            )
                        }),
                );
            if let Some(file) = file {
                row = row.on_click(move |_, window, cx| {
                    let _ = owner.update(cx, |view, cx| view.select(file.clone(), window, cx));
                });
            }
            row
        });
        let comparison = if self.target.commit.parents.len() > 1 {
            self.text(MessageId::GitFirstParentDiff)
        } else if self.target.commit.parents.is_empty() {
            self.text(MessageId::GitRootDiff)
        } else {
            self.text(MessageId::GitParentDiff)
        };
        div()
            .id("commit-diff-window")
            .test_support()
            .v_flex()
            .size_full()
            .min_w_0()
            .min_h_0()
            .track_focus(&self.focus)
            .bg(tokens.surface)
            .text_color(tokens.on_surface)
            .child(
                div()
                    .h_flex()
                    .gap_3()
                    .px_3()
                    .py_2()
                    .flex_shrink_0()
                    .border_b_1()
                    .border_color(tokens.outline_variant)
                    .child(
                        div()
                            .v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(primary.size)
                                    .line_height(primary.line_height)
                                    .font_medium()
                                    .truncate()
                                    .child(self.target.commit.subject.clone()),
                            )
                            .child(
                                div()
                                    .text_size(secondary.size)
                                    .line_height(secondary.line_height)
                                    .text_color(tokens.on_surface_variant)
                                    .child(format!(
                                        "{} · {comparison}",
                                        self.target.commit.oid.chars().take(8).collect::<String>()
                                    )),
                            ),
                    )
                    .child(
                        quiet_action("commit-diff-retry")
                            .label(self.text(MessageId::GitDiffRetry))
                            .on_click(cx.listener(|view, _, window, cx| {
                                if view.pending.is_none() {
                                    view.error = None;
                                    if let Some(file) = view.selected.clone() {
                                        view.select(file, window, cx);
                                    } else {
                                        view.load_files(window, cx);
                                    }
                                }
                            })),
                    )
                    .child(
                        quiet_action("commit-diff-mode")
                            .label(self.text(if self.unified {
                                MessageId::GitSideBySide
                            } else {
                                MessageId::GitUnified
                            }))
                            .on_click(cx.listener(|view, _, _, cx| {
                                view.unified = !view.unified;
                                cx.notify();
                            })),
                    )
                    .when(self.host.is_none(), |header| {
                        header.child(
                            quiet_action("commit-diff-external")
                                .label(self.text(MessageId::GitOpenWindow))
                                .on_click(cx.listener(|view, _, _, cx| {
                                    if let Err(error) = open_native(
                                        &view.native_windows,
                                        view.service.clone(),
                                        view.target.clone(),
                                        view.locale,
                                        cx,
                                    ) {
                                        view.error = Some(error);
                                        cx.notify();
                                    }
                                })),
                        )
                    })
                    .when(self.host.is_some(), |header| {
                        header.child(
                            quiet_action("commit-diff-close")
                                .label(self.text(MessageId::SubagentsClose))
                                .on_click(cx.listener(|view, _, window, cx| {
                                    if let Some(host) = &view.host {
                                        host.request_close(window, cx);
                                    }
                                })),
                        )
                    }),
            )
            .child(
                div()
                    .h_flex()
                    .items_stretch()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .child(
                        div()
                            .w(rems(20.))
                            .min_w(rems(12.))
                            .max_w(gpui_kit::relative(0.4))
                            .h_full()
                            .min_h_0()
                            .border_r_1()
                            .border_color(tokens.outline_variant)
                            .bg(tokens.surface_container_low)
                            .capture_action(cx.listener(
                                |view, _: &gpui_kit::base::actions::Confirm, window, cx| {
                                    let file = view
                                        .tree
                                        .read(cx)
                                        .selected_item()
                                        .and_then(|item| view.lookup.get(&item.id))
                                        .map(|ix| view.files[*ix].clone());
                                    if let Some(file) = file {
                                        view.select(file, window, cx);
                                        cx.stop_propagation();
                                    }
                                },
                            ))
                            .child(tree),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .v_flex()
                            .child(
                                div()
                                    .h_flex()
                                    .px_3()
                                    .py_2()
                                    .gap_2()
                                    .flex_shrink_0()
                                    .border_b_1()
                                    .border_color(tokens.outline_variant)
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .text_size(primary.size)
                                            .line_height(primary.line_height)
                                            .truncate()
                                            .child(
                                                self.selected
                                                    .as_ref()
                                                    .map(|f| {
                                                        String::from_utf8_lossy(f.path.as_bytes())
                                                            .into_owned()
                                                    })
                                                    .unwrap_or_default(),
                                            ),
                                    )
                                    .child(CopyButton::new(
                                        "commit-diff-copy",
                                        self.document.as_ref().map(|d| d.source().clone()),
                                        self.text(MessageId::GitCopyDiff),
                                    )),
                            )
                            .when_some(self.selected.as_ref(), |body, file| {
                                body.child(
                                    div()
                                        .px_3()
                                        .py_1()
                                        .text_xs()
                                        .text_color(tokens.on_surface_variant)
                                        .child(format!(
                                            "{} {} → {} {}",
                                            file.old_mode,
                                            file.old_oid.chars().take(8).collect::<String>(),
                                            file.new_mode,
                                            file.new_oid.chars().take(8).collect::<String>()
                                        )),
                                )
                            })
                            .child(
                                div()
                                    .id("commit-diff-body")
                                    .test_support()
                                    .flex_1()
                                    .min_w_0()
                                    .min_h_0()
                                    .child(self.body(window, cx)),
                            ),
                    ),
            )
    }
}
impl CommitDiffWindow {
    fn body(&self, window: &Window, cx: &Context<Self>) -> AnyElement {
        let tokens = MaterialTokens::current(cx);
        if let Some(error) = &self.error {
            return div()
                .p_3()
                .text_sm()
                .text_color(tokens.error)
                .child(error.clone())
                .into_any_element();
        }
        if self.pending.is_some() {
            return div()
                .p_3()
                .text_sm()
                .child(self.text(MessageId::GitDiffLoading))
                .into_any_element();
        }
        if !self.unified
            && let Some(aligned) = &self.aligned
        {
            return self.render_sides(aligned, window, cx);
        }
        if let Some(document) = &self.document {
            use gpui_kit::component::ActiveTheme as _;
            return div()
                .id("commit-diff-scroll")
                .size_full()
                .font_family(fonts::family(FontTarget::File, cx))
                .text_size(typography::BODY_SMALL.size)
                .line_height(typography::BODY_SMALL.line_height)
                .child(
                    div()
                        .id("commit-diff-content")
                        .test_support()
                        .p_3()
                        .min_w_0()
                        .child(document.render_code(Some("diff"), cx.theme().mode.is_dark())),
                )
                .overflow_y_scrollbar()
                .into_any_element();
        }
        div()
            .p_3()
            .text_sm()
            .text_color(tokens.on_surface_variant)
            .child(
                self.message
                    .clone()
                    .unwrap_or_else(|| self.text(MessageId::GitSelectCommitFile)),
            )
            .into_any_element()
    }
}
