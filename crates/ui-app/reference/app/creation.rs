//! Guided new-workspace page.
//!
//! The navigator's add actions open this page instead of registering a
//! workspace row immediately: adding a folder registers only the project row and
//! continues here with that project chosen, and a project's own add action opens
//! the page directly. The first prompt resolves the workspace name, so an
//! abandoned draft never becomes persisted navigation state, and the page has a
//! real place to grow project/worktree options before a workspace exists.
use std::rc::Rc;

mod agent;

use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ObjectFit,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    StyledImage as _, Subscription, TestSupportExt as _, Window,
    component::{Disableable as _, Icon, IconName, StyledExt as _, input::TextareaState},
    div, img,
    prelude::FluentBuilder as _,
};
use octarium_api::{
    commands::{InitialModel, ModelChoice, SessionInitialState, ThinkingChoice},
    snapshots::SettingsSnapshot,
};
use octarium_component::picker::{Picker, PickerChoice, PickerOptions};
use octarium_domain::{session::PromptImage, settings::locale::SupportedLocale};
use octarium_i18n::message::MessageId;
use octarium_ui_composer::composer::SubmitOnEnter as _;
use octarium_ui_sessions::draft_image::{self, ImageSource, MAX_IMAGES, PreparedImage};
use octarium_ui_theme::{self as theme, MaterialTokens};

/// Longest name the first prompt may produce. Metadata validation allows more,
/// but a navigator row cannot show it and the page has no rename step.
const WORKSPACE_NAME_CHARS: usize = 60;

/// Derives the workspace name from the first prompt: whitespace collapsed,
/// trimmed and bounded, so the row shows one readable line.
pub(super) fn workspace_name_from_prompt(prompt: &str) -> Option<String> {
    let collapsed = prompt.split_whitespace().collect::<Vec<_>>().join(" ");
    let name: String = collapsed.chars().take(WORKSPACE_NAME_CHARS).collect();
    let name = name.trim_end();
    (!name.is_empty()).then(|| name.to_owned())
}

/// Keeps the derived name distinct from the project's existing workspaces
/// without a round trip; Metadata still owns final validation.
pub(super) fn available_workspace_name<'a>(
    base: &str,
    existing: impl IntoIterator<Item = &'a str>,
) -> Option<String> {
    let taken: Vec<String> = existing.into_iter().map(str::to_lowercase).collect();
    if !taken.iter().any(|name| name == &base.to_lowercase()) {
        return Some(base.to_owned());
    }
    (2..=99).find_map(|suffix| {
        let candidate = format!("{base} {suffix}");
        (!taken.iter().any(|name| name == &candidate.to_lowercase())).then_some(candidate)
    })
}

pub(super) struct PendingCreation {
    pub(super) previous_workspace: Option<octarium_domain::workspace::WorkspaceId>,
    pub(super) page: Entity<NewWorkspacePage>,
    /// Set once the page submitted; the retained page keeps its draft so a
    /// refused registration can return to editing.
    pub(super) payload: Option<CreationPayload>,
    pub(super) admission: Option<Rc<()>>,
    /// Workspace already registered by an earlier attempt. A retry after a
    /// failed session start must not create a second workspace.
    pub(super) workspace: Option<octarium_domain::workspace::WorkspaceId>,
}

/// Everything the first session needs beyond its workspace. The catalog is
/// Pi-owned; session-free project discovery supplies these capabilities before
/// any workspace or session exists.
#[derive(Clone)]
pub(super) struct CreationCatalog {
    models: Vec<octarium_api::snapshots::ModelOption>,
    levels: Vec<ThinkingChoice>,
    levels_model: Option<ModelChoice>,
    default_model: Option<ModelChoice>,
    default_name: Option<String>,
    default_reasoning: bool,
    default_thinking: Option<ThinkingChoice>,
}

impl CreationCatalog {
    pub(super) fn from_settings(settings: &SettingsSnapshot) -> Option<Self> {
        if settings.models.is_empty() {
            return None;
        }
        let displayed = settings.displayed();
        let default_model = displayed
            .and_then(|selection| selection.model.clone())
            .or_else(|| settings.models.first().map(|model| model.identity.clone()));
        let metadata = default_model.as_ref().and_then(|identity| {
            settings
                .models
                .iter()
                .find(|model| &model.identity == identity)
        });
        let (default_name, default_reasoning) =
            match displayed.and_then(|selection| selection.selected_model.as_ref()) {
                Some(selected) if Some(&selected.identity) == default_model.as_ref() => {
                    (Some(selected.name.clone()), selected.reasoning)
                }
                _ => (
                    metadata.map(|model| model.name.clone()),
                    metadata.is_some_and(|model| model.reasoning),
                ),
            };
        let levels_apply = settings.levels_model.as_ref() == default_model.as_ref();
        let default_thinking = levels_apply
            .then(|| displayed.and_then(|selection| selection.thinking.clone()))
            .flatten()
            .filter(|choice| settings.levels.iter().any(|level| level.0 == choice.0));
        Some(Self {
            models: settings.models.clone(),
            levels: settings.levels.clone(),
            levels_model: settings.levels_model.clone(),
            default_model,
            default_name,
            default_reasoning,
            default_thinking,
        })
    }

    fn levels_for(&self, model: Option<&ModelChoice>) -> &[ThinkingChoice] {
        if model.is_some() && self.levels_model.as_ref() == model {
            &self.levels
        } else {
            self.models
                .iter()
                .find(|option| Some(&option.identity) == model)
                .map(|option| option.levels.as_slice())
                .unwrap_or_default()
        }
    }
}

/// The page's complete submission: the naming prompt plus the session choices.
pub(super) struct CreationPayload {
    pub(super) project: octarium_domain::workspace::ProjectId,
    pub(super) prompt: String,
    pub(super) initial: Option<SessionInitialState>,
    pub(super) images: Vec<PromptImage>,
}

impl CreationPayload {
    fn initial_state(
        model: Option<&ModelChoice>,
        name: Option<&str>,
        reasoning: bool,
        thinking: Option<&ThinkingChoice>,
    ) -> Option<SessionInitialState> {
        let model = model?;
        Some(SessionInitialState {
            agent: None,
            name: None,
            model: Some(InitialModel {
                identity: model.clone(),
                name: name.map_or_else(|| model.id.clone(), str::to_owned),
                reasoning,
            }),
            thinking: thinking.cloned(),
        })
    }
}

/// Application commands stay callbacks because the page itself knows nothing
/// about the selected resources the root must lease. The prompt travels with
/// the command so the root never reads a page it is being updated from.
pub(super) type SubmitCommand =
    std::rc::Rc<dyn Fn(&mut Window, &mut gpui_kit::App, CreationPayload)>;
pub(super) type PageCommand = std::rc::Rc<dyn Fn(&mut Window, &mut gpui_kit::App)>;

pub(super) struct CreationProject {
    pub(super) id: octarium_domain::workspace::ProjectId,
    pub(super) name: SharedString,
    pub(super) catalog: Option<CreationCatalog>,
}

pub(super) struct CreationProjects {
    pub(super) select_agent: Option<crate::client::ProjectAgentSelection>,
    pub(super) reader: Option<crate::client::ProjectAgentSettingsReader>,
    pub(super) selected: octarium_domain::workspace::ProjectId,
    pub(super) choices: Vec<CreationProject>,
}

pub(super) struct NewWorkspacePage {
    projects: CreationProjects,
    project_picker: Option<Entity<Picker<octarium_domain::workspace::ProjectId>>>,
    project_locked: bool,
    draft: Entity<TextareaState>,
    _draft_observation: Subscription,
    locale: SupportedLocale,
    busy: bool,
    catalog: Option<CreationCatalog>,
    reader: Option<crate::client::ProjectAgentSettingsReader>,
    catalog_request: Rc<()>,
    catalog_task: Option<gpui_kit::Task<()>>,
    catalog_loading: bool,
    catalog_error: Option<String>,
    agent: Option<String>,
    agents: Vec<octarium_api::snapshots::AgentOption>,
    agent_picker: Option<Entity<Picker<String>>>,
    model: Option<ModelChoice>,
    model_name: Option<SharedString>,
    model_reasoning: bool,
    thinking: Option<ThinkingChoice>,
    model_picker: Option<Entity<Picker<ModelChoice>>>,
    thinking_picker: Option<Entity<Picker<ThinkingChoice>>>,
    images: Vec<(PromptImage, PreparedImage)>,
    attach_busy: bool,
    attachment_error: Option<MessageId>,
    on_submit: SubmitCommand,
    on_cancel: PageCommand,
}

impl NewWorkspacePage {
    pub(super) fn new(
        projects: CreationProjects,
        locale: SupportedLocale,
        on_submit: SubmitCommand,
        on_cancel: PageCommand,
        window: &mut Window,
        cx: &mut gpui_kit::App,
    ) -> Entity<Self> {
        let mut i18n = octarium_i18n::I18n::new(locale);
        let placeholder = i18n.tr(MessageId::WorkspaceCreatePrompt, &[]);
        let draft = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(3, 8)
                .placeholder(placeholder)
        });
        let page = cx.new(|cx| {
            let reader = projects.reader.clone();
            let catalog = projects
                .choices
                .iter()
                .find(|p| p.id == projects.selected)
                .and_then(|p| p.catalog.clone());
            // The page repaints when the draft changes so the start button
            // follows empty and busy states.
            let draft_observation = cx.observe(&draft, |_, _, cx| cx.notify());
            let model = catalog
                .as_ref()
                .and_then(|catalog| catalog.default_model.clone());
            let model_name = catalog
                .as_ref()
                .and_then(|catalog| catalog.default_name.clone().map(SharedString::from));
            let model_reasoning = catalog
                .as_ref()
                .is_some_and(|catalog| catalog.default_reasoning);
            let thinking = catalog
                .as_ref()
                .and_then(|catalog| catalog.default_thinking.clone());
            Self {
                projects,
                project_picker: None,
                project_locked: false,
                draft,
                _draft_observation: draft_observation,
                locale,
                busy: false,
                catalog,
                reader,
                catalog_request: Rc::new(()),
                catalog_task: None,
                catalog_loading: false,
                catalog_error: None,
                agent: None,
                agents: Vec::new(),
                agent_picker: None,
                model,
                model_name,
                model_reasoning,
                thinking,
                model_picker: None,
                thinking_picker: None,
                images: Vec::new(),
                attach_busy: false,
                attachment_error: None,
                on_submit,
                on_cancel,
            }
        });
        page.update(cx, |page, cx| {
            page.refresh_catalog(cx);
            page.focus(window, cx);
        });
        page
    }

    pub(super) fn prompt(&self, cx: &gpui_kit::App) -> String {
        self.draft.read(cx).value().to_string()
    }

    pub(super) fn lock_project(&mut self, cx: &mut Context<Self>) {
        self.project_locked = true;
        cx.notify();
    }

    fn choose_project(
        &mut self,
        id: octarium_domain::workspace::ProjectId,
        cx: &mut Context<Self>,
    ) {
        if self.busy || self.project_locked || self.projects.selected == id {
            return;
        }
        let Some(project) = self.projects.choices.iter().find(|p| p.id == id) else {
            return;
        };
        // Capabilities can come from project extensions; never apply another
        // project's observed catalog to the newly chosen destination.
        let catalog = project.catalog.clone();
        self.adopt_catalog(catalog);
        self.projects.selected = id;
        self.agent = None;
        self.agents.clear();
        self.agent_picker = None;
        self.refresh_catalog(cx);
        cx.notify();
    }

    fn refresh_catalog(&mut self, cx: &mut Context<Self>) {
        self.read_agent_catalog(None, cx);
    }

    fn choose_agent(&mut self, agent: String, cx: &mut Context<Self>) {
        if self.busy
            || self.catalog_loading
            || self.agent.as_ref() == Some(&agent)
            || !self
                .agents
                .iter()
                .any(|option| option.key == agent && option.available)
        {
            return;
        }
        let Some(select) = self.projects.select_agent.clone() else {
            self.read_agent_catalog(Some(agent), cx);
            return;
        };
        let project = self.projects.selected.clone();
        let request = Rc::new(());
        self.catalog_request = request.clone();
        self.catalog_loading = true;
        self.catalog_error = None;
        self.adopt_catalog(None);
        let job = cx
            .background_executor()
            .spawn(select(project.clone(), agent.clone()));
        self.catalog_task = Some(cx.spawn(async move |weak, cx| {
            let result = job.await;
            let _ = weak.update(cx, |page, cx| {
                if !Rc::ptr_eq(&page.catalog_request, &request)
                    || page.projects.selected != project
                    || page.busy
                {
                    return;
                }
                page.catalog_loading = false;
                match result {
                    Ok(()) => page.read_agent_catalog(Some(agent), cx),
                    Err(error) => page.catalog_error = Some(error),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn read_agent_catalog(&mut self, agent: Option<String>, cx: &mut Context<Self>) {
        let Some(reader) = self.reader.clone() else {
            return;
        };
        let project = self.projects.selected.clone();
        let request = Rc::new(());
        self.catalog_request = request.clone();
        self.catalog_loading = true;
        self.catalog_error = None;
        self.adopt_catalog(None);
        let read = reader(project.clone(), agent);
        let job = cx.background_executor().spawn(read);
        self.catalog_task = Some(cx.spawn(async move |weak, cx| {
            let result = job.await;
            let _ = weak.update(cx, |page, cx| {
                if !Rc::ptr_eq(&page.catalog_request, &request)
                    || page.projects.selected != project
                    || page.busy
                {
                    return;
                }
                page.catalog_loading = false;
                match result {
                    Ok(settings) => {
                        page.agent = settings.agent.clone().or(settings.project_agent.clone());
                        page.agents = settings.agents.clone();
                        page.catalog_error = settings.catalog_error.clone();
                        page.adopt_catalog(CreationCatalog::from_settings(&settings));
                    }
                    Err(error) => page.catalog_error = Some(error),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn adopt_catalog(&mut self, catalog: Option<CreationCatalog>) {
        self.catalog = catalog;
        self.model = self.catalog.as_ref().and_then(|c| c.default_model.clone());
        self.model_name = self
            .catalog
            .as_ref()
            .and_then(|c| c.default_name.clone().map(Into::into));
        self.model_reasoning = self.catalog.as_ref().is_some_and(|c| c.default_reasoning);
        self.thinking = self
            .catalog
            .as_ref()
            .and_then(|c| c.default_thinking.clone());
        // Close old-project popups, including queued confirmations and queries.
        self.model_picker = None;
        self.thinking_picker = None;
    }

    /// The page keeps its text while busy; only the command surface is locked.
    pub(super) fn set_busy(&mut self, busy: bool, cx: &mut Context<Self>) {
        if self.busy == busy {
            return;
        }
        self.busy = busy;
        cx.notify();
    }

    pub(super) fn focus(&self, window: &mut Window, cx: &mut gpui_kit::App) {
        octarium_ui_composer::composer::focus(&self.draft, window, cx);
    }

    pub(super) fn set_locale(
        &mut self,
        locale: SupportedLocale,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.locale == locale {
            return;
        }
        self.locale = locale;
        let mut i18n = octarium_i18n::I18n::new(locale);
        let placeholder = i18n.tr(MessageId::WorkspaceCreatePrompt, &[]);
        self.draft.update(cx, |draft, cx| {
            draft.set_placeholder(placeholder, window, cx)
        });
        cx.notify();
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let prompt = self.prompt(cx);
        if self.busy || self.attach_busy || self.catalog_loading || prompt.trim().is_empty() {
            return;
        }
        // Lock here rather than from the root: the page is already leased for
        // this click and cannot be updated again from inside its command.
        self.busy = true;
        cx.notify();
        let mut initial = CreationPayload::initial_state(
            self.model.as_ref(),
            self.model_name.as_deref(),
            self.model_reasoning,
            self.thinking.as_ref(),
        );
        if let Some(agent) = self.agent.clone() {
            initial.get_or_insert_with(Default::default).agent = Some(agent);
        }
        let payload = CreationPayload {
            project: self.projects.selected.clone(),
            prompt,
            initial,
            images: self
                .images
                .iter()
                .map(|(payload, _)| payload.clone())
                .collect(),
        };
        (self.on_submit)(window, cx, payload);
    }

    fn choose_model(&mut self, model: ModelChoice, cx: &mut Context<Self>) {
        if self.busy
            || self.catalog_loading
            || self.model.as_ref() == Some(&model)
            || !self
                .catalog
                .as_ref()
                .is_some_and(|c| c.models.iter().any(|m| m.identity == model))
        {
            return;
        }
        let (name, reasoning) = self
            .catalog
            .as_ref()
            .and_then(|catalog| {
                catalog
                    .models
                    .iter()
                    .find(|option| option.identity == model)
                    .map(|option| (option.name.clone(), option.reasoning))
            })
            .map_or((None, false), |(name, reasoning)| (Some(name), reasoning));
        self.thinking = self.catalog.as_ref().and_then(|catalog| {
            let levels = catalog.levels_for(Some(&model));
            self.thinking
                .as_ref()
                .or(catalog.default_thinking.as_ref())
                .filter(|choice| levels.contains(choice))
                .cloned()
        });
        self.model_name = name.map(SharedString::from);
        self.model_reasoning = reasoning;
        self.model = Some(model);
        cx.notify();
    }

    fn choose_thinking(&mut self, thinking: ThinkingChoice, cx: &mut Context<Self>) {
        if self.busy
            || !self
                .catalog
                .as_ref()
                .is_some_and(|catalog| catalog.levels_for(self.model.as_ref()).contains(&thinking))
            || octarium_ui_composer::composer::thinking_label(&thinking.0).is_none()
            || self.thinking.as_ref() == Some(&thinking)
        {
            return;
        }
        self.thinking = Some(thinking);
        cx.notify();
    }

    fn set_attachment_error(&mut self, message: MessageId, cx: &mut Context<Self>) {
        self.attachment_error = Some(message);
        cx.notify();
    }

    fn attach(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.attach_busy {
            return;
        }
        let remaining = MAX_IMAGES.saturating_sub(self.images.len());
        if remaining == 0 {
            self.set_attachment_error(MessageId::SessionImageLimit, cx);
            return;
        }
        let mut i18n = octarium_i18n::I18n::new(self.locale);
        self.attach_busy = true;
        cx.notify();
        let selection = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(i18n.tr(MessageId::WorkspaceCreateAttach, &[]).into()),
        });
        cx.spawn(async move |weak, cx| {
            let paths = match selection.await {
                Ok(Ok(Some(paths))) => paths,
                _ => {
                    let _ = weak.update(cx, |page, cx| {
                        page.attach_busy = false;
                        cx.notify();
                    });
                    return;
                }
            };
            let _ = weak.update(cx, |page, cx| page.import_paths(paths, remaining, cx));
        })
        .detach();
    }

    fn drop_paths(&mut self, paths: &gpui_kit::ExternalPaths, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let remaining = MAX_IMAGES.saturating_sub(self.images.len());
        if remaining == 0 {
            self.set_attachment_error(MessageId::SessionImageLimit, cx);
            return;
        }
        self.import_paths(paths.paths().to_vec(), remaining, cx);
    }

    fn import_paths(
        &mut self,
        paths: Vec<std::path::PathBuf>,
        remaining: usize,
        cx: &mut Context<Self>,
    ) {
        self.attach_busy = true;
        self.attachment_error = None;
        cx.notify();
        let paths: Vec<_> = paths.into_iter().take(remaining).collect();
        cx.spawn(async move |weak, cx| {
            let loaded = cx
                .background_executor()
                .spawn(async move {
                    paths
                        .into_iter()
                        .map(|path| {
                            let name = path
                                .file_name()
                                .and_then(|name| name.to_str())
                                .unwrap_or("image")
                                .to_owned();
                            draft_image::load(ImageSource::File(path), name)
                        })
                        .collect::<Vec<_>>()
                })
                .await;
            let _ = weak.update(cx, |page, cx| page.adopt_images(loaded, cx));
        })
        .detach();
    }

    fn adopt_images(
        &mut self,
        loaded: Vec<Result<draft_image::LoadedImage, MessageId>>,
        cx: &mut Context<Self>,
    ) {
        self.attach_busy = false;
        let mut failure = None;
        for result in loaded {
            match result {
                Ok(image) if self.images.len() < MAX_IMAGES => {
                    self.images.push((image.payload, image.preview));
                }
                Ok(_) => failure = Some(MessageId::SessionImageLimit),
                Err(error) => failure = Some(error),
            }
        }
        self.attachment_error = failure;
        cx.notify();
    }

    fn remove_image(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.busy || self.attach_busy {
            return;
        }
        if index < self.images.len() {
            self.images.remove(index);
            cx.notify();
        }
    }

    fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        (self.on_cancel)(window, cx);
    }
}

impl Render for NewWorkspacePage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = MaterialTokens::current(cx);
        let mut i18n = octarium_i18n::I18n::new(self.locale);
        let title = i18n.tr(MessageId::WorkspaceCreateTitle, &[]);
        let project_label = i18n.tr(MessageId::WorkspaceCreateProject, &[]);
        let prompt_label = i18n.tr(MessageId::WorkspaceCreatePrompt, &[]);
        let hint = i18n.tr(MessageId::WorkspaceCreateHint, &[]);
        let start = i18n.tr(MessageId::WorkspaceCreateStart, &[]);
        let model_label = i18n.tr(MessageId::WorkspaceCreateModel, &[]);
        let thinking_label = i18n.tr(MessageId::WorkspaceCreateThinking, &[]);
        let attach_label = i18n.tr(MessageId::WorkspaceCreateAttach, &[]);
        let remove_label = i18n.tr(MessageId::WorkspaceCreateRemoveImage, &[]);
        let project_name = self
            .projects
            .choices
            .iter()
            .find(|p| p.id == self.projects.selected)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| project_label.clone().into());
        let project_choices = self
            .projects
            .choices
            .iter()
            .map(|project| {
                let mut choice = PickerChoice::new(
                    format!("workspace-create-project-option-{}", project.id.as_str()),
                    project.id.clone(),
                    project.name.clone(),
                );
                choice.checked = project.id == self.projects.selected;
                choice
            })
            .collect();
        let project_picker = self
            .project_picker
            .get_or_insert_with(|| {
                let weak = cx.weak_entity();
                Picker::new(
                    PickerOptions {
                        popup_id: "workspace-create-project-popover".into(),
                        content_id: "workspace-create-project-popup".into(),
                        focus_id: "workspace-create-project-trigger-focus".into(),
                        trigger_id: "workspace-create-project".into(),
                        search_placeholder: project_label.clone().into(),
                        empty: project_label.clone().into(),
                        searchable: false,
                        max_width: Some(gpui_kit::rems(24.)),
                        content_width: Some(gpui_kit::rems(20.)),
                        fit_content: true,
                    },
                    Rc::new(move |id, window, cx| {
                        let _ = weak.update(cx, |page, cx| {
                            page.choose_project(id, cx);
                            page.focus(window, cx);
                        });
                    }),
                    None,
                    window,
                    cx,
                )
            })
            .clone();
        let project_control = project_picker.update(cx, |picker, cx| {
            picker.sync(
                project_choices,
                Some(self.projects.selected.clone()),
                !self.busy && !self.project_locked,
                project_label.clone().into(),
                window,
                cx,
            );
            picker.element(
                &tokens,
                format!("{project_label}: {project_name}").into(),
                project_name.clone(),
                octarium_ui_composer::composer::setting_value_with_icon(
                    "workspace-create-project-value",
                    project_name,
                    "workspace-create-project-icon",
                    project_label.clone(),
                    IconName::Folder,
                    &tokens,
                ),
                self.busy || self.project_locked,
                None,
                window,
                cx,
            )
        });
        let has_prompt = !self.draft.read(cx).value().trim().is_empty();
        let (hint_text, hint_color) = match self.attachment_error {
            Some(error) => (i18n.tr(error, &[]), tokens.error),
            None if self.catalog_error.is_some() => (
                i18n.tr(MessageId::SessionSettingsReadFailed, &[]),
                tokens.error,
            ),
            None => (hint, tokens.on_surface_variant),
        };

        // Pi owns the session-free project catalog; no workspace/session is
        // acquired just to populate these controls. Their choice is applied as the
        // new session's initial state, not to an existing runtime. Both use the
        // shared picker: searchable model catalog, plain thinking levels.
        let mut model_control = None;
        let mut thinking_control = None;
        if let Some(catalog) = &self.catalog {
            let selected = self.model.clone();
            let value: SharedString = self.model_name.clone().unwrap_or_else(|| {
                selected
                    .as_ref()
                    .map(|model| SharedString::from(model.id.clone()))
                    .unwrap_or_else(|| model_label.clone().into())
            });
            let detail: SharedString = selected
                .as_ref()
                .map(|model| {
                    SharedString::from(format!(
                        "{} / {} ({})",
                        model.provider,
                        self.model_name
                            .clone()
                            .unwrap_or_else(|| model.id.clone().into()),
                        model.id
                    ))
                })
                .unwrap_or_else(|| model_label.clone().into());
            let choices: Vec<PickerChoice<ModelChoice>> = catalog
                .models
                .iter()
                .map(|model| {
                    let mut choice = PickerChoice::new(
                        format!(
                            "workspace-create-model-option-{}-{}-{}",
                            model.identity.provider.len(),
                            model.identity.provider,
                            model.identity.id
                        ),
                        model.identity.clone(),
                        model.name.clone(),
                    );
                    choice.detail = Some(model.identity.id.clone().into());
                    choice.aria_label = Some(
                        format!(
                            "{} / {} ({})",
                            model.identity.provider, model.name, model.identity.id
                        )
                        .into(),
                    );
                    choice.group = Some(model.identity.provider.clone().into());
                    choice.checked = selected.as_ref() == Some(&model.identity);
                    choice
                })
                .collect();
            let model_empty: SharedString = i18n.tr(MessageId::SessionModelsNoMatch, &[]).into();
            let search_placeholder: SharedString =
                i18n.tr(MessageId::SessionModelSearch, &[]).into();
            let picker = self
                .model_picker
                .get_or_insert_with(|| {
                    let weak = cx.weak_entity();
                    Picker::new(
                        PickerOptions {
                            popup_id: "workspace-create-model-popover".into(),
                            content_id: "workspace-create-model-popup".into(),
                            focus_id: "workspace-create-model-trigger-focus".into(),
                            trigger_id: "workspace-create-model".into(),
                            search_placeholder,
                            empty: model_empty.clone(),
                            searchable: true,
                            max_width: Some(gpui_kit::rems(11.25)),
                            content_width: None,
                            fit_content: false,
                        },
                        Rc::new(move |value: ModelChoice, window, cx| {
                            let _ = weak.update(cx, |page, cx| {
                                page.choose_model(value, cx);
                                page.focus(window, cx);
                            });
                        }),
                        None,
                        window,
                        cx,
                    )
                })
                .clone();
            picker.update(cx, |picker, cx| {
                picker.sync(
                    choices,
                    selected.clone(),
                    !self.busy,
                    model_empty.clone(),
                    window,
                    cx,
                )
            });
            model_control = Some(picker.update(cx, |picker, cx| {
                picker.element(
                    &tokens,
                    model_label.clone().into(),
                    detail,
                    octarium_ui_composer::composer::setting_value(
                        "workspace-create-model-value",
                        value,
                    ),
                    self.busy,
                    None,
                    window,
                    cx,
                )
            }));

            {
                let levels = catalog.levels_for(self.model.as_ref());
                let disabled = self.busy
                    || !levels.iter().any(|level| {
                        octarium_ui_composer::composer::thinking_label(&level.0).is_some()
                    })
                    || (!self.model_reasoning && levels == [ThinkingChoice("off".into())]);
                let selected = self.thinking.clone();
                let value: SharedString = selected
                    .as_ref()
                    .map(|level| {
                        SharedString::from(
                            octarium_ui_composer::composer::thinking_label(&level.0)
                                .unwrap_or(&level.0)
                                .to_owned(),
                        )
                    })
                    .unwrap_or_else(|| thinking_label.clone().into());
                let choices: Vec<PickerChoice<ThinkingChoice>> = levels
                    .iter()
                    .map(|level| {
                        let mut choice = PickerChoice::new(
                            format!("workspace-create-thinking-option-{}", level.0),
                            level.clone(),
                            octarium_ui_composer::composer::thinking_label(&level.0)
                                .map(str::to_owned)
                                .unwrap_or_else(|| {
                                    format!(
                                        "{}: {}",
                                        i18n.tr(MessageId::SessionThinkingUnknown, &[]),
                                        level.0
                                    )
                                }),
                        );
                        choice.checked = selected.as_ref() == Some(level);
                        choice.disabled =
                            octarium_ui_composer::composer::thinking_label(&level.0).is_none();
                        choice
                    })
                    .collect();
                let empty: SharedString = i18n
                    .tr(
                        if !self.model_reasoning && levels == [ThinkingChoice("off".into())] {
                            MessageId::SessionThinkingUnsupported
                        } else {
                            MessageId::SessionThinkingUnavailable
                        },
                        &[],
                    )
                    .into();
                let picker = self
                    .thinking_picker
                    .get_or_insert_with(|| {
                        let weak = cx.weak_entity();
                        Picker::new(
                            PickerOptions {
                                popup_id: "workspace-create-thinking-popover".into(),
                                content_id: "workspace-create-thinking-popup".into(),
                                focus_id: "workspace-create-thinking-trigger-focus".into(),
                                trigger_id: "workspace-create-thinking".into(),
                                search_placeholder: thinking_label.clone().into(),
                                empty: empty.clone(),
                                searchable: false,
                                max_width: Some(gpui_kit::rems(12.)),
                                content_width: Some(gpui_kit::rems(11.)),
                                fit_content: true,
                            },
                            Rc::new(move |value: ThinkingChoice, window, cx| {
                                let _ = weak.update(cx, |page, cx| {
                                    page.choose_thinking(value, cx);
                                    page.focus(window, cx);
                                });
                            }),
                            None,
                            window,
                            cx,
                        )
                    })
                    .clone();
                picker.update(cx, |picker, cx| {
                    picker.sync(
                        choices,
                        selected.clone(),
                        !disabled,
                        empty.clone(),
                        window,
                        cx,
                    )
                });
                thinking_control = Some(picker.update(cx, |picker, cx| {
                    picker.element(
                        &tokens,
                        thinking_label.clone().into(),
                        if disabled { empty } else { value.clone() },
                        octarium_ui_composer::composer::setting_value_with_icon(
                            "workspace-create-thinking-value",
                            value,
                            "workspace-create-thinking-icon",
                            thinking_label.clone(),
                            gpui_kit::assets::IconName::BrainCircuit,
                            &tokens,
                        ),
                        disabled,
                        None,
                        window,
                        cx,
                    )
                }));
            }
        }

        if model_control.is_none() {
            let status = if self.catalog_loading {
                i18n.tr(MessageId::SessionSettingsLoading, &[])
            } else if let Some(error) = &self.catalog_error {
                format!(
                    "{} {error}",
                    i18n.tr(MessageId::SessionSettingsReadFailed, &[])
                )
            } else {
                i18n.tr(MessageId::SessionModelsEmpty, &[])
            };
            model_control = Some(
                octarium_ui_composer::composer::setting_trigger(
                    "workspace-create-model",
                    &tokens,
                    cx,
                    false,
                    model_label.clone(),
                    status,
                    true,
                    octarium_ui_composer::composer::setting_value(
                        "workspace-create-model-value",
                        if self.catalog_loading {
                            i18n.tr(MessageId::SessionSettingsLoading, &[])
                        } else {
                            model_label.clone()
                        },
                    ),
                )
                .into_any_element(),
            );
        }

        if thinking_control.is_none() {
            thinking_control = Some(
                octarium_ui_composer::composer::setting_trigger(
                    "workspace-create-thinking",
                    &tokens,
                    cx,
                    false,
                    thinking_label.clone(),
                    i18n.tr(MessageId::SessionThinkingUnavailable, &[]),
                    true,
                    octarium_ui_composer::composer::setting_value_with_icon(
                        "workspace-create-thinking-value",
                        thinking_label.clone(),
                        "workspace-create-thinking-icon",
                        thinking_label,
                        gpui_kit::assets::IconName::BrainCircuit,
                        &tokens,
                    ),
                )
                .into_any_element(),
            );
        }

        let attach = octarium_ui_composer::composer::toolbar_action(
            "workspace-create-attach",
            Icon::new(gpui_kit::assets::IconName::Paperclip)
                .size(theme::typography::INTERFACE_ICON),
            attach_label,
        )
        .disabled(self.busy || self.attach_busy || self.images.len() >= MAX_IMAGES)
        .on_click(cx.listener(|page, _, window, cx| page.attach(window, cx)));

        let attachments = (!self.images.is_empty()).then(|| {
            let mut rail = octarium_ui_composer::attachments::AttachmentRail::new(
                "workspace-create-attachments",
            );
            for (index, (payload, preview)) in self.images.iter().enumerate() {
                let name = payload
                    .display_name
                    .clone()
                    .unwrap_or_else(|| remove_label.clone());
                let remove_weak = cx.weak_entity();
                let on_remove: octarium_ui_composer::attachments::AttachmentAction =
                    Rc::new(move |_, cx| {
                        let _ = remove_weak.update(cx, |page, cx| page.remove_image(index, cx));
                    });
                rail = rail.item(
                    octarium_ui_composer::attachments::AttachmentItem::new(
                        format!("workspace-create-attachment-{index}"),
                        format!("workspace-create-attachment-remove-{index}"),
                        name,
                        remove_label.clone(),
                        on_remove,
                    )
                    .preview(
                        img(preview.image().clone())
                            .size_full()
                            .object_fit(ObjectFit::Cover),
                    ),
                );
            }
            rail.build(&tokens)
        });

        let mut area = octarium_ui_composer::composer::InputArea::new(&tokens);
        if let Some(attachments) = attachments {
            area = area.attachments(attachments);
        }
        // Match the session toolbar: attach, model, thinking on the leading
        // edge, the round send action on the trailing edge.
        area = area.leading(attach);
        let agent_control = self.render_agent_control(window, cx);
        let model_control = Some(
            div()
                .h_flex()
                .items_center()
                .gap(theme::spacing::XS)
                .children(agent_control)
                .children(model_control)
                .into_any_element(),
        );
        area = area.settings(
            model_control,
            thinking_control,
            "workspace-create-thinking-divider",
        );
        let send = octarium_ui_composer::composer::round_action(
            "workspace-create-start",
            start.clone(),
            start,
            octarium_ui_composer::composer::ActionTone::Primary,
        )
        .disabled(self.busy || self.attach_busy || self.catalog_loading || !has_prompt)
        .child(
            div()
                .id("workspace-create-send-icon")
                .test_support()
                .flex_none()
                .size(octarium_ui_composer::composer::ACTION_ICON_SIZE)
                .child(
                    Icon::new(gpui_kit::assets::IconName::ArrowUp)
                        .size(octarium_ui_composer::composer::ACTION_ICON_SIZE),
                ),
        )
        .on_click(cx.listener(|page, _, window, cx| page.submit(window, cx)));
        let hint_caption = div()
            .px_1()
            .text_size(theme::typography::INTERFACE_SECONDARY.size)
            .line_height(theme::typography::INTERFACE_SECONDARY.line_height)
            .text_color(hint_color)
            .child(hint_text);
        let area = area
            .trailing(send)
            .build(
                div()
                    .w_full()
                    .min_w_0()
                    .child(
                        octarium_ui_composer::composer::textarea(&self.draft, cx)
                            .aria_label(prompt_label),
                    )
                    .capture_action(cx.listener(
                        |page, _: &gpui_kit::base::input::Escape, window, cx| {
                            page.cancel(window, cx)
                        },
                    ))
                    .submit_on_enter(cx, Self::submit),
            )
            .id("workspace-create-composer")
            .test_support()
            .on_drop::<gpui_kit::ExternalPaths>(
                cx.listener(|page, paths, _, cx| page.drop_paths(paths, cx)),
            );
        div()
            .id("workspace-create")
            .test_support()
            .size_full()
            .overflow_y_scroll()
            .p(theme::spacing::LG)
            .child(
                // The row fills the content box so the draft is centered as a
                // whole; its minimum lets a taller draft scroll instead of
                // clipping.
                div()
                    .id("workspace-create-center")
                    .test_support()
                    .w_full()
                    .min_h(gpui_kit::relative(1.))
                    .h_flex()
                    .items_center()
                    .justify_center()
                    .child(
                        octarium_ui_composer::composer::column()
                            .id("workspace-create-form")
                            .test_support()
                            // The row centers this column; auto margins would
                            // consume the same free space with a second owner.
                            .mx_0()
                            .v_flex()
                            .min_w_0()
                            .gap(theme::spacing::MD)
                            .child(
                                div()
                                    .id("workspace-create-title")
                                    .test_support()
                                    .text_size(theme::typography::PAGE_TITLE.size)
                                    .line_height(theme::typography::PAGE_TITLE.line_height)
                                    .font_semibold()
                                    .text_color(tokens.on_surface)
                                    .child(title),
                            )
                            .child(div().h_flex().min_w_0().child(project_control))
                            .child(area)
                            .child(hint_caption)
                            .when(
                                !self.catalog_loading
                                    && self.reader.is_some()
                                    && self.catalog.is_none(),
                                |form| {
                                    form.child(
                                        octarium_component::controls::button(
                                            "workspace-create-catalog-retry",
                                        )
                                        .label(i18n.tr(MessageId::SessionSettingsRetry, &[]))
                                        .disabled(self.busy || self.catalog_loading)
                                        .on_click(
                                            cx.listener(|page, _, _, cx| page.refresh_catalog(cx)),
                                        ),
                                    )
                                },
                            ),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    mod agent;
    use gpui_kit::TestAppContext;

    use super::*;

    fn projects(catalog: Option<CreationCatalog>) -> CreationProjects {
        let id = octarium_domain::workspace::ProjectId::from_persisted_path(std::path::Path::new(
            "/project",
        ))
        .unwrap();
        CreationProjects {
            select_agent: None,
            reader: None,
            selected: id.clone(),
            choices: vec![CreationProject {
                id,
                name: "Project".into(),
                catalog,
            }],
        }
    }

    fn settings(model: &str, thinking: &str, levels_model: &str) -> SettingsSnapshot {
        let identity = ModelChoice {
            provider: "p".into(),
            id: model.into(),
        };
        SettingsSnapshot {
            local: Some(octarium_api::snapshots::Selection {
                model: Some(identity.clone()),
                selected_model: Some(octarium_api::snapshots::SelectedModel {
                    identity: identity.clone(),
                    name: "Model".into(),
                    reasoning: true,
                    context_window: None,
                }),
                thinking: Some(ThinkingChoice(thinking.into())),
            }),
            recorded: None,
            recorded_model: None,
            confirmed: None,
            confirmed_lease: None,
            context: 0,
            models: vec![octarium_api::snapshots::ModelOption {
                identity: identity.clone(),
                name: "Model".into(),
                reasoning: true,
                context_window: None,
                levels: Vec::new(),
            }],
            levels_model: Some(ModelChoice {
                provider: "p".into(),
                id: levels_model.into(),
            }),
            levels: vec![ThinkingChoice(thinking.into())],
            operation: None,
            local_explicit: true,
            catalog_loading: false,
            catalog_loaded: true,
            catalog_error: None,
            pending: false,
            failure: None,
            ..Default::default()
        }
    }

    #[test]
    fn catalog_defaults_only_apply_levels_known_for_the_selected_model() {
        let catalog =
            CreationCatalog::from_settings(&settings("m", "high", "m")).expect("non-empty catalog");
        assert_eq!(
            catalog.default_model,
            Some(ModelChoice {
                provider: "p".into(),
                id: "m".into()
            })
        );
        assert_eq!(
            catalog.default_thinking,
            Some(ThinkingChoice("high".into()))
        );
        assert_eq!(catalog.levels.len(), 1);

        let mismatched = CreationCatalog::from_settings(&settings("m", "high", "other"))
            .expect("non-empty catalog");
        assert_eq!(mismatched.default_thinking, None);
        assert!(
            mismatched
                .levels_for(mismatched.default_model.as_ref())
                .is_empty()
        );

        let mut empty = settings("m", "high", "m");
        empty.models.clear();
        assert!(CreationCatalog::from_settings(&empty).is_none());
    }

    #[gpui_kit::test]
    fn model_trigger_opens_the_shared_picker_and_commits_a_choice(cx: &mut TestAppContext) {
        use gpui_kit::{component::Root, test::TestWindowExt as _};

        cx.update(|cx| {
            gpui_kit::init(cx);
            octarium_ui_theme::register_themes(cx);
        });
        let mut settings = settings("m", "high", "m");
        settings.models.push(octarium_api::snapshots::ModelOption {
            identity: ModelChoice {
                provider: "p".into(),
                id: "n".into(),
            },
            name: "Other".into(),
            reasoning: true,
            context_window: None,
            levels: vec![ThinkingChoice("low".into()), ThinkingChoice("max".into())],
        });
        let catalog = CreationCatalog::from_settings(&settings).expect("catalog");
        let submitted = Rc::new(std::cell::RefCell::new(None));
        let captured = submitted.clone();
        let (_, cx) = cx.add_window_view(|window, cx| {
            let page = NewWorkspacePage::new(
                projects(Some(catalog)),
                SupportedLocale::EnUs,
                Rc::new(move |_, _, payload| *captured.borrow_mut() = Some(payload)),
                Rc::new(|_, _| {}),
                window,
                cx,
            );
            Root::new(page, window, cx)
        });
        cx.update(|window, cx| window.render_frame(cx));
        cx.update(|window, _| {
            assert_eq!(
                window.find("workspace-create-model-value").label(),
                Some("Model")
            );
        });
        cx.update(|window, cx| window.click("workspace-create-model", cx));
        cx.update(|window, cx| window.render_frame(cx));
        cx.update(|window, _| {
            assert!(window.try_find("workspace-create-model-popup").is_some());
        });
        cx.update(|window, cx| window.click("workspace-create-model-option-1-p-n", cx));
        cx.update(|window, cx| window.render_frame(cx));
        cx.update(|window, _| {
            assert_eq!(
                window.find("workspace-create-model-value").label(),
                Some("Other")
            );
            assert!(window.find("workspace-create-thinking").visible());
        });
        cx.update(|window, cx| window.click("workspace-create-thinking", cx));
        cx.update(|window, cx| window.render_frame(cx));
        cx.update(|window, _| {
            assert!(
                window
                    .try_find("workspace-create-thinking-option-high")
                    .is_none()
            );
            assert!(
                window
                    .find("workspace-create-thinking-option-low")
                    .visible()
            );
        });
        cx.update(|window, cx| window.click("workspace-create-thinking-option-low", cx));
        cx.update(|window, cx| window.render_frame(cx));
        cx.update(|window, _| {
            assert_eq!(
                window.find("workspace-create-thinking-value").label(),
                Some("Low")
            )
        });
        // Confirmation restores editor focus; Enter submits the selected pair.
        cx.update(|window, cx| window.input("First prompt", cx));
        cx.update(|window, cx| window.press("enter", cx));
        let payload = submitted.borrow_mut().take().expect("submitted draft");
        assert_eq!(payload.prompt, "First prompt");
        let initial = payload.initial.unwrap();
        assert_eq!(initial.model.unwrap().identity.id, "n");
        assert_eq!(initial.thinking, Some(ThinkingChoice("low".into())));
    }

    #[gpui_kit::test]
    fn thinking_control_stays_visible_without_matching_capabilities(cx: &mut TestAppContext) {
        use gpui_kit::{component::Root, test::TestWindowExt as _};
        cx.update(|cx| {
            gpui_kit::init(cx);
            octarium_ui_theme::register_themes(cx);
        });
        for catalog in [
            None,
            CreationCatalog::from_settings(&settings("m", "high", "other")),
        ] {
            let (_, visual) = cx.add_window_view(|window, cx| {
                let page = NewWorkspacePage::new(
                    projects(catalog),
                    SupportedLocale::EnUs,
                    Rc::new(|_, _, _| {}),
                    Rc::new(|_, _| {}),
                    window,
                    cx,
                );
                Root::new(page, window, cx)
            });
            visual.update(|window, cx| window.render_frame(cx));
            visual.update(|window, cx| {
                assert!(window.find("workspace-create-thinking").visible());
                window.click("workspace-create-thinking", cx);
            });
            visual.update(|window, cx| window.render_frame(cx));
            visual.update(|window, _| {
                assert!(window.try_find("workspace-create-thinking-popup").is_none())
            });
        }
    }

    #[test]
    fn first_prompt_resolves_one_collapsed_bounded_name() {
        assert_eq!(
            workspace_name_from_prompt("排查  crash\n  再修复回归"),
            Some("排查 crash 再修复回归".into())
        );
        assert_eq!(workspace_name_from_prompt("   \n\t "), None);
        let long = "长".repeat(WORKSPACE_NAME_CHARS + 10);
        assert_eq!(
            workspace_name_from_prompt(&long).unwrap().chars().count(),
            WORKSPACE_NAME_CHARS
        );
        // Names must not end in whitespace after the bound.
        let words = format!("{} tail", "x".repeat(WORKSPACE_NAME_CHARS - 1));
        assert_eq!(
            workspace_name_from_prompt(&words).unwrap(),
            "x".repeat(WORKSPACE_NAME_CHARS - 1)
        );
    }

    #[test]
    fn available_names_avoid_project_duplicates_without_touching_the_base() {
        assert_eq!(
            available_workspace_name("Plan review", ["Other"]),
            Some("Plan review".into())
        );
        assert_eq!(
            available_workspace_name("Plan review", ["plan REVIEW", "Plan review 2"]),
            Some("Plan review 3".into())
        );
    }
}
