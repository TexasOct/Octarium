use super::*;
use crate::nsh::window::model::{ProjectRow as RegistryProject, Status};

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
    assert_eq!(summary.activity, Activity::Unobserved);
    assert_eq!(summary.project.as_deref(), Some(primary.project.as_str()));
    assert_eq!(summary.daemon, "remote-host");
    assert_eq!(binding.rows(&model, Mode::Projects).len(), 1);

    model.selected = Some(observed.key.clone());
    model.status = Status::Observing;
    model.service = model.registry_service.clone();
    let rows = binding.rows(&model, Mode::Activity);
    assert_eq!(
        rows[0].target,
        Target::Workspace(observed.project_id, observed.key)
    );
    assert_eq!(rows[0].activity(), Activity::Quiet);
    assert_eq!(rows[1].activity(), Activity::Unobserved);
    assert!(rows.iter().all(|row| row.section_start));
}
