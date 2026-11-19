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
fn image_attachments_require_a_base64_data_url() {
    assert!(image_attachment("data:image/png;base64,AQID", "pasted").is_some());
    assert!(image_attachment("data:image/png;base64,", "pasted").is_none());
    assert!(image_attachment("https://example.test/a.png", "pasted").is_none());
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
