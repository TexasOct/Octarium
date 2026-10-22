//! Background-only navigator registration, rename and retained owner acquisition.
use super::*;
use minipi_app_ui::client::{ClientPreferencesWriter as _, Navigation, NavigationOperation};
use minipi_domain::workspace::*;
use minipi_workspace_ui::navigation::NavigationRenameTarget;

impl NativeStartupResources {
    pub(crate) fn refresh_navigation_view(&mut self) {
        let state = &self.0.writer.metadata;
        self.0.metadata.workspaces = minipi_app_ui::client::StartupWorkspaces {
            projects: state.projects.values().cloned().collect(),
            workspaces: state.workspaces.values().cloned().collect(),
            navigation: Navigation {
                project_order: state.project_order.clone(),
                workspace_order: state.workspace_order.clone(),
                active_workspace: state.active_workspace.clone(),
            },
        };
    }
    fn navigation_registry_command(
        &self,
        command: minipi_api::Command,
        direct: impl FnOnce(
            minipi_backend::workspaces::WorkspaceRegistryAdapter,
        ) -> Result<minipi_api::CommandResult, minipi_api::BackendError>,
    ) -> Result<minipi_api::CommandResult, String> {
        let owner = self.0.owner.as_ref().ok_or("backend owner unavailable")?;
        if let Some(scope) = &self.0.selected {
            let handle = owner
                .0
                .workspace_handle(&scope.workspace)
                .map_err(|e| e.to_string())?;
            let deadline = Instant::now() + Duration::from_secs(5);
            let timeout = "navigation registration acknowledgement timed out";
            let request =
                super::request_wait::admit(|| handle.command(command.clone()), deadline, timeout)?;
            return super::request_wait::wait(request, deadline, timeout);
        }
        direct(owner.0.registry()).map_err(|e| e.to_string())
    }
    fn merge_navigation_registry(&mut self) -> Result<(), String> {
        // The outgoing capture may still be queued. Its dormant membership must
        // be durable before registry definitions replace the local projection.
        self.0
            .writer
            .activated
            .as_ref()
            .ok_or("activated workspace writer unavailable")?
            .flush(Duration::from_secs(5))?;
        let registry = self
            .0
            .owner
            .as_ref()
            .ok_or("backend owner unavailable")?
            .0
            .registry();
        // Snapshot writes update the durable registry without refreshing this
        // adapter's cache. Refresh from that same generation before reading it.
        registry.flush().map_err(|error| error.to_string())?;
        let registry = registry.snapshot();
        let mut candidate = self.0.writer.metadata.clone();
        for p in registry.projects {
            candidate.projects.insert(p.id.clone(), p);
        }
        for w in registry.workspaces {
            candidate.snapshots.entry(w.id.clone()).or_insert_with(|| {
                minipi_backend::workspaces::dock::WorkspaceSnapshot::for_workspace(
                    w.id.clone(),
                    w.project_id.as_path(),
                )
            });
            candidate.workspaces.insert(w.id.clone(), w);
        }
        let mut projects: Vec<_> = candidate
            .projects
            .keys()
            .filter(|id| !candidate.project_order.contains(id))
            .cloned()
            .collect();
        projects.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        candidate.project_order.extend(projects);
        let mut workspaces: Vec<_> = candidate
            .workspaces
            .keys()
            .filter(|id| !candidate.workspace_order.contains(id))
            .cloned()
            .collect();
        workspaces.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        candidate.workspace_order.extend(workspaces);
        candidate.validate().map_err(|e| e.to_string())?;
        self.0.writer.metadata = candidate;
        Ok(())
    }
    pub(crate) fn navigate_retained(
        &mut self,
        operation: NavigationOperation,
    ) -> Result<(), String> {
        // All validation, registry durability and acquisition run away from GPUI.
        let old_ids: std::collections::HashSet<_> =
            self.0.writer.metadata.workspaces.keys().cloned().collect();
        let selected = match operation {
            NavigationOperation::Select(id) => Some(id),
            NavigationOperation::AddProject(path) => {
                let project = crate::project_validation::validate_project_directory(path).run()?;
                let root = project.id.as_path().to_path_buf();
                let name = project.display_name.clone();
                let description = project.description.clone();
                self.navigation_registry_command(
                    minipi_api::Command::RegisterProject {
                        root: root.clone(),
                        display_name: name.clone(),
                        description: description.clone(),
                    },
                    |registry| registry.register_project(root, name, description),
                )?;
                self.merge_navigation_registry()?;
                Some(
                    self.0
                        .writer
                        .metadata
                        .workspace_order
                        .iter()
                        .find(|id| {
                            self.0
                                .writer
                                .metadata
                                .workspaces
                                .get(*id)
                                .is_some_and(|w| w.project_id == project.id)
                        })
                        .ok_or("registered default workspace unavailable")?
                        .clone(),
                )
            }
            NavigationOperation::NewWorkspace(project) => {
                self.merge_navigation_registry()?;
                let mut candidate = self.0.writer.metadata.clone();
                let mut index = 1;
                let name = loop {
                    let name = format!("Workspace {index}");
                    if !candidate
                        .workspaces
                        .values()
                        .any(|w| w.project_id == project && w.name.eq_ignore_ascii_case(&name))
                    {
                        break name;
                    }
                    index += 1;
                };
                let id = candidate
                    .create_workspace(&project, name)
                    .map_err(|e| e.to_string())?;
                let definition = candidate.workspaces[&id].clone();
                self.navigation_registry_command(
                    minipi_api::Command::RegisterWorkspace {
                        definition: definition.clone(),
                    },
                    |registry| registry.register_workspace(definition),
                )?;
                // Adopt the exact admitted definition, including its snapshot and order.
                self.0.writer.metadata = candidate;
                Some(id)
            }
            NavigationOperation::Rename { target, name } => {
                self.merge_navigation_registry()?;
                let mut candidate = self.0.writer.metadata.clone();
                match target {
                    NavigationRenameTarget::Project(id) => {
                        let description = candidate
                            .projects
                            .get(&id)
                            .ok_or("project unavailable")?
                            .description
                            .clone();
                        candidate
                            .update_project(&id, name, description)
                            .map_err(|e| e.to_string())?;
                        let project = candidate.projects[&id].clone();
                        self.navigation_registry_command(
                            minipi_api::Command::UpdateProject {
                                project: project.clone(),
                            },
                            |registry| registry.update_project(project),
                        )?;
                    }
                    NavigationRenameTarget::Workspace(id) => {
                        candidate
                            .rename_workspace(&id, name)
                            .map_err(|e| e.to_string())?;
                        let definition = candidate.workspaces[&id].clone();
                        self.navigation_registry_command(
                            minipi_api::Command::UpdateWorkspace {
                                definition: definition.clone(),
                            },
                            |registry| registry.update_workspace(definition),
                        )?;
                    }
                }
                self.0.writer.metadata = candidate;
                None
            }
        };
        self.merge_navigation_registry()?;
        for id in self
            .0
            .writer
            .metadata
            .workspace_order
            .iter()
            .filter(|id| !old_ids.contains(*id))
        {
            let snapshot = self.0.writer.metadata.snapshots[id].clone();
            self.0
                .writer
                .activated
                .as_mut()
                .ok_or("activated workspace writer unavailable")?
                .schedule_workspace_snapshot(snapshot, vec![])?;
        }
        if let Some(id) = selected {
            self.select_retained_workspace(id)?;
        } else {
            let state = &self.0.writer.metadata;
            self.0.writer.schedule_navigation(Navigation {
                project_order: state.project_order.clone(),
                workspace_order: state.workspace_order.clone(),
                active_workspace: state.active_workspace.clone(),
            })?;
        }
        self.refresh_navigation_view();
        Ok(())
    }
    fn select_retained_workspace(&mut self, id: WorkspaceId) -> Result<(), String> {
        let definition = self
            .0
            .writer
            .metadata
            .workspaces
            .get(&id)
            .ok_or("workspace unavailable")?;
        let root = definition.project_id.as_path().to_path_buf();
        let service = minipi_backend::files::WorkspaceService::for_workspace(&root, id.clone())
            .map_err(|e| e.to_string())?;
        let owner = self.0.owner.as_mut().ok_or("backend owner unavailable")?;
        let workspace = minipi_api::WorkspaceKey {
            backend: owner.0.backend_id().clone(),
            workspace: id.clone(),
        };
        // Reacquiring an existing slot returns its original token/service. No release,
        // stop, rebind, session creation or replacement owner is involved.
        let token = owner
            .0
            .acquire_workspace(workspace.clone())
            .map_err(|e| e.to_string())?;
        let deadline = Instant::now() + Duration::from_secs(5);
        let (binding, handle) = loop {
            match owner.0.poll_workspace(&token).map_err(|e| e.to_string())? {
                minipi_backend::app::WorkspaceAcquirePoll::Ready { binding, handle } => {
                    break (binding, handle);
                }
                minipi_backend::app::WorkspaceAcquirePoll::Failed(error) => {
                    return Err(error.to_string());
                }
                _ if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(2)),
                _ => return Err("workspace acquisition timed out".into()),
            }
        };
        let state = &self.0.writer.metadata;
        self.0.writer.schedule_navigation(Navigation {
            project_order: state.project_order.clone(),
            workspace_order: state.workspace_order.clone(),
            active_workspace: Some(id.clone()),
        })?;
        let session_root = self
            .0
            .metadata
            .session_root_override
            .clone()
            .or_else(|| minipi_pi::history::index::default_session_root(&root))
            .unwrap_or_else(|| root.join(".pi-sessions"));
        self.0.selected = Some(StartupScope {
            workspace: workspace.clone(),
            token: token.clone(),
            binding,
            handle,
            workspace_root: root.clone(),
            session_root,
        });
        self.0.metadata.file_service = Some(service);
        self.0.metadata.restored.insert(
            id.clone(),
            crate::capture::restored_saved(
                &self.0.writer.metadata.snapshots[&id],
                &self.0.writer.metadata,
            ),
        );
        self.1 = Some(NativeSelectedDescriptor {
            workspace,
            token,
            root,
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use minipi_app_ui::client::{NativeWindowResources as _, StartupView as _};
    fn empty() -> (tempfile::TempDir, NativeStartupResources) {
        let dir = tempfile::tempdir().unwrap();
        let resources = NativeStartupResources::new(
            LocalStartup(AppServices::from_config(
                minipi_backend::app::StartupConfig {
                    metadata_path: dir.path().join("metadata.json"),
                    session_root_override: Some(dir.path().join("history")),
                },
            ))
            .resolve(1),
        );
        (dir, resources)
    }
    fn flush(resources: &NativeStartupResources) {
        resources
            .0
            .writer
            .activated
            .as_ref()
            .unwrap()
            .flush(Duration::from_secs(5))
            .unwrap();
    }
    fn session_dock(
        workspace: WorkspaceId,
        root: &std::path::Path,
        session: minipi_domain::SessionId,
    ) -> minipi_backend::workspaces::dock::DockSnapshot {
        use minipi_backend::workspaces::dock::*;
        let mut snapshot = WorkspaceSnapshot::for_workspace(workspace, root);
        snapshot.dock.center.children = vec![PanelSnapshot {
            panel_name: TAB_PANEL_NAME.into(),
            children: vec![encode_panel_snapshot(&WorkspacePanelPayload::Session(
                session,
            ))],
            info: PanelSnapshotInfo::Tabs { active_index: 0 },
        }];
        if let PanelSnapshotInfo::Stack { sizes, .. } = &mut snapshot.dock.center.info {
            *sizes = vec![600.];
        }
        snapshot.dock
    }
    #[test]
    fn navigator_native_rename_preserves_new_session_tabs_before_and_after_snapshot_flush() {
        use minipi_app_ui::client::{
            SessionCapture, WorkspaceCapture, WorkspaceCaptureWriter as _, WorkspaceLayoutCapture,
        };
        for snapshot_flushed in [false, true] {
            let (dir, mut resources) = empty();
            let root = dir.path().join("project");
            std::fs::create_dir(&root).unwrap();
            resources
                .navigate(NavigationOperation::AddProject(root.clone()))
                .unwrap();
            let scope = resources.0.selected.as_ref().unwrap();
            let key = scope.workspace.clone();
            let token = scope.token.clone();
            let summary = resources.register_new_session(&key, &[]).unwrap();
            let dock = session_dock(key.workspace.clone(), &root, summary.id.clone());
            resources
                .0
                .writer
                .schedule_workspace_capture(WorkspaceCapture {
                    layout: WorkspaceLayoutCapture {
                        workspace: key.workspace.clone(),
                        dock: crate::dock_to_gpui(&dock),
                        expanded_paths: vec![],
                        session_width: 330.,
                        session_visible: true,
                        files_width: 290.,
                        files_visible: true,
                    },
                    sessions: vec![SessionCapture {
                        id: summary.id.clone(),
                        summary: summary.clone(),
                        prompt: "draft λ".into(),
                        displayed: None,
                    }],
                })
                .unwrap();
            if snapshot_flushed {
                flush(&resources);
            }
            let registry = resources.0.owner.as_ref().unwrap().0.registry();
            assert!(
                !registry
                    .snapshot()
                    .workspaces
                    .iter()
                    .find(|w| w.id == key.workspace)
                    .unwrap()
                    .session_ids
                    .contains(&summary.id)
            );
            let before = resources.0.writer.metadata.snapshots[&key.workspace].clone();
            resources
                .navigate(NavigationOperation::Rename {
                    target: NavigationRenameTarget::Workspace(key.workspace.clone()),
                    name: "Renamed workset".into(),
                })
                .unwrap();
            assert_eq!(resources.0.selected.as_ref().unwrap().token, token);
            assert_eq!(
                resources.0.writer.metadata.workspaces[&key.workspace].name,
                "Renamed workset"
            );
            assert_eq!(
                resources.0.writer.metadata.snapshots[&key.workspace],
                before
            );
            flush(&resources);
            let adopted = minipi_backend::app::read_adopted_split(
                &UiMetadataStore::new(dir.path().join("metadata.json")),
                &resources.0.drafts,
            )
            .unwrap();
            assert_eq!(
                adopted.published.backend_state.workspaces[&key.workspace].name,
                "Renamed workset"
            );
            assert!(
                adopted.published.backend_state.workspaces[&key.workspace]
                    .session_ids
                    .contains(&summary.id)
            );
            assert_eq!(
                client_view_from_published(&adopted.published).snapshots[&key.workspace],
                before
            );
        }
    }
    #[test]
    fn navigator_native_foreign_session_merge_keeps_local_metadata_unchanged() {
        let (dir, mut resources) = empty();
        let root = dir.path().join("project");
        std::fs::create_dir(&root).unwrap();
        resources
            .navigate(NavigationOperation::AddProject(root.clone()))
            .unwrap();
        let first = resources
            .0
            .selected
            .as_ref()
            .unwrap()
            .workspace
            .workspace
            .clone();
        let project = resources.0.writer.metadata.workspaces[&first]
            .project_id
            .clone();
        resources
            .navigate(NavigationOperation::NewWorkspace(project))
            .unwrap();
        let key = resources.0.selected.as_ref().unwrap().workspace.clone();
        let summary = resources.register_new_session(&key, &[]).unwrap();
        let mut snapshot = resources.0.writer.metadata.snapshots[&key.workspace].clone();
        snapshot.dock = session_dock(key.workspace.clone(), &root, summary.id.clone());
        resources
            .0
            .writer
            .metadata
            .update_snapshot(snapshot)
            .unwrap();
        let registry = resources.0.owner.as_ref().unwrap().0.registry();
        registry.assign_session(&first, summary.id).unwrap();
        let before = resources.0.writer.metadata.clone();
        assert!(
            resources
                .merge_navigation_registry()
                .unwrap_err()
                .contains("ForeignSessionTab")
        );
        assert_eq!(resources.0.writer.metadata, before);
    }
    #[test]
    fn navigator_native_registers_exact_default_then_second_workspace_and_retains_original_service()
    {
        let (dir, mut resources) = empty();
        let project_root = dir.path().join("project");
        std::fs::create_dir(&project_root).unwrap();
        std::fs::write(project_root.join("preserved.txt"), "original").unwrap();
        resources
            .navigate(NavigationOperation::AddProject(project_root.clone()))
            .unwrap();
        let first = resources
            .0
            .selected
            .as_ref()
            .unwrap()
            .workspace
            .workspace
            .clone();
        let first_token = resources.0.selected.as_ref().unwrap().token.clone();
        let first_service = resources.0.selected.as_ref().unwrap().handle.identity();
        let project = resources.workspaces().projects[0].id.clone();
        assert_eq!(
            resources
                .0
                .owner
                .as_ref()
                .unwrap()
                .0
                .registry()
                .snapshot()
                .workspaces[0]
                .id,
            first
        );
        resources
            .navigate(NavigationOperation::NewWorkspace(project.clone()))
            .unwrap();
        let second = resources
            .0
            .selected
            .as_ref()
            .unwrap()
            .workspace
            .workspace
            .clone();
        assert_ne!(first, second);
        assert!(resources.0.writer.metadata.snapshots.contains_key(&second));
        assert_eq!(
            resources.workspaces().navigation.workspace_order,
            vec![first.clone(), second.clone()]
        );
        resources
            .navigate(NavigationOperation::Select(first.clone()))
            .unwrap();
        assert_eq!(resources.0.selected.as_ref().unwrap().token, first_token);
        assert_eq!(
            resources.0.selected.as_ref().unwrap().handle.identity(),
            first_service
        );
        assert_eq!(
            resources
                .0
                .owner
                .as_ref()
                .unwrap()
                .0
                .workspace_tokens()
                .len(),
            2
        );
        resources
            .navigate(NavigationOperation::Rename {
                target: NavigationRenameTarget::Project(project.clone()),
                name: "  Renamed project  ".into(),
            })
            .unwrap();
        resources
            .navigate(NavigationOperation::Rename {
                target: NavigationRenameTarget::Workspace(second.clone()),
                name: "Second workset".into(),
            })
            .unwrap();
        let original = resources.0.writer.metadata.clone();
        assert!(
            resources
                .navigate(NavigationOperation::Rename {
                    target: NavigationRenameTarget::Workspace(first.clone()),
                    name: "Second workset".into()
                })
                .is_err()
        );
        assert_eq!(resources.0.writer.metadata, original);
        flush(&resources);
        let adopted = minipi_backend::app::read_adopted_split(
            &UiMetadataStore::new(dir.path().join("metadata.json")),
            &resources.0.drafts,
        )
        .unwrap();
        assert_eq!(
            adopted.published.backend_state.projects[&project].display_name,
            "Renamed project"
        );
        assert_eq!(
            adopted.published.backend_state.workspaces[&second].name,
            "Second workset"
        );
        let restored = client_view_from_published(&adopted.published);
        assert_eq!(restored.active_workspace, Some(first));
        assert_eq!(
            restored.workspace_order,
            resources.0.writer.metadata.workspace_order
        );
        assert_eq!(restored.snapshots.len(), 2);
        assert_eq!(
            std::fs::read_to_string(project_root.join("preserved.txt")).unwrap(),
            "original"
        );
    }
    #[test]
    fn navigator_native_rejects_non_directory_before_registration_and_missing_selection_keeps_owner()
     {
        let (dir, mut resources) = empty();
        let file = dir.path().join("plain.txt");
        std::fs::write(&file, "keep").unwrap();
        assert!(
            resources
                .navigate(NavigationOperation::AddProject(file))
                .is_err()
        );
        assert!(
            resources
                .navigate(NavigationOperation::Select(
                    WorkspaceId::parse("absent").unwrap()
                ))
                .is_err()
        );
        assert!(resources.0.selected.is_none());
        assert!(
            resources
                .0
                .owner
                .as_ref()
                .unwrap()
                .0
                .registry()
                .snapshot()
                .projects
                .is_empty()
        );
        assert!(resources.workspaces().projects.is_empty());
    }
}

#[cfg(test)]
mod native_menu_controls {
    use super::*;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{AppContext as _, TestAppContext};
    #[track_caller]
    fn persisted(
        cx: &mut gpui_kit::VisualTestContext,
        store: &UiMetadataStore,
        drafts: &DraftStore,
        ready: impl Fn(&UiStateV3) -> bool,
    ) -> UiStateV3 {
        let deadline = Instant::now() + Duration::from_secs(6);
        let mut last_state;
        loop {
            cx.run_until_parked();
            let navigator_ready = cx.update(|window, cx| {
                window.render_frame(cx);
                window.try_find("navigator-ready").is_some()
            });
            match minipi_backend::app::read_adopted_split(store, drafts) {
                Ok(adopted) => {
                    let state = client_view_from_published(&adopted.published);
                    last_state = format!(
                        "workspaces={:?}, active={:?}, navigator_ready={navigator_ready}",
                        state.workspace_order, state.active_workspace
                    );
                    if ready(&state) && navigator_ready {
                        return state;
                    }
                }
                Err(error) => {
                    last_state =
                        format!("store read failed: {error}; navigator_ready={navigator_ready}")
                }
            }
            assert!(
                Instant::now() < deadline,
                "native menu persistence did not settle: {last_state}"
            );
            cx.background_executor
                .advance_clock(Duration::from_millis(4));
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    #[gpui_kit::test]
    fn navigation_real_native_empty_menu_registers_renames_and_selects_original_activated_store(
        cx: &mut TestAppContext,
    ) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            minipi_ui::theme::register_themes(cx);
            cx.set_reduce_motion(true);
        });
        let dir = tempfile::tempdir().unwrap();
        let project_root = dir.path().join("project");
        std::fs::create_dir(&project_root).unwrap();
        let metadata_path = dir.path().join("metadata.json");
        let store = UiMetadataStore::new(metadata_path.clone());
        let drafts = DraftStore::for_metadata_path(&metadata_path);
        let services = AppServices::from_config(minipi_backend::app::StartupConfig {
            metadata_path,
            session_root_override: Some(dir.path().join("history")),
        });
        let (_, cx) = cx.add_window_view(move |window, cx| {
            let placeholder = cx.new(|_| minipi_workspace_ui::navigation::Navigator::default());
            let settings = cx.new(|_| minipi_settings_ui::SettingsView::new(|_, _, _| {}));
            let shell = cx.new(|cx| {
                minipi_shell_ui::ShellView::new(
                    minipi_shell_ui::ShellSlots {
                        navigator: placeholder.clone().into(),
                        center: placeholder.into(),
                        workspace: None,
                    },
                    minipi_app_ui::shell_labels(
                        minipi_domain::settings::locale::SupportedLocale::EnUs,
                    ),
                    cx,
                )
            });
            let root = cx.new(|cx| {
                minipi_app_ui::AppView::<NativeStartupResources, crate::LocalTerminalRuntime>::new(
                    shell,
                    settings,
                    || minipi_domain::settings::locale::SupportedLocale::EnUs,
                    window,
                    cx,
                )
            });
            root.update(cx, |root, cx| {
                root.enable_native(window, cx);
                root.begin_startup(
                    1,
                    crate::native::NativeStartup(LocalStartup(services)),
                    window,
                    cx,
                );
            });
            gpui_kit::component::Root::new(root, window, cx)
        });
        cx.simulate_resize(gpui_kit::size(gpui_kit::px(1400.), gpui_kit::px(1000.)));
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click("add-project", cx);
        });
        cx.cx.simulate_path_prompt_response(|options| {
            assert!(options.directories && !options.files && !options.multiple);
            Some(vec![project_root.clone()])
        });
        let state = persisted(cx, &store, &drafts, |state| {
            state.projects.len() == 1 && state.active_workspace.is_some()
        });
        let project = state.project_order[0].clone();
        let first = state.active_workspace.unwrap();
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(format!("new-workspace-{}", project.as_str()), cx);
        });
        let state = persisted(cx, &store, &drafts, |state| {
            state.workspaces.len() == 2
                && state
                    .active_workspace
                    .as_ref()
                    .is_some_and(|id| id != &first)
        });
        let second = state.active_workspace.unwrap();
        assert_ne!(first, second);
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(format!("workspace-menu-{}", second.as_str()), cx);
            window.render_frame(cx);
            window.within("popup-menu").click(0usize, cx);
            window.render_frame(cx);
            window.input("Native workspace", cx);
            window.click("save-row-rename", cx);
        });
        persisted(cx, &store, &drafts, |state| {
            state.workspaces[&second].name == "Native workspace"
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(format!("project-menu-{}", project.as_str()), cx);
            window.render_frame(cx);
            window.within("popup-menu").click(0usize, cx);
            window.render_frame(cx);
            window.input("Native project", cx);
            window.click("save-row-rename", cx);
        });
        persisted(cx, &store, &drafts, |state| {
            state.projects[&project].display_name == "Native project"
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(first.as_str().to_owned(), cx);
        });
        let state = persisted(cx, &store, &drafts, |state| {
            state.active_workspace.as_ref() == Some(&first)
        });
        assert_eq!(state.workspace_order, vec![first.clone(), second.clone()]);
        assert_eq!(state.snapshots.len(), 2);
        // Delete an already visited hidden workspace while retaining A's foreground.
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(format!("new-workspace-{}", project.as_str()), cx);
        });
        let state = persisted(cx, &store, &drafts, |state| {
            state.workspaces.len() == 3
                && state
                    .active_workspace
                    .as_ref()
                    .is_some_and(|id| id != &first && id != &second)
        });
        let hidden = state.active_workspace.unwrap();
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(first.as_str().to_owned(), cx);
        });
        persisted(cx, &store, &drafts, |state| {
            state.active_workspace.as_ref() == Some(&first)
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(format!("workspace-menu-{}", hidden.as_str()), cx);
            window.render_frame(cx);
            window.within("popup-menu").click(2usize, cx);
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert!(window.find("navigation-remove-confirm").visible());
            window.click("navigation-remove-confirm", cx);
        });
        let state = persisted(cx, &store, &drafts, |state| {
            !state.workspaces.contains_key(&hidden)
                && state.active_workspace.as_ref() == Some(&first)
        });
        assert_eq!(state.workspace_order, vec![first.clone(), second.clone()]);
        assert_eq!(state.snapshots.len(), 2);
        // Selected deletion leaves the same window navigator usable with an empty center.
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(format!("workspace-menu-{}", first.as_str()), cx);
            window.render_frame(cx);
            window.within("popup-menu").click(2usize, cx);
        });
        // Menu actions publish through GPUI's deferred event effects. Observe the
        // next completed frame before using the root's confirmation control.
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert!(window.find("navigation-remove-confirm").visible());
            window.click("navigation-remove-confirm", cx);
        });
        persisted(cx, &store, &drafts, |state| {
            !state.workspaces.contains_key(&first) && state.active_workspace.is_none()
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(second.as_str().to_owned(), cx);
        });
        persisted(cx, &store, &drafts, |state| {
            state.active_workspace.as_ref() == Some(&second)
        });
        // Create another resident, then cascade through selected and hidden UI owners.
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(format!("new-workspace-{}", project.as_str()), cx);
        });
        persisted(cx, &store, &drafts, |state| {
            state.workspaces.len() == 2
                && state
                    .active_workspace
                    .as_ref()
                    .is_some_and(|id| id != &second)
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(format!("project-menu-{}", project.as_str()), cx);
            window.render_frame(cx);
            window.within("popup-menu").click(2usize, cx);
        });
        // Menu actions publish through GPUI's deferred event effects. Observe the
        // next completed frame before using the root's confirmation control.
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert!(window.find("navigation-remove-confirm").visible());
            window.click("navigation-remove-confirm", cx);
        });
        persisted(cx, &store, &drafts, |state| {
            state.projects.is_empty() && state.workspaces.is_empty()
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click("add-project", cx);
        });
        assert!(cx.cx.did_prompt_for_paths());
        cx.cx.simulate_path_prompt_response(|_| None);
        cx.run_until_parked();
    }
}
