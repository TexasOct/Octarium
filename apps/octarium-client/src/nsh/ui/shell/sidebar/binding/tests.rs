use super::*;
use crate::nsh::window::model::{ProjectRow as RegistryProject, Status};

#[test]
fn expanded_empty_project_has_a_scoped_create_row_only_in_project_view() {
    let (snapshot, _) = crate::runtime::rename::tests::model();
    let mut model = Model::from(snapshot);
    let workspace = model.workspaces.pop().unwrap();
    let project = workspace.project_id.clone();
    model.projects.push(RegistryProject {
        id: project.clone(),
        title: workspace.project.clone(),
        version: None,
    });
    let mut binding = Binding::default();
    let rows = binding.rows(&model, Mode::Projects);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].target, Target::Project(project.clone()));
    assert_eq!(rows[1].target, Target::NewWorkspace(project.clone()));
    assert_eq!(rows[1].service, model.registry_service);
    assert!(!rows[1].selected);
    assert!(binding.rows(&model, Mode::Activity).is_empty());

    binding.toggle(&project);
    assert_eq!(binding.rows(&model, Mode::Projects).len(), 1);
    binding.toggle(&project);
    model.workspaces.push(workspace);
    let rows = binding.rows(&model, Mode::Projects);
    assert_eq!(rows.len(), 2);
    assert!(matches!(&rows[1].target, Target::Workspace(id, _) if id == &project));
}

#[test]
fn activity_view_includes_collapsed_workspaces_without_changing_disclosure() {
    let (snapshot, _) = crate::runtime::rename::tests::model();
    let mut model = Model::from(snapshot);
    let primary = model.workspaces[0].clone();
    let mut observed = primary.clone();
    observed.key.workspace = octarium_domain::workspace::WorkspaceId::parse("observed").unwrap();
    model.workspaces.push(observed.clone());
    model.projects.push(RegistryProject {
        id: primary.project_id.clone(),
        title: primary.project.clone(),
        version: None,
    });
    model.server_hostname = Some("remote-host".into());

    let mut binding = Binding::default();
    assert_eq!(binding.rows(&model, Mode::Projects).len(), 3);
    binding.toggle(&primary.project_id);
    assert_eq!(binding.rows(&model, Mode::Projects).len(), 1);
    let rows = binding.rows(&model, Mode::Activity);
    assert_eq!(rows.len(), 2);
    assert!(rows[0].section_start);
    assert!(!rows[1].section_start);
    let summary = rows[0].summary.as_ref().unwrap();
    assert_eq!(
        summary.status,
        octarium_ui_theme::style::StatusLight::Normal,
        "an unreported workspace is normal, not a daemon light"
    );
    assert_eq!(summary.project.as_deref(), Some(primary.project.as_str()));
    assert_eq!(summary.daemon, "remote-host");
    assert_eq!(binding.rows(&model, Mode::Projects).len(), 1);

    model.selected = Some(primary.key.clone());
    model.status = Status::Observing;
    model.service = model.registry_service.clone();
    std::sync::Arc::make_mut(&mut model.member_activity).insert(
        observed.key.clone(),
        octarium_api::observe::summary::WorkspaceActivity {
            activity: octarium_api::observe::summary::Activity::NeedsAttention,
            running: 0,
        },
    );
    let rows = binding.rows(&model, Mode::Activity);
    assert_eq!(
        rows[0].target,
        Target::Workspace(observed.project_id, observed.key)
    );
    assert!(!rows[0].selected);
    assert_eq!(
        rows[0].status(),
        octarium_ui_theme::style::StatusLight::Running
    );
    assert_eq!(
        rows[1].status(),
        octarium_ui_theme::style::StatusLight::Normal
    );
    assert!(rows.iter().all(|row| row.section_start));
}
