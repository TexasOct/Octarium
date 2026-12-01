use std::path::PathBuf;

use octarium_api::{snapshots::SettingsSnapshot, workspace::drafts::WorkspaceDraftAgent};

use super::*;

fn saved_target(project: &std::path::Path, backend: &BackendId) -> WorkspaceDraftTarget {
    WorkspaceDraftTarget {
        backend: backend.clone(),
        project: ProjectId::from_persisted_path(project).unwrap(),
        agent: WorkspaceDraftAgent::Session {
            agent: "saved-agent".into(),
        },
        settings: WorkspaceDraftSettings {
            model: Some(WorkspaceDraftModel {
                provider: "saved-provider".into(),
                id: "saved-model".into(),
            }),
            thinking: Some("saved-thinking".into()),
        },
    }
}

#[test]
fn retarget_drops_the_previous_project_settings_but_keeps_the_agent() {
    let backend = BackendId::parse("backend-a").unwrap();
    let old = saved_target(std::path::Path::new("/old/root"), &backend);
    let next = ProjectId::from_persisted_path(std::path::Path::new("/new/root")).unwrap();
    let moved = retarget(old.clone(), backend.clone(), next.clone());
    assert_eq!(moved.project, next);
    assert_eq!(moved.agent, old.agent);
    assert_eq!(moved.settings, WorkspaceDraftSettings::default());
    // Re-choosing the same project keeps everything.
    assert_eq!(retarget(old.clone(), backend, old.project.clone()), old);
}

#[test]
fn draft_catalog_uses_the_exact_model_name_and_its_own_thinking_levels() {
    use octarium_api::{
        commands::{ModelChoice, ThinkingChoice},
        snapshots::{ModelOption, ProjectAgentSettings},
    };

    let backend = BackendId::parse("backend-a").unwrap();
    let target = saved_target(std::path::Path::new("/saved/root"), &backend);
    let model = |provider, name, level: &str| ModelOption {
        identity: ModelChoice::new(provider, "saved-model"),
        name,
        reasoning: true,
        context_window: None,
        levels: vec![ThinkingChoice(level.into())],
        supports_image_input: false,
    };
    let settings = SettingsSnapshot {
        models: vec![
            model("another-provider", "Other model".into(), "low"),
            model("saved-provider", "Catalog display name".into(), "high"),
        ],
        levels: vec![ThinkingChoice("low".into())],
        ..SettingsSnapshot::default()
    };
    let levels = thinking_levels(&settings, Some(&target));
    assert_eq!(levels, [ThinkingChoice("high".into())]);
    assert_eq!(levels[0].display_label(), "High");
    let discovery = Discovery::Ready(Rc::new(ProjectAgentSettings::new(
        Vec::new(),
        "saved-agent",
        settings,
    )));
    assert_eq!(
        model_value(&discovery, Some(&target)).as_deref(),
        Some("Catalog display name")
    );
}

#[test]
fn first_send_checks_image_input_for_the_exact_confirmed_provider_and_model() {
    use octarium_api::{
        commands::ModelChoice,
        snapshots::{AgentOption, ModelOption},
    };
    let backend = BackendId::parse("backend-a").unwrap();
    let service = ServiceId {
        backend: backend.clone(),
        epoch: 9,
    };
    let mut target = saved_target(std::path::Path::new("/saved/root"), &backend);
    target.agent = WorkspaceDraftAgent::Session {
        agent: "codex".into(),
    };
    target.settings.thinking = None;
    let scope = (42, service.clone());
    let confirmed = (
        42,
        service,
        target.project.clone(),
        Some("codex".to_owned()),
    );
    let model = |provider, supports_image_input| ModelOption {
        identity: ModelChoice::new(provider, "saved-model"),
        name: "Same model ID".into(),
        reasoning: false,
        context_window: None,
        levels: Vec::new(),
        supports_image_input,
    };
    let discovery = Discovery::Ready(Rc::new(ProjectAgentSettings::new(
        vec![AgentOption::new("codex", "Codex", true, None)],
        "codex",
        SettingsSnapshot {
            models: vec![
                model("saved-provider", false),
                model("image-provider", true),
            ],
            ..SettingsSnapshot::default()
        },
    )));
    let check = |target: &WorkspaceDraftTarget, images| {
        first_send::confirmed_target(target, &scope, Some(&confirmed), &discovery, images).is_some()
    };
    assert!(check(&target, false));
    assert!(!check(&target, true));
    target.settings.model.as_mut().unwrap().provider = "image-provider".into();
    assert!(check(&target, true));
    assert!(first_send::confirmed_target(&target, &scope, None, &discovery, true).is_none());
}

#[test]
fn an_acp_draft_offers_each_models_own_opaque_thinking_levels() {
    use nsh_core::element::reactive::{Runtime, create_root};
    use octarium_api::{
        commands::{ModelChoice, ThinkingChoice},
        snapshots::{ModelOption, ProjectAgentSettings},
    };

    let runtime = Runtime::default();
    let _entered = runtime.enter();
    let (_owner, levels) = create_root(|| {
        let backend = BackendId::parse("draft-acp").unwrap();
        let mut target = saved_target(std::path::Path::new("/saved/acp"), &backend);
        target.agent = WorkspaceDraftAgent::Session {
            agent: "agy".into(),
        };
        target.settings.model = Some(WorkspaceDraftModel {
            provider: "agy".into(),
            id: "model-a".into(),
        });
        target.settings.thinking = None;
        let target_signal = signal_with(Some(target), SignalEquals::Never);
        let model = |id: &str, levels: Vec<&str>| ModelOption {
            identity: ModelChoice::new("agy", id),
            name: id.into(),
            reasoning: true,
            context_window: None,
            levels: levels
                .into_iter()
                .map(|level| ThinkingChoice(level.into()))
                .collect(),
            supports_image_input: false,
        };
        // ACP advertises a thinking list per model, with its own opaque values.
        let settings = SettingsSnapshot {
            models: vec![
                model("model-a", vec!["balanced", "deep"]),
                model("model-b", vec!["quick"]),
            ],
            ..SettingsSnapshot::default()
        };
        let discovery = signal_with(
            Discovery::Ready(Rc::new(ProjectAgentSettings::new(
                Vec::new(),
                "agy",
                settings,
            ))),
            SignalEquals::Never,
        );
        let state = ChoiceState {
            target: target_signal,
            save_error: SaveFeedback {
                revision: signal(0),
                error: signal(None),
            },
            dirty: signal(false),
        };
        let first: Vec<_> = thinking_choices(discovery, &state)
            .iter()
            .map(|choice| (choice.label.clone(), (choice.enabled)()))
            .collect();
        target_signal.update(|target| {
            target.as_mut().unwrap().settings.model = Some(WorkspaceDraftModel {
                provider: "agy".into(),
                id: "model-b".into(),
            });
        });
        let second: Vec<_> = thinking_choices(discovery, &state)
            .iter()
            .map(|choice| choice.label.clone())
            .collect();
        (first, second)
    });
    assert_eq!(
        levels.0,
        [("balanced".to_string(), true), ("deep".to_string(), true)],
        "an advertised opaque level is pickable, not disabled for lacking a canonical name"
    );
    assert_eq!(
        levels.1,
        ["quick"],
        "switching model replaces the levels with that model's own list"
    );
}

#[test]
fn first_session_title_is_usable_as_a_workspace_name() {
    assert_eq!(
        first_send::initial_title("  修复终端圆角\n\t并验证  "),
        "修复终端圆角 并验证"
    );
    assert_eq!(first_send::initial_title("  "), "Untitled session");
    let title = first_send::initial_title(&"界".repeat(100));
    assert!(!title.is_empty());
    assert!(title.len() <= 232);
}

#[test]
fn settled_settings_keep_pickers_ready_on_unrelated_model_publications() {
    use std::sync::{Arc, Mutex};

    use nsh_core::element::reactive::{Runtime, create_root};
    use octarium_api::snapshots::AgentOption;

    let runtime = Runtime::default();
    let _entered = runtime.enter();
    let (owner, verify) = create_root(|| {
        let backend = BackendId::parse("draft-settings").unwrap();
        let service = ServiceId {
            backend: backend.clone(),
            epoch: 1,
        };
        let project = ProjectId::from_persisted_path(std::path::Path::new("/saved/root")).unwrap();
        let selected = signal(Some((backend.clone(), project.clone())));
        let target = signal_with(None, SignalEquals::Never);
        let mut current = crate::nsh::window::model::Model::connecting(42);
        current.connected = true;
        current.registry_request = Some(42);
        current.registry_service = Some(service.clone());
        current.projects.push(ProjectRow {
            archived: false,
            version: None,
            id: project,
            title: "Saved".into(),
        });
        let model = signal_with(current, SignalEquals::Never);
        let discovery = signal_with(Discovery::Idle, SignalEquals::Never);
        let confirmed = signal(None::<SettingsRequest>);
        let requests = Rc::new(RefCell::new(Vec::new()));
        let log = requests.clone();
        let poll = batch(|| {
            super::discovery::install(
                model,
                selected,
                target,
                discovery,
                confirmed,
                SaveFeedback {
                    revision: signal(0),
                    error: signal(None),
                },
                move |key| {
                    let slot = Arc::new(Mutex::new(None));
                    log.borrow_mut().push((key, slot.clone()));
                    Ok(slot)
                },
            )
        });
        move || {
            let reply = |index: usize| {
                let ((request, service, project, agent), slot) = requests.borrow()[index].clone();
                let selected = agent.clone().unwrap_or_else(|| "default-agent".into());
                *slot.lock().unwrap() = Some(DraftSettingsReceipt {
                    backend: service.backend.clone(),
                    service,
                    request,
                    project: project.as_path().to_path_buf(),
                    agent,
                    result: Ok(ProjectAgentSettings::new(
                        vec![AgentOption::new(&selected, &selected, true, None)],
                        selected,
                        SettingsSnapshot::default(),
                    )),
                });
            };
            assert_eq!(requests.borrow().len(), 1);
            assert_eq!(requests.borrow()[0].0.3, None);
            reply(0);
            poll();
            assert!(discovery.with(|state| matches!(state, Discovery::Ready(_))));
            assert_eq!(confirmed.get().unwrap().3.as_deref(), Some("default-agent"));
            assert_eq!(
                requests.borrow().len(),
                1,
                "the default agent is already confirmed"
            );
            for i in 0..3 {
                model.update(|model| model.error = Some(format!("unrelated {i}")));
                target.update(|target| {
                    target.as_mut().unwrap().settings.thinking = Some(format!("level {i}"))
                });
                assert!(discovery.with(|state| matches!(state, Discovery::Ready(_))));
            }
            assert_eq!(requests.borrow().len(), 1);

            target.update(|target| {
                target.as_mut().unwrap().agent = WorkspaceDraftAgent::Session {
                    agent: "new-agent".into(),
                }
            });
            assert!(discovery.with(|state| matches!(state, Discovery::Loading)));
            assert_eq!(requests.borrow().len(), 2);
            // A reconnect retires in-flight discovery, even with the same project and agent.
            model.update(|model| model.registry_service.as_mut().unwrap().epoch += 1);
            assert_eq!(requests.borrow().len(), 3);
            reply(1);
            poll();
            assert!(discovery.with(|state| matches!(state, Discovery::Loading)));
            reply(2);
            poll();
            assert!(discovery.with(|state| matches!(state, Discovery::Ready(_))));
            assert_eq!(confirmed.get().unwrap().1.epoch, 2);
        }
    });
    verify();
    owner.dispose();
}

#[test]
fn settings_receipt_rejects_a_reconnected_service() {
    let backend = BackendId::parse("backend-a").unwrap();
    let service = ServiceId {
        backend: backend.clone(),
        epoch: 9,
    };
    let project = PathBuf::from("/saved/root");
    let receipt = DraftSettingsReceipt {
        backend: backend.clone(),
        service: service.clone(),
        request: 42,
        project: project.clone(),
        agent: Some("worker".into()),
        result: Ok(ProjectAgentSettings::new(
            vec![],
            String::from("worker"),
            SettingsSnapshot::default(),
        )),
    };
    assert!(receipt_matches(
        &receipt,
        true,
        42,
        Some(42),
        Some(&service),
        std::slice::from_ref(&ProjectRow {
            archived: false,
            version: None,
            id: ProjectId::from_persisted_path(&project).unwrap(),
            title: "Saved".into(),
        }),
    ));
    let reconnected = ServiceId { backend, epoch: 10 };
    assert!(!receipt_matches(
        &receipt,
        true,
        42,
        Some(42),
        Some(&reconnected),
        &[],
    ));
    assert!(!receipt_matches(
        &receipt,
        true,
        43,
        Some(43),
        Some(&service),
        &[],
    ));
}
