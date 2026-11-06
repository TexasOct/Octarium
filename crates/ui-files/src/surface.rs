//! Opaque retained Files owner. Physical panel placement belongs to the host.
use std::{collections::BTreeMap, rc::Rc, sync::Arc};

use gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, Render, Subscription, Task, Window,
};
use octarium_domain::workspace::{IdentityError, WorkspaceFileId, WorkspaceId};

use crate::{
    FilesNavigator, WorkspaceService,
    client::{CloseState, DraftPersisted, EditorStatus, FileIntent, FilePolicyFactory},
    editor::{
        RetainedEditor,
        batch::{DraftBatch, DraftBatchJob},
    },
};

#[derive(Clone)]
pub struct FilesSurface {
    owner: Entity<Owner>,
}
/// Transient host layout metadata; Desktop owns serialized workspace state.
pub struct FilesSeed {
    pub workspace: WorkspaceId,
    pub files: Vec<FileSeed>,
    pub selected: Option<WorkspaceFileId>,
}
pub struct FileSeed {
    pub file: WorkspaceFileId,
    pub language: Option<String>,
}
#[derive(Clone)]
pub struct FilesLanguageCopy {
    pub label: String,
    pub automatic: String,
    pub plain: String,
}
impl FilesLanguageCopy {
    /// Resolve the editor language selector for one language.
    pub fn localized(locale: octarium_domain::settings::locale::SupportedLocale) -> Self {
        use octarium_i18n::message::MessageId;
        let mut i18n = octarium_i18n::I18n::new(locale);
        Self {
            label: i18n.tr(MessageId::SyntaxLanguage, &[]),
            automatic: i18n.tr(MessageId::SyntaxAutomatic, &[]),
            plain: i18n.tr(MessageId::SyntaxPlainText, &[]),
        }
    }
}

impl Default for FilesLanguageCopy {
    fn default() -> Self {
        Self {
            label: "Language".into(),
            automatic: "Automatic".into(),
            plain: "Plain text".into(),
        }
    }
}
#[derive(Clone, Debug)]
pub struct FilesEvent {
    pub workspace: WorkspaceId,
    pub change: FilesChange,
    pub resource: Option<FilesResourceIdentity>,
    /// An explicit open/focus may select its Dock tab; restoration may not.
    pub explicit: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FilesResourceIdentity(gpui_kit::EntityId);
impl FilesResourceIdentity {
    pub(crate) fn from_editor(editor: &Entity<RetainedEditor>) -> Self {
        Self(editor.entity_id())
    }
}
#[derive(Clone, Debug)]
pub enum FilesChange {
    LanguageChanged {
        file: WorkspaceFileId,
        language: Option<String>,
    },
    Opened(WorkspaceFileId),
    Closed(WorkspaceFileId),
    Selected(Option<WorkspaceFileId>),
    GitCommitOpen(Box<crate::git::host::CommitOpenRequest>),
    Released,
}
pub type FilesEventSink = Rc<dyn Fn(FilesEvent, &mut Window, &mut App)>;
pub struct FilesCapture {
    owner: Entity<Owner>,
    batch: DraftBatch,
}
struct Owner {
    git_owner: Rc<()>,
    workspace: WorkspaceId,
    factory: Arc<dyn FilePolicyFactory>,
    navigator: Entity<FilesNavigator>,
    git: Option<Entity<crate::git::GitPane>>,
    git_context: Option<Entity<crate::git::context::GitContext>>,
    resources: BTreeMap<WorkspaceFileId, Entity<RetainedEditor>>,
    order: Vec<WorkspaceFileId>,
    incarnations: BTreeMap<WorkspaceFileId, u64>,
    next_incarnation: u64,
    syntax: Option<(
        std::path::PathBuf,
        Entity<octarium_ui_syntax::SyntaxResources>,
        octarium_ui_syntax::SyntaxAppearance,
    )>,
    languages: BTreeMap<WorkspaceFileId, String>,
    syntax_subscription: Option<Subscription>,
    syntax_dispatch: Option<Arc<dyn octarium_ui_syntax::SyntaxDispatch>>,
    seed_order: Vec<WorkspaceFileId>,
    seed_selection: Option<WorkspaceFileId>,
    language_copy: FilesLanguageCopy,
    panel_copy: crate::editor::FilesPanelCopy,
    observers: BTreeMap<WorkspaceFileId, Subscription>,
    pending: BTreeMap<WorkspaceFileId, (u64, Task<()>)>,
    cutoffs: BTreeMap<WorkspaceFileId, u64>,
    generation: u64,
    selected: Option<WorkspaceFileId>,
    error: Option<String>,
    open_errors: BTreeMap<WorkspaceFileId, String>,
    closed: bool,
    closing: BTreeMap<WorkspaceFileId, gpui_kit::EntityId>,
    events: Option<(Rc<()>, FilesEventSink)>,
}
impl FilesSurface {
    pub fn new(
        service: WorkspaceService,
        factory: Arc<dyn FilePolicyFactory>,
        root_label: String,
        expanded: Vec<WorkspaceFileId>,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<Self, IdentityError> {
        Self::build(service, factory, root_label, expanded, true, window, cx)
    }
    /// Construct a retained candidate without acquiring native watch authority.
    pub fn new_inactive(
        service: WorkspaceService,
        factory: Arc<dyn FilePolicyFactory>,
        root_label: String,
        expanded: Vec<WorkspaceFileId>,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<Self, IdentityError> {
        Self::build(service, factory, root_label, expanded, false, window, cx)
    }
    fn build(
        service: WorkspaceService,
        factory: Arc<dyn FilePolicyFactory>,
        root_label: String,
        expanded: Vec<WorkspaceFileId>,
        active: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<Self, IdentityError> {
        let workspace = service.workspace_id()?;
        let owner = cx.new(|cx: &mut Context<Owner>| {
            let weak = cx.weak_entity();
            let open = Rc::new(
                move |file: &WorkspaceFileId, window: &mut Window, cx: &mut App| {
                    let _ = weak.update(cx, |owner, cx| owner.open(file.clone(), true, window, cx));
                },
            );
            let navigator = cx.new(|cx| {
                if active {
                    FilesNavigator::new(service, root_label, expanded, open, window, cx)
                } else {
                    FilesNavigator::new_inactive(service, root_label, expanded, open, window, cx)
                }
                .expect("validated workspace")
            });
            Owner {
                git_owner: Rc::new(()),
                workspace,
                factory,
                navigator,
                git: None,
                git_context: None,
                resources: BTreeMap::new(),
                order: Vec::new(),
                incarnations: BTreeMap::new(),
                next_incarnation: 0,
                syntax: None,
                syntax_subscription: None,
                syntax_dispatch: None,
                seed_order: Vec::new(),
                seed_selection: None,
                language_copy: FilesLanguageCopy::default(),
                panel_copy: crate::editor::FilesPanelCopy::default(),
                languages: BTreeMap::new(),
                observers: BTreeMap::new(),
                pending: BTreeMap::new(),
                cutoffs: BTreeMap::new(),
                generation: 0,
                selected: None,
                error: None,
                open_errors: BTreeMap::new(),
                closed: false,
                closing: BTreeMap::new(),
                events: None,
            }
        });
        Ok(Self { owner })
    }
    /// Install one memory-only job producer for this exact workspace. Git is
    /// optional: file browsing never depends on repository availability.
    pub fn attach_git(
        &self,
        workspace: octarium_api::WorkspaceKey,
        service: Arc<dyn crate::git::GitService>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(root) = self.root(cx) else {
            return;
        };
        if self.owner.read(cx).workspace != workspace.workspace {
            return;
        }
        let owner = self.owner.downgrade();
        let dirty_owner = owner.clone();
        let open = Rc::new(
            move |file: WorkspaceFileId, window: &mut Window, cx: &mut App| {
                let _ = owner.update(cx, |owner, cx| owner.open(file, true, window, cx));
            },
        );
        let dirty = Rc::new(move |file: &WorkspaceFileId, cx: &App| {
            // Git paths can be symlink aliases for an already-open canonical
            // editor. Until resolution proves correspondence, conservatively
            // refuse a write while any workspace editor has unsaved work.
            let _ = file;
            dirty_owner.upgrade().is_none_or(|owner| {
                owner
                    .read(cx)
                    .resources
                    .values()
                    .any(|editor| editor.read(cx).status().status.is_dirty())
            })
        });
        self.owner.update(cx, |owner, cx| {
            if owner.git.is_some() {
                return;
            }
            let navigator = owner.navigator.clone();
            let pane = cx.new(|cx| {
                crate::git::GitPane::new(
                    service,
                    navigator,
                    crate::git::GitScope { root, workspace },
                    open,
                    dirty,
                    window,
                    cx,
                )
            });
            let weak = cx.weak_entity();
            let token = owner.git_owner.clone();
            pane.update(cx, |pane, cx| {
                pane.initialize(cx);
                pane.dock_open = Some(Rc::new(move |mut request, window, cx| {
                    request.owner = token.clone();
                    let _ = weak.update(cx, |owner, cx| {
                        if !owner.closed {
                            owner.emit(FilesChange::GitCommitOpen(Box::new(request)), window, cx);
                        }
                    });
                }));
            });
            let context = cx.new(|cx| crate::git::context::GitContext::new(pane.clone(), cx));
            owner.git = Some(pane);
            owner.git_context = Some(context);
            cx.notify();
        });
    }
    pub fn validate_commit_request(
        &self,
        request: &crate::git::host::CommitOpenRequest,
        cx: &App,
    ) -> Result<(), String> {
        let owner = self.owner.read(cx);
        if owner.closed
            || owner.workspace != request.target.workspace.workspace
            || !Rc::ptr_eq(&owner.git_owner, &request.owner)
        {
            return Err("commit request belongs to another Files owner".into());
        }
        Ok(())
    }
    pub fn commit_page(
        &self,
        request: crate::git::host::CommitOpenRequest,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<crate::git::host::CommitPage, String> {
        self.validate_commit_request(&request, cx)?;
        Ok(crate::git::host::CommitPage::new(request, window, cx))
    }
    pub fn git_context(&self, cx: &App) -> Option<AnyView> {
        self.owner
            .read(cx)
            .git_context
            .as_ref()
            .map(|view| view.clone().into())
    }
    pub fn image_loader(&self, base: std::path::PathBuf, cx: &App) -> Option<crate::ImageLoader> {
        let loader = self.owner.read(cx).factory.image_loader()?;
        Some(loader.relative_to(base))
    }
    /// Rebind only the navigator (for listing adapters sharing the original
    /// policy authority). A whole-project root change must replace the surface,
    /// not silently retarget already-open editors or their canonical policies.
    pub fn rebind_navigator(
        &self,
        service: WorkspaceService,
        label: String,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<(), String> {
        let owner = self.owner.read(cx);
        if service.workspace_id().map_err(|error| error.to_string())? != owner.workspace {
            return Err("navigator service belongs to another workspace".into());
        }
        owner
            .navigator
            .clone()
            .update(cx, |navigator, cx| {
                navigator.rebind(service, label, window, cx)
            })
            .map_err(|error| error.to_string())
    }
    pub fn root(&self, cx: &App) -> Option<std::path::PathBuf> {
        self.owner
            .read(cx)
            .navigator
            .read(cx)
            .root()
            .map(std::path::Path::to_path_buf)
    }
    /// Selection authority is independent of retained editor/dock lifetime.
    pub fn set_active(&self, active: bool, window: &mut Window, cx: &mut App) {
        if !active && let Some(context) = self.owner.read(cx).git_context.clone() {
            context.update(cx, |context, cx| context.close(cx));
        }
        if let Some(git) = self.owner.read(cx).git.clone() {
            git.update(cx, |git, cx| git.set_active(active, window, cx));
        }
        self.owner
            .read(cx)
            .navigator
            .clone()
            .update(cx, |navigator, cx| navigator.set_active(active, window, cx));
    }
    /// Hidden Files keeps the selected project's subscription but defers tree I/O.
    pub fn set_visible(&self, visible: bool, window: &mut Window, cx: &mut App) {
        self.owner
            .read(cx)
            .navigator
            .clone()
            .update(cx, |navigator, cx| {
                navigator.set_visible(visible, window, cx)
            });
    }
    pub fn mount(&self) -> AnyView {
        self.owner.clone().into()
    }
    pub fn git_mount(&self, cx: &App) -> Option<AnyView> {
        self.owner
            .read(cx)
            .git
            .as_ref()
            .map(|git| git.clone().into())
    }
    pub fn set_git_visible(&self, visible: bool, window: &mut Window, cx: &mut App) {
        if let Some(git) = self.owner.read(cx).git.clone() {
            git.update(cx, |git, cx| git.set_visible(visible, window, cx));
        }
    }
    pub fn set_panel_copy(&self, copy: crate::editor::FilesPanelCopy, cx: &mut App) {
        self.owner.update(cx, |owner, cx| {
            owner.panel_copy = copy;
            for (file, resource) in &owner.resources {
                resource.update(cx, |resource, cx| {
                    resource.configure_presentation(file.to_string(), owner.panel_copy.clone(), cx)
                });
            }
            cx.notify();
        });
    }
    pub fn language(&self, file: &WorkspaceFileId, cx: &App) -> Option<String> {
        self.owner.read(cx).languages.get(file).cloned()
    }
    /// Replace every resolved string this surface owns. The navigator model,
    /// retained editors and open files stay mounted; only copy changes.
    pub fn set_locale(
        &self,
        locale: octarium_domain::settings::locale::SupportedLocale,
        cx: &mut App,
    ) {
        let copy = crate::copy::localized_copy(locale);
        self.owner.update(cx, |owner, cx| {
            if let Some(git) = &owner.git {
                git.update(cx, |git, cx| git.set_locale(locale, cx));
            }
            owner
                .navigator
                .update(cx, |navigator, cx| navigator.set_copy(copy, cx));
        });
        self.set_language_copy(FilesLanguageCopy::localized(locale), cx);
        self.set_panel_copy(crate::editor::FilesPanelCopy::localized(locale), cx);
    }

    pub fn set_language_copy(&self, copy: FilesLanguageCopy, cx: &mut App) {
        self.owner.update(cx, |owner, cx| {
            owner.language_copy = copy.clone();
            for resource in owner.resources.values() {
                resource.update(cx, |resource, cx| {
                    resource.set_language_copy(copy.clone(), cx)
                });
            }
            cx.notify();
        });
    }
    /// Hydrate original tickets first, then seed clean tabs and host ordering.
    pub fn seed(&self, seed: FilesSeed, window: &mut Window, cx: &mut App) -> Result<(), String> {
        self.owner.update(cx, |owner, cx| {
            let mut seen = std::collections::BTreeSet::new();
            if owner.closed
                || seed.workspace != owner.workspace
                || seed
                    .files
                    .iter()
                    .any(|entry| !seen.insert(entry.file.clone()))
                || seed
                    .selected
                    .as_ref()
                    .is_some_and(|file| !seen.contains(file))
            {
                return Err("Invalid Files seed scope or membership".into());
            }
            owner.seed_order = seed.files.iter().map(|entry| entry.file.clone()).collect();
            owner.seed_selection = seed.selected;
            for entry in seed.files {
                if let Some(language) = entry.language {
                    owner.languages.insert(entry.file.clone(), language);
                } else {
                    owner.languages.remove(&entry.file);
                }
                if owner.resources.contains_key(&entry.file) {
                    owner.configure_file(&entry.file, window, cx);
                } else {
                    owner.open(entry.file, false, window, cx);
                }
            }
            owner.reorder();
            if let Some(selected) = owner
                .seed_selection
                .clone()
                .filter(|file| owner.resources.contains_key(file))
            {
                owner.select(&selected, false, window, cx);
                owner.resources[&selected].update(cx, |resource, cx| resource.focus(window, cx));
            }
            cx.notify();
            Ok(())
        })
    }
    pub fn configure_syntax(
        &self,
        root: std::path::PathBuf,
        registry: Entity<octarium_ui_syntax::SyntaxResources>,
        appearance: octarium_ui_syntax::SyntaxAppearance,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.owner.update(cx, |owner, cx| {
            owner.syntax_subscription = Some(cx.subscribe_in(
                &registry,
                window,
                |owner, _, _: &octarium_ui_syntax::ResourceChanged, window, cx| {
                    for file in owner.order.clone() {
                        owner.configure_file(&file, window, cx);
                    }
                    cx.notify();
                },
            ));
            owner.syntax = Some((root, registry, appearance));
            for file in owner.order.clone() {
                owner.configure_file(&file, window, cx);
            }
        });
    }
    /// Initial scheduling only. Later configure_syntax refreshes retain it.
    pub fn configure_syntax_with_dispatch(
        &self,
        root: std::path::PathBuf,
        service: Entity<octarium_ui_syntax::SyntaxResources>,
        appearance: octarium_ui_syntax::SyntaxAppearance,
        dispatch: Arc<dyn octarium_ui_syntax::SyntaxDispatch>,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<(), String> {
        self.owner.update(cx, |owner, _| {
            if owner.syntax.is_some() {
                return Err::<(), String>("Syntax scheduling is already configured".into());
            }
            owner.syntax_dispatch = Some(dispatch);
            Ok(())
        })?;
        self.configure_syntax(root, service, appearance, window, cx);
        Ok(())
    }
    pub fn set_language(
        &self,
        file: &WorkspaceFileId,
        language: Option<String>,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.owner.update(cx, |owner, cx| {
            if let Some(language) = language {
                owner.languages.insert(file.clone(), language);
            } else {
                owner.languages.remove(file);
            }
            owner.configure_file(file, window, cx);
            owner.emit(
                FilesChange::LanguageChanged {
                    file: file.clone(),
                    language: owner.languages.get(file).cloned(),
                },
                window,
                cx,
            );
            cx.notify();
        });
    }
    /// Host placement notifications are deferred beyond the owner borrow.
    pub fn set_event_sink(&self, sink: Option<FilesEventSink>, cx: &mut App) {
        self.owner.update(cx, |owner, _| {
            owner.events = sink.map(|sink| (Rc::new(()), sink))
        });
    }
    pub fn resource_identity(
        &self,
        file: &WorkspaceFileId,
        cx: &App,
    ) -> Option<FilesResourceIdentity> {
        self.owner
            .read(cx)
            .resources
            .get(file)
            .map(|resource| FilesResourceIdentity(resource.entity_id()))
    }
    pub fn open(&self, file: WorkspaceFileId, window: &mut Window, cx: &mut App) {
        self.owner.update(cx, |owner, cx| {
            owner.seed_selection = None;
            owner.open(file, true, window, cx)
        });
    }
    /// Acquire a saved Dock slot without selecting it or stealing focus.
    pub fn restore_file(&self, file: WorkspaceFileId, window: &mut Window, cx: &mut App) {
        self.owner.update(cx, |owner, cx| {
            if !owner.resources.contains_key(&file) && !owner.pending.contains_key(&file) {
                owner.open(file, false, window, cx);
            }
        });
    }
    /// Exact retained content for the feature-owned Dock view; never bind a
    /// fresh policy just to change a file's presentation host.
    pub(crate) fn retained_editor(
        &self,
        file: &WorkspaceFileId,
        cx: &App,
    ) -> Option<Entity<RetainedEditor>> {
        self.owner.read(cx).resources.get(file).cloned()
    }
    pub fn panel(&self, file: &WorkspaceFileId, cx: &App) -> Option<AnyView> {
        self.owner
            .read(cx)
            .resources
            .get(file)
            .cloned()
            .map(Into::into)
    }
    pub fn selected(&self, cx: &App) -> Option<WorkspaceFileId> {
        self.owner.read(cx).selected.clone()
    }
    pub fn expanded_paths(&self, cx: &App) -> Vec<WorkspaceFileId> {
        self.owner.read(cx).navigator.read(cx).expanded_paths()
    }
    /// Load original opaque draft tickets off the foreground. Weak publication
    /// and the owner's closed fence reject deliveries after capture/release.
    pub fn restore_drafts(
        &self,
        source: &dyn crate::client::WorkspaceDraftSource,
        selected: Option<WorkspaceFileId>,
        window: &Window,
        cx: &mut App,
    ) -> Result<(), String> {
        let job = source.load_workspace(&self.owner.read(cx).workspace)?;
        let work = cx.background_executor().spawn(async move { job.run() });
        let weak = self.owner.downgrade();
        let handle = window.window_handle();
        cx.spawn(async move |cx| {
            let result = work.await;
            let _ = handle.update(cx, |_, window, cx| {
                let Some(owner) = weak.upgrade() else { return };
                if owner.read(cx).closed {
                    return;
                }
                let surface = Self { owner };
                let result =
                    result.and_then(|drafts| surface.hydrate(drafts, selected, window, cx));
                if let Err(error) = result {
                    surface.owner.update(cx, |owner, cx| {
                        owner.error = Some(error);
                        cx.notify();
                    });
                }
            });
        })
        .detach();
        Ok(())
    }
    pub fn admitted_io_count(&self, cx: &App) -> Option<u64> {
        self.owner
            .read(cx)
            .resources
            .values()
            .map(|resource| resource.read(cx).admitted_io_count())
            .sum()
    }
    pub fn opened(&self, cx: &App) -> Vec<WorkspaceFileId> {
        self.owner.read(cx).order.clone()
    }
    /// Adopts original Desktop tickets in delivery order, without issuing Load.
    /// Run WorkspaceDraftLoad on the background executor before calling this.
    pub fn hydrate(
        &self,
        drafts: crate::client::WorkspaceDrafts,
        selected: Option<WorkspaceFileId>,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<Vec<String>, String> {
        self.owner.update(cx, |owner, cx| {
            if owner.closed
                || drafts.workspace != owner.workspace
                || drafts
                    .drafts
                    .iter()
                    .any(|ticket| ticket.workspace() != &owner.workspace)
            {
                return Err("Draft workspace does not match Files surface".into());
            }
            let mut seen = std::collections::BTreeSet::new();
            if drafts
                .drafts
                .iter()
                .any(|ticket| !seen.insert(ticket.file().clone()))
            {
                return Err("Duplicate draft delivery".into());
            }
            let mut warnings = drafts.warnings;
            for ticket in drafts.drafts {
                let file = ticket.file().clone();
                if owner.cutoffs.contains_key(&file) {
                    warnings.push(format!("Draft target was closed: {file:?}"));
                    continue;
                }
                let existing = owner.resources.get(&file).cloned();
                let resource = if let Some(resource) = existing.clone() {
                    resource
                } else {
                    let policy = owner.factory.bind(&owner.workspace, &file)?;
                    cx.new(|cx| RetainedEditor::new(policy, window, cx))
                };
                let incarnation = if let Some(id) = owner.incarnations.get(&file) {
                    *id
                } else {
                    owner.allocate_incarnation()?
                };
                if let Err(error) = resource.update(cx, |resource, cx| {
                    resource.restore(ticket, incarnation, window, cx)
                }) {
                    warnings.push(error);
                    continue;
                }
                if existing.is_none() {
                    let observer = owner.observe_editor(&file, &resource, window, cx);
                    owner.observers.insert(file.clone(), observer);
                    owner.resources.insert(file.clone(), resource);
                    owner.resources[&file].update(cx, |resource, cx| {
                        resource.configure_presentation(
                            file.to_string(),
                            owner.panel_copy.clone(),
                            cx,
                        )
                    });
                    owner.resources[&file]
                        .update(cx, |resource, _| resource.set_preview_identity(incarnation));
                    owner.incarnations.insert(file.clone(), incarnation);
                    owner.order.push(file.clone());
                    owner.configure_file(&file, window, cx);
                    owner.emit(FilesChange::Opened(file), window, cx);
                }
            }
            if let Some(file) = selected
                .filter(|file| owner.resources.contains_key(file))
                .or_else(|| {
                    owner
                        .selected
                        .clone()
                        .filter(|file| owner.resources.contains_key(file))
                })
                .or_else(|| owner.order.first().cloned())
            {
                owner.select(&file, false, window, cx);
            }
            cx.notify();
            Ok(warnings)
        })
    }
    pub fn error(&self, cx: &App) -> Option<String> {
        self.owner.read(cx).error.clone()
    }
    /// Failure of this exact open candidate, independent of other file jobs.
    pub fn open_error(&self, file: &WorkspaceFileId, cx: &App) -> Option<String> {
        self.owner.read(cx).open_errors.get(file).cloned()
    }
    pub fn status(&self, file: &WorkspaceFileId, cx: &App) -> Option<EditorStatus> {
        self.owner
            .read(cx)
            .resources
            .get(file)
            .map(|resource| resource.read(cx).status().status)
    }
    pub fn focus(&self, file: &WorkspaceFileId, window: &mut Window, cx: &mut App) {
        self.owner
            .update(cx, |owner, cx| owner.select(file, true, window, cx));
    }
    pub fn save(&self, file: &WorkspaceFileId, window: &mut Window, cx: &mut App) {
        if let Some(resource) = self.owner.read(cx).resources.get(file).cloned() {
            resource.update(cx, |resource, cx| {
                resource.command(FileIntent::Save, window, cx)
            });
        }
    }
    /// Checks one open file for an external change.
    ///
    /// Must be called for a file the host still renders or focuses. A save in
    /// flight keeps its canonical baseline: the policy already refuses a stat
    /// from inside its own write, and this pre-check keeps a polling caller
    /// from turning that routine refusal into a visible error.
    pub fn check_external_change(&self, file: &WorkspaceFileId, window: &mut Window, cx: &mut App) {
        let resource = self.owner.read(cx).resources.get(file).cloned();
        let Some(resource) = resource else {
            return;
        };
        if matches!(resource.read(cx).status().status, EditorStatus::Saving) {
            return;
        }
        resource.update(cx, |resource, cx| {
            resource.command(FileIntent::Stat, window, cx)
        });
    }
    /// Checks every open file. Closed files do no stat work.
    ///
    /// Panel visibility and window activation belong to the host, which polls
    /// the files it renders through [`Self::check_external_change`].
    pub fn check_external_changes(&self, window: &mut Window, cx: &mut App) {
        let files: Vec<_> = self.owner.read(cx).order.clone();
        for file in files {
            self.check_external_change(&file, window, cx);
        }
    }
    /// Also cancels the addressed pending restored or ordinary open. Ready
    /// fences issued resolution and hydration deliveries; a bound resource
    /// still uses canonical close policy and may require a decision/receipt.
    pub fn request_close(
        &self,
        file: &WorkspaceFileId,
        window: &mut Window,
        cx: &mut App,
    ) -> CloseState {
        self.owner.update(cx, |owner, cx| {
            owner.close(file, FileIntent::RequestClose, window, cx)
        })
    }
    /// Only close/conflict/recreate decisions are admitted here.
    pub fn resolve_close(
        &self,
        file: &WorkspaceFileId,
        intent: FileIntent,
        window: &mut Window,
        cx: &mut App,
    ) -> CloseState {
        if matches!(
            intent,
            FileIntent::Load | FileIntent::Stat | FileIntent::Save | FileIntent::RequestClose
        ) {
            return CloseState::Blocked("Not a close decision".into());
        }
        self.owner
            .update(cx, |owner, cx| owner.close(file, intent, window, cx))
    }
    pub fn capture(&self, cx: &App) -> Result<(FilesCapture, DraftBatchJob), String> {
        let resources: Vec<_> = self.owner.read(cx).resources.values().cloned().collect();
        let (batch, job) = DraftBatch::capture(&resources, cx)?;
        Ok((
            FilesCapture {
                owner: self.owner.clone(),
                batch,
            },
            job,
        ))
    }
}
impl FilesCapture {
    /// Check the original all-files capture before an irreversible native commit.
    pub fn preflight(&self, cx: &App) -> Result<(), String> {
        if self
            .owner
            .read(cx)
            .git
            .as_ref()
            .is_some_and(|git| git.read(cx).is_writing())
        {
            return Err("Git write is still completing; wait before closing the workspace".into());
        }
        let current = self
            .owner
            .read(cx)
            .resources
            .values()
            .cloned()
            .collect::<Vec<_>>();
        self.batch.preflight(&current, cx)
    }

    pub fn release(
        self,
        receipts: Vec<DraftPersisted>,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<(), String> {
        self.owner.update(cx, |owner, cx| {
            if owner
                .git
                .as_ref()
                .is_some_and(|git| git.read(cx).is_writing())
            {
                return Err(
                    "Git write is still completing; wait before closing the workspace".into(),
                );
            }
            let current: Vec<_> = owner.resources.values().cloned().collect();
            self.batch.release(&current, receipts, cx)?;
            owner.closed = true;
            if let Some(git) = &owner.git {
                git.update(cx, |git, _| git.retire());
            }
            owner.pending.clear();
            owner.closing.clear();
            owner.observers.clear();
            owner.resources.clear();
            owner.syntax_subscription.take();
            owner.order.clear();
            owner.incarnations.clear();
            owner.selected = None;
            owner.emit(FilesChange::Selected(None), window, cx);
            owner.emit(FilesChange::Released, window, cx);
            owner
                .navigator
                .update(cx, |navigator, cx| navigator.teardown(cx));
            cx.notify();
            Ok(())
        })
    }
}
impl Owner {
    fn observe_editor(
        &self,
        file: &WorkspaceFileId,
        resource: &Entity<RetainedEditor>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Subscription {
        let observed = file.clone();
        let id = resource.entity_id();
        let mut was_saving = false;
        cx.observe_in(resource, window, move |owner, resource, window, cx| {
            let state = resource.read(cx).status().status;
            if was_saving
                && state == EditorStatus::Clean
                && let Some(git) = &owner.git
            {
                git.update(cx, |git, cx| git.refresh(window, cx));
            }
            was_saving = state == EditorStatus::Saving;
            owner.finish_ready(&observed, id, window, cx);
            cx.notify();
        })
    }
    fn language_command(
        file: WorkspaceFileId,
        id: gpui_kit::EntityId,
        cx: &Context<Self>,
    ) -> octarium_component::selector::Choose<Option<String>> {
        let owner = cx.weak_entity();
        Rc::new(move |language, window, cx| {
            let _ = owner.update(cx, |owner, cx| {
                if owner
                    .resources
                    .get(&file)
                    .map(|resource| resource.entity_id())
                    != Some(id)
                {
                    return;
                }
                if let Some(language) = language {
                    owner.languages.insert(file.clone(), language);
                } else {
                    owner.languages.remove(&file);
                }
                owner.configure_file(&file, window, cx);
                owner.emit(
                    FilesChange::LanguageChanged {
                        file: file.clone(),
                        language: owner.languages.get(&file).cloned(),
                    },
                    window,
                    cx,
                );
                cx.notify();
            });
        })
    }
    fn reorder(&mut self) {
        self.order.sort_by_key(|file| {
            self.seed_order
                .iter()
                .position(|entry| entry == file)
                .unwrap_or(usize::MAX)
        });
    }
    fn configure_file(&self, file: &WorkspaceFileId, window: &mut Window, cx: &mut Context<Self>) {
        if let (Some(resource), Some((root, registry, appearance))) =
            (self.resources.get(file), &self.syntax)
        {
            use octarium_component::selector::Choice;
            let copy = self.language_copy.clone();
            let choices = [
                (None, copy.automatic.clone()),
                (Some("text.plain".into()), copy.plain.clone()),
            ]
            .into_iter()
            .chain(
                registry
                    .read(cx)
                    .registry()
                    .languages()
                    .into_iter()
                    .filter(|language| language.id != "text.plain")
                    .map(|language| (Some(language.id), language.name)),
            )
            .enumerate()
            .map(|(index, (value, label))| {
                Choice::new(format!("file-language-{index}"), value, label)
            })
            .collect();
            let control = crate::editor::FileLanguageControl {
                choices,
                selected: self.languages.get(file).cloned(),
                copy,
                choose: Self::language_command(file.clone(), resource.entity_id(), cx),
            };
            resource.update(cx, |resource, cx| {
                resource.set_language_control(control, cx);
                resource.initial_syntax_dispatch(self.syntax_dispatch.clone());
                resource.configure_syntax(
                    root.join(file.as_path()),
                    registry.clone(),
                    appearance.clone(),
                    self.languages.get(file).cloned(),
                    window,
                    cx,
                )
            });
        }
    }
    fn allocate_incarnation(&mut self) -> Result<u64, String> {
        let value = self
            .next_incarnation
            .checked_add(1)
            .ok_or("File incarnation exhausted")?;
        self.next_incarnation = value;
        Ok(value)
    }
    fn emit(&self, change: FilesChange, window: &mut Window, cx: &mut Context<Self>) {
        self.emit_with_intent(change, false, window, cx);
    }
    fn emit_with_intent(
        &self,
        change: FilesChange,
        explicit: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let resource = match &change {
            FilesChange::Opened(file)
            | FilesChange::Closed(file)
            | FilesChange::Selected(Some(file))
            | FilesChange::LanguageChanged { file, .. } => self
                .resources
                .get(file)
                .map(|resource| FilesResourceIdentity(resource.entity_id())),
            _ => None,
        };
        self.emit_resource_with_intent(change, resource, explicit, window, cx);
    }
    fn emit_resource(
        &self,
        change: FilesChange,
        resource: Option<FilesResourceIdentity>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.emit_resource_with_intent(change, resource, false, window, cx);
    }
    fn emit_resource_with_intent(
        &self,
        change: FilesChange,
        resource: Option<FilesResourceIdentity>,
        explicit: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some((registration, sink)) = &self.events {
            let registration = Rc::downgrade(registration);
            let sink = sink.clone();
            let event = FilesEvent {
                workspace: self.workspace.clone(),
                change,
                resource,
                explicit,
            };
            let owner = cx.weak_entity();
            window.defer(cx, move |window, cx| {
                if registration.upgrade().is_some() {
                    let Some(owner) = owner.upgrade() else { return };
                    if let FilesChange::Closed(file) = &event.change {
                        let current = owner
                            .read(cx)
                            .resources
                            .get(file)
                            .map(|resource| FilesResourceIdentity(resource.entity_id()));
                        if current.is_some() && current != event.resource {
                            return;
                        }
                    }
                    if let FilesChange::LanguageChanged { file, .. } = &event.change {
                        let current = owner
                            .read(cx)
                            .resources
                            .get(file)
                            .map(|resource| FilesResourceIdentity(resource.entity_id()));
                        if current != event.resource {
                            return;
                        }
                    }
                    sink(event, window, cx)
                }
            });
        }
    }
    fn close(
        &mut self,
        file: &WorkspaceFileId,
        intent: FileIntent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> CloseState {
        let Some(resource) = self.resources.get(file).cloned() else {
            if matches!(
                intent,
                FileIntent::CloseCancel | FileIntent::ConflictCancel | FileIntent::RecreateCancel
            ) {
                return CloseState::Cancelled;
            }
            self.cutoffs.insert(file.clone(), self.generation);
            self.pending.remove(file);
            self.emit(FilesChange::Closed(file.clone()), window, cx);
            cx.notify();
            return CloseState::Ready;
        };
        let id = resource.entity_id();
        if matches!(
            intent,
            FileIntent::CloseCancel | FileIntent::ConflictCancel | FileIntent::RecreateCancel
        ) {
            // Every cancel withdraws the pending close, so a prompt that ends
            // without a write stops counting as a closing file.
            self.closing.remove(file);
        } else {
            self.closing.insert(file.clone(), id);
        }
        resource.update(cx, |resource, cx| resource.command(intent, window, cx));
        let result = resource
            .read(cx)
            .close_state()
            .cloned()
            .unwrap_or(CloseState::Deferred);
        self.finish_ready(file, id, window, cx);
        cx.notify();
        result
    }
    fn finish_ready(
        &mut self,
        file: &WorkspaceFileId,
        id: gpui_kit::EntityId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.closing.get(file) != Some(&id) {
            return;
        }
        let Some(resource) = self
            .resources
            .get(file)
            .filter(|resource| resource.entity_id() == id)
            .cloned()
        else {
            return;
        };
        if resource.read(cx).close_state() != Some(&CloseState::Ready) {
            return;
        }
        self.cutoffs.insert(file.clone(), self.generation);
        self.closing.remove(file);
        self.observers.remove(file);
        self.resources.remove(file);
        self.order.retain(|entry| entry != file);
        self.incarnations.remove(file);
        resource.update(cx, |resource, _| resource.stop());
        self.emit_resource(
            FilesChange::Closed(file.clone()),
            Some(FilesResourceIdentity(id)),
            window,
            cx,
        );
        if self.selected.as_ref() == Some(file) {
            self.selected = None;
            if let Some(next) = self.order.first().cloned() {
                self.select(&next, false, window, cx);
            } else {
                self.emit(FilesChange::Selected(None), window, cx);
            }
        }
        cx.notify();
    }
    fn select(
        &mut self,
        file: &WorkspaceFileId,
        explicit: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(previous) = self
            .selected
            .as_ref()
            .filter(|previous| *previous != file)
            .and_then(|previous| self.resources.get(previous))
        {
            previous.update(cx, |resource, _| resource.cancel_pending_focus());
        }
        if let Some(resource) = self.resources.get(file) {
            self.selected = Some(file.clone());
            if explicit {
                resource.update(cx, |resource, cx| resource.focus(window, cx));
            }
            self.emit_with_intent(
                FilesChange::Selected(self.selected.clone()),
                explicit,
                window,
                cx,
            );
            cx.notify();
        }
    }
    fn fail_open(&mut self, file: &WorkspaceFileId, error: String, cx: &mut Context<Self>) {
        self.open_errors.insert(file.clone(), error.clone());
        self.error = Some(error);
        cx.notify();
    }
    fn open(
        &mut self,
        file: WorkspaceFileId,
        explicit: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.closed {
            return;
        }
        self.open_errors.remove(&file);
        let Some(generation) = self.generation.checked_add(1) else {
            self.fail_open(&file, "File open identity exhausted".into(), cx);
            return;
        };
        self.generation = generation;
        let job = match self.factory.resolve(&self.workspace, &file) {
            Ok(job) => job,
            Err(error) => {
                self.fail_open(&file, error, cx);
                return;
            }
        };
        let original = file.clone();
        let workspace = self.workspace.clone();
        let work = cx.background_executor().spawn(job.into_future());
        let task = cx.spawn_in(window, async move |this, cx| {
            let result = work.await;
            let _ = this.update_in(cx, |owner, window, cx| {
                if owner.closed
                    || owner.workspace != workspace
                    || owner.pending.get(&original).map(|(id, _)| *id) != Some(generation)
                {
                    return;
                }
                owner.pending.remove(&original);
                let canonical = match result {
                    Ok(file) => file,
                    Err(error) => {
                        owner.fail_open(&original, error, cx);
                        return;
                    }
                };
                for file in &mut owner.seed_order {
                    if file == &original {
                        *file = canonical.clone();
                    }
                }
                if owner.seed_selection.as_ref() == Some(&original) {
                    owner.seed_selection = Some(canonical.clone());
                }
                if owner
                    .cutoffs
                    .get(&canonical)
                    .is_some_and(|cutoff| generation <= *cutoff)
                {
                    return;
                }
                if !owner.resources.contains_key(&canonical) {
                    let incarnation = match owner.allocate_incarnation() {
                        Ok(id) => id,
                        Err(error) => {
                            owner.fail_open(&original, error, cx);
                            return;
                        }
                    };
                    let policy = match owner.factory.bind(&workspace, &canonical) {
                        Ok(policy) => policy,
                        Err(error) => {
                            owner.fail_open(&original, error, cx);
                            return;
                        }
                    };
                    let resource = cx.new(|cx| RetainedEditor::new(policy, window, cx));
                    let observer = owner.observe_editor(&canonical, &resource, window, cx);
                    owner.observers.insert(canonical.clone(), observer);
                    owner.resources.insert(canonical.clone(), resource.clone());
                    resource.update(cx, |resource, cx| {
                        resource.configure_presentation(
                            canonical.to_string(),
                            owner.panel_copy.clone(),
                            cx,
                        )
                    });
                    resource.update(cx, |resource, _| resource.set_preview_identity(incarnation));
                    owner.incarnations.insert(canonical.clone(), incarnation);
                    owner.order.push(canonical.clone());
                    owner.emit_with_intent(
                        FilesChange::Opened(canonical.clone()),
                        explicit,
                        window,
                        cx,
                    );
                    owner.configure_file(&canonical, window, cx);
                    resource.update(cx, |resource, cx| {
                        resource.command(FileIntent::Load, window, cx)
                    });
                }
                owner.error = None;
                owner.reorder();
                if explicit
                    || owner.seed_selection.as_ref() == Some(&canonical)
                    || (owner.seed_selection.is_none() && generation == owner.generation)
                {
                    owner.select(&canonical, explicit, window, cx);
                    // A seed can name the active file before its editor exists.
                    // Honour that focus separately from Dock activation intent.
                    if !explicit && owner.seed_selection.as_ref() == Some(&canonical) {
                        owner.resources[&canonical]
                            .update(cx, |resource, cx| resource.focus(window, cx));
                    }
                }
                cx.notify();
            });
        });
        self.pending.insert(file, (generation, task));
    }
}
impl Render for Owner {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        use gpui_kit::{
            InteractiveElement as _, ParentElement as _, Styled as _, TestSupportExt as _,
        };
        let mut body = gpui_kit::div().size_full().flex().flex_col().child(
            gpui_kit::div()
                .flex()
                .flex_col()
                .flex_1()
                .h_0()
                .min_w_0()
                .min_h(gpui_kit::px(0.))
                .child(self.navigator.clone()),
        );
        if let Some(error) = self.error.as_ref() {
            body = body.child(
                gpui_kit::div()
                    .id("file-open-error")
                    .test_support()
                    .child(error.clone()),
            );
        }
        body
    }
}

#[cfg(test)]
mod tests;
