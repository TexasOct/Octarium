//! Application-global syntax resources and their persisted UI choices.
use std::{collections::BTreeMap, rc::Rc};

use crate::domain::settings::syntax::{
    FileLanguageOverrides, SyntaxThemePatch, SyntaxThemePreferences,
};
use crate::domain::workspace::{WorkspaceFileId, WorkspaceId};
use crate::i18n::message::MessageId;
use crate::ui::app::AppView;
use crate::ui::syntax::{ResourceChanged, ResourceRegistry, SyntaxAppearance, SyntaxResources};
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::button::Button;
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Styled as _, Subscription, Task, TestSupportExt as _, Window, div,
};

pub(in crate::ui) struct SyntaxSettings {
    pub resources: Option<Entity<SyntaxResources>>,
    pub themes: SyntaxThemePreferences,
    pending_light: Option<Option<String>>,
    pending_dark: Option<Option<String>>,
    languages: BTreeMap<WorkspaceId, FileLanguageOverrides>,
    pending_languages: BTreeMap<(WorkspaceId, WorkspaceFileId), Option<String>>,
    language_patches:
        BTreeMap<(WorkspaceId, WorkspaceFileId), crate::persistence::FileLanguagePatch>,
    pub error: Option<String>,
    resource_error: Option<String>,
    hydration: u64,
    hydration_loading: bool,
    hydration_owner: Option<PreferenceOwner>,
    _load: Task<()>,
    subscriptions: Vec<Subscription>,
}

#[derive(Clone, PartialEq, Eq)]
struct PreferenceOwner {
    path: std::path::PathBuf,
    generation: String,
    workspace: Option<WorkspaceId>,
}

#[cfg(test)]
mod tests;

impl SyntaxSettings {
    pub fn start(
        directory: std::path::PathBuf,
        window: &mut Window,
        cx: &mut Context<AppView>,
    ) -> Self {
        let load = cx
            .background_executor()
            .spawn(async { ResourceRegistry::bundled() });
        // Matches the app's user-global data path, independent of workspace roots.
        let task = cx.spawn_in(window, async move |view, cx| {
            let result = load.await;
            let _ = view.update_in(cx, |view, window, cx| {
                if view.is_closing() {
                    return;
                }
                match result {
                    Ok(registry) => {
                        let resources =
                            cx.new(|cx| SyntaxResources::new(registry, directory, window, cx));
                        let observe = cx.observe_in(&resources, window, |view, _, _, cx| {
                            // Hidden settings need no root paint for scan progress.
                            // Accepted changes use the separate event below.
                            if view.settings_dialog.open {
                                cx.notify();
                            }
                        });
                        let changed = cx.subscribe_in(
                            &resources,
                            window,
                            |view, _, _: &ResourceChanged, window, cx| {
                                view.refresh_file_syntax(window, cx);
                                cx.notify();
                            },
                        );
                        view.syntax_settings.resources = Some(resources);
                        view.syntax_settings.subscriptions = vec![observe, changed];
                        view.refresh_file_syntax(window, cx);
                    }
                    Err(error) => view.syntax_settings.resource_error = Some(error),
                }
                cx.notify();
            });
        });
        Self {
            resources: None,
            themes: SyntaxThemePreferences::default(),
            pending_light: None,
            pending_dark: None,
            languages: BTreeMap::new(),
            pending_languages: BTreeMap::new(),
            language_patches: BTreeMap::new(),
            error: None,
            resource_error: None,
            hydration: 0,
            hydration_loading: false,
            hydration_owner: None,
            _load: task,
            subscriptions: Vec::new(),
        }
    }
}

impl AppView {
    fn syntax_preference_owner(&self) -> Option<PreferenceOwner> {
        self.saved
            .client_preference_store
            .as_ref()
            .map(|store| PreferenceOwner {
                path: store.client_state_path(),
                generation: store.generation().to_owned(),
                workspace: self.saved.metadata.active_workspace.clone(),
            })
    }

    #[cfg(test)]
    pub(in crate::ui) fn syntax_startup_settled(
        &self,
        cx: &gpui_kit::VisualTestContext,
    ) -> Result<bool, String> {
        if let Some(error) = self
            .syntax_settings
            .resource_error
            .as_ref()
            .or(self.syntax_settings.error.as_ref())
        {
            return Err(format!("Syntax startup failed: {error}"));
        }
        let Some(resources) = &self.syntax_settings.resources else {
            return Ok(false);
        };
        if resources.read_with(cx, |resources, _| resources.loading())
            || self.syntax_settings.hydration_loading
        {
            return Ok(false);
        }
        let status = resources.read_with(cx, |resources, _| resources.status());
        if !status.diagnostics.is_empty() {
            return Err(format!(
                "Initial syntax reload failed: {:?}",
                status.diagnostics
            ));
        }
        if self.syntax_settings.hydration_owner != self.syntax_preference_owner() {
            return Err(
                "Syntax startup preference owner/generation does not match the adopted view".into(),
            );
        }
        Ok(true)
    }

    pub(in crate::ui) fn refresh_file_syntax(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(resources) = &self.syntax_settings.resources else {
            return;
        };
        let Some(surface) = &self.file_ui.files_surface else {
            return;
        };
        let Some(workspace) = self.saved.metadata.active_workspace.as_ref() else {
            return;
        };
        let registry = resources.read(cx).registry();
        let appearance = SyntaxAppearance {
            dark: crate::theme::effective_mode(self.saved.metadata.appearance, window.appearance())
                .is_dark(),
            light_theme: self.syntax_settings.themes.light.clone(),
            dark_theme: self.syntax_settings.themes.dark.clone(),
        };
        let mut overrides = self
            .syntax_settings
            .languages
            .get(workspace)
            .cloned()
            .unwrap_or_default();
        for ((owner, file), language) in &self.syntax_settings.pending_languages {
            if owner == workspace {
                let _ = overrides.set(file.clone(), language.clone());
            }
        }
        surface.update(cx, |surface, cx| {
            surface.configure_syntax(registry, appearance, overrides, window, cx)
        });
    }

    pub(in crate::ui) fn bind_file_syntax(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(surface) = self.file_ui.files_surface.clone() else {
            return;
        };
        let Some(workspace) = self.saved.metadata.active_workspace.clone() else {
            return;
        };
        let weak = cx.weak_entity();
        let surface_id = surface.entity_id();
        surface.update(cx, |surface, cx| {
            surface.set_language_command(
                Rc::new(move |file, language, window, cx| {
                    weak.update(cx, |view, cx| {
                        if view.reject_persisted_mutation_while_closing(cx)
                            || view
                                .file_ui
                                .files_surface
                                .as_ref()
                                .is_none_or(|surface| surface.entity_id() != surface_id)
                        {
                            return false;
                        }
                        view.syntax_settings
                            .language_patches
                            .remove(&(workspace.clone(), file.clone()));
                        view.syntax_settings
                            .pending_languages
                            .insert((workspace.clone(), file.clone()), language.clone());
                        view.schedule_language_choice(
                            workspace.clone(),
                            file.clone(),
                            language,
                            window,
                            cx,
                        );
                        true
                    })
                    .unwrap_or(false)
                }),
                cx,
            )
        });
        self.refresh_file_syntax(window, cx);
        self.hydrate_syntax_preferences(window, cx);
    }

    pub(in crate::ui) fn hydrate_syntax_preferences(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(store) = self.saved.client_preference_store.clone() else {
            self.syntax_settings.hydration_owner = None;
            self.syntax_settings.hydration_loading = false;
            return;
        };
        self.syntax_settings.hydration += 1;
        let request = self.syntax_settings.hydration;
        let workspace = self.saved.metadata.active_workspace.clone();
        let owner = self
            .syntax_preference_owner()
            .expect("captured preference store");
        self.syntax_settings.hydration_owner = Some(owner.clone());
        self.syntax_settings.hydration_loading = true;
        let load_workspace = workspace.clone();
        let load = cx.background_executor().spawn(async move {
            let themes = store.load_syntax_themes().map_err(|e| e.to_string())?;
            let languages = load_workspace
                .as_ref()
                .map(|id| store.load_file_languages(id))
                .transpose()
                .map_err(|e| e.to_string())?;
            Ok::<_, String>((themes, languages))
        });
        cx.spawn_in(window, async move |weak, cx| {
            let result = load.await;
            let _ = weak.update_in(cx, |view, window, cx| {
                if view.is_closing() || view.syntax_settings.hydration != request {
                    return;
                }
                view.syntax_settings.hydration_loading = false;
                if view.syntax_preference_owner().as_ref() != Some(&owner) {
                    let error = "Syntax preference hydration owner changed".to_owned();
                    view.syntax_settings.error = Some(error.clone());
                    view.show_settings_save_error(error);
                    cx.notify();
                    return;
                }
                match result {
                    Ok((mut themes, languages)) => {
                        view.syntax_settings.error = None;
                        if let Some(light) = &view.syntax_settings.pending_light {
                            themes.light = light.clone();
                        }
                        if let Some(dark) = &view.syntax_settings.pending_dark {
                            themes.dark = dark.clone();
                        }
                        view.syntax_settings.themes = themes;
                        if let (Some(workspace), Some(languages)) = (workspace, languages) {
                            view.syntax_settings.languages.insert(workspace, languages);
                        }
                        if let Err(error) = view.schedule_syntax_themes() {
                            view.show_settings_save_error(error);
                        }
                        let pending = view.syntax_settings.pending_languages.clone();
                        for ((workspace, file), language) in pending {
                            view.schedule_language_choice(workspace, file, language, window, cx);
                        }
                        view.refresh_file_syntax(window, cx);
                    }
                    Err(error) => {
                        view.syntax_settings.error = Some(error.clone());
                        view.show_settings_save_error(error);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn schedule_language_choice(
        &mut self,
        workspace: WorkspaceId,
        file: WorkspaceFileId,
        language: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.saved.metadata_ready {
            return;
        }
        let Some(store) = self.saved.client_preference_store.clone() else {
            self.show_settings_save_error("Client preference writer is unavailable".into());
            return;
        };
        let addressed = (store.client_state_path(), store.generation().to_owned());
        let Some(root) = self
            .saved
            .metadata
            .workspaces
            .get(&workspace)
            .and_then(|entry| self.saved.metadata.projects.get(&entry.project_id))
            .map(|project| project.id.as_path().to_owned())
        else {
            self.show_settings_save_error(
                "Workspace language preference owner is unavailable".into(),
            );
            return;
        };
        let job = cx.background_executor().spawn(async move {
            let service = crate::files::WorkspaceService::for_workspace(root, workspace.clone())
                .map_err(|e| format!("{e:?}"))?;
            store
                .file_language_patch(&workspace, &service, file.as_path(), language)
                .map_err(|e| e.to_string())
        });
        cx.spawn_in(window, async move |weak, cx| {
            let result = job.await;
            let _ = weak.update_in(cx, |view, _, cx| {
                if view.is_closing() {
                    return;
                }
                if view
                    .saved
                    .client_preference_store
                    .as_ref()
                    .is_none_or(|store| {
                        (store.client_state_path(), store.generation().to_owned()) != addressed
                    })
                {
                    return;
                }
                let result = result.and_then(|patch| {
                    let key = (patch.workspace_id().clone(), patch.file_id().clone());
                    if view
                        .syntax_settings
                        .pending_languages
                        .get(&key)
                        .is_none_or(|latest| latest.as_deref() != patch.language_id())
                    {
                        return Ok(());
                    }
                    view.syntax_settings
                        .language_patches
                        .insert(key, patch.clone());
                    view.saved
                        .client_preferences
                        .as_mut()
                        .ok_or_else(|| "Client preference writer is unavailable".to_owned())?
                        .schedule_file_language(patch)
                        .map(|_| ())
                });
                if let Err(error) = result {
                    view.show_settings_save_error(error);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::ui) fn schedule_syntax_themes(&mut self) -> Result<(), String> {
        let Some(writer) = self.saved.client_preferences.as_mut() else {
            if self.syntax_settings.pending_light.is_some()
                || self.syntax_settings.pending_dark.is_some()
            {
                return Err("Client preference writer is unavailable".into());
            }
            return Ok(());
        };
        if let Some(light) = &self.syntax_settings.pending_light {
            writer.schedule_syntax_theme(SyntaxThemePatch::Light(light.clone()))?;
        }
        if let Some(dark) = &self.syntax_settings.pending_dark {
            writer.schedule_syntax_theme(SyntaxThemePatch::Dark(dark.clone()))?;
        }
        if self.is_closing()
            && self.syntax_settings.pending_languages.len()
                != self.syntax_settings.language_patches.len()
        {
            return Err("File language preference validation is still pending".into());
        }
        let writer = self
            .saved
            .client_preferences
            .as_mut()
            .expect("checked writer");
        for patch in self.syntax_settings.language_patches.values() {
            writer.schedule_file_language(patch.clone())?;
        }
        Ok(())
    }

    pub(in crate::ui) fn select_syntax_theme(
        &mut self,
        dark: bool,
        id: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.reject_persisted_mutation_while_closing(cx) {
            return;
        }
        if dark {
            self.syntax_settings.themes.dark = id.clone();
            self.syntax_settings.pending_dark = Some(id);
        } else {
            self.syntax_settings.themes.light = id.clone();
            self.syntax_settings.pending_light = Some(id);
        }
        if self.saved.metadata_ready
            && let Err(error) = self.schedule_syntax_themes()
        {
            self.show_settings_save_error(error);
        }
        self.refresh_file_syntax(window, cx);
        cx.notify();
    }

    fn import_syntax_resource(&mut self, cx: &mut Context<Self>) {
        let selection = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(self.locale.i18n.tr(MessageId::SyntaxImport, &[]).into()),
        });
        cx.spawn(async move |weak, cx| {
            if let Ok(Ok(Some(paths))) = selection.await {
                let _ = weak.update_in(cx, |view, window, cx| {
                    if view.is_closing() {
                        return;
                    }
                    if let Some(resources) = &view.syntax_settings.resources {
                        resources.update(cx, |resources, cx| {
                            for path in paths {
                                resources.import(path, window, cx);
                            }
                        });
                    }
                });
            }
        })
        .detach();
    }

    pub(in crate::ui) fn render_syntax_page(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let preview = self.syntax_sample(window, cx);
        let weak = cx.weak_entity();
        let selectors = self.settings_dialog.selectors.clone();
        let heading = self.locale.i18n.tr(MessageId::SyntaxHeading, &[]);
        let import = self.locale.i18n.tr(MessageId::SyntaxImport, &[]);
        let reload = self.locale.i18n.tr(MessageId::SyntaxReload, &[]);
        let defaults = self.locale.i18n.tr(MessageId::SyntaxDefault, &[]);
        let labels = [
            self.locale.i18n.tr(MessageId::SyntaxLightTheme, &[]),
            self.locale.i18n.tr(MessageId::SyntaxDarkTheme, &[]),
        ];
        let loading = self.locale.i18n.tr(MessageId::SyntaxLoading, &[]);
        let languages_label = self.locale.i18n.tr(MessageId::SyntaxLanguages, &[]);
        let accepted = self.locale.i18n.tr(MessageId::SyntaxAccepted, &[]);
        let missing_theme = self.locale.i18n.tr(MessageId::SyntaxMissingTheme, &[]);
        let resources = self.syntax_settings.resources.clone();
        let selected = self.syntax_settings.themes.clone();
        let error = self
            .syntax_settings
            .resource_error
            .clone()
            .or(self.syntax_settings.error.clone());
        {
            let tokens = crate::theme::MaterialTokens::current(cx);
            let mut fields = div().v_flex().gap(crate::theme::spacing::SM);
            let mut body = div()
                .id("syntax-settings-panel")
                .test_support()
                .v_flex()
                .gap(crate::theme::spacing::SM)
                .w_full()
                .text_color(tokens.on_surface)
                .child(heading.clone());
            if let Some(resources) = &resources {
                let state = resources.read(cx);
                let registry = state.registry();
                let status = state.status();
                body =
                    body.child(state.directory().display().to_string())
                        .child(if state.loading() {
                            loading.clone()
                        } else {
                            format!(
                                "{accepted}: {} / {}",
                                status.syntax_revision, status.theme_revision
                            )
                        });
                body = body
                    .child(
                        Button::new("syntax-import")
                            .label(import.clone())
                            .on_click({
                                let weak = weak.clone();
                                move |_, _, cx| {
                                    let _ =
                                        weak.update(cx, |view, cx| view.import_syntax_resource(cx));
                                }
                            }),
                    )
                    .child(
                        Button::new("syntax-reload")
                            .label(reload.clone())
                            .on_click({
                                let resources = resources.clone();
                                move |_, window, cx| {
                                    resources
                                        .update(cx, |resources, cx| resources.reload(window, cx))
                                }
                            }),
                    );
                if !status.diagnostics.is_empty() {
                    body = body.child(
                        div()
                            .id("syntax-resource-diagnostics")
                            .test_support()
                            .text_color(tokens.error)
                            .child(
                                status
                                    .diagnostics
                                    .iter()
                                    .map(|diagnostic| {
                                        format!(
                                            "{}: {}",
                                            diagnostic
                                                .path
                                                .as_ref()
                                                .map(|p| p.display().to_string())
                                                .unwrap_or_default(),
                                            diagnostic.message
                                        )
                                    })
                                    .collect::<Vec<_>>()
                                    .join("\n"),
                            ),
                    );
                }
                let themes = registry.themes();
                for (index, selected) in [&selected.light, &selected.dark].into_iter().enumerate() {
                    if let Some(id) = selected
                        && !themes.iter().any(|theme| &theme.id == id)
                    {
                        body = body.child(
                            div()
                                .id(format!("syntax-missing-theme-{index}"))
                                .test_support()
                                .text_color(tokens.error)
                                .child(format!("{missing_theme}: {id}")),
                        );
                    }
                }
                for (dark, label) in [(false, &labels[0]), (true, &labels[1])] {
                    fields = fields.child(label.clone());
                    let entries = std::iter::once((None, defaults.clone()))
                        .chain(
                            themes
                                .iter()
                                .map(|theme| (Some(theme.id.clone()), theme.name.clone())),
                        )
                        .collect::<Vec<_>>();
                    fields = fields.child(super::dialog::syntax_selector(
                        dark,
                        entries,
                        if dark {
                            selected.dark.clone()
                        } else {
                            selected.light.clone()
                        },
                        weak.clone(),
                        selectors[usize::from(dark)].clone(),
                        window,
                        cx,
                    ));
                }
                body = body.child(format!("{languages_label}: {}", registry.languages().len()));
            } else {
                body = body.child(loading.clone());
            }
            if let Some(error) = &error {
                body = body.child(error.clone());
            }
            div()
                .v_flex()
                .gap(crate::theme::spacing::XL)
                .child(fields)
                .child(preview)
                .child(body)
        }
    }
}
