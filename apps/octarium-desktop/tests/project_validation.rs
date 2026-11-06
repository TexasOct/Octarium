use octarium_desktop::project_validation::validate_project_directory;
use octarium_domain::workspace::ProjectId;
use octarium_store::workspaces::registry::ProjectIdExt as _;

#[test]
fn background_validation_preserves_canonical_identity_unicode_name_and_description() {
    let dir = tempfile::tempdir().unwrap();
    let chosen = dir.path().join(" project λ ");
    // Build before creation to prove admission does not access the filesystem.
    let job = validate_project_directory(chosen.clone());
    std::fs::create_dir(&chosen).unwrap();
    let project = std::thread::spawn(move || job.run())
        .join()
        .unwrap()
        .unwrap();
    assert_eq!(
        project.id,
        ProjectId::from_canonical_root(&chosen.canonicalize().unwrap()).unwrap()
    );
    assert_eq!(project.display_name, "project λ");
    assert_eq!(project.description, None);
}

#[test]
fn background_validation_reports_original_file_and_missing_path_errors() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("file");
    std::fs::write(&file, "data").unwrap();
    assert_eq!(
        std::thread::spawn(move || validate_project_directory(file).run())
            .join()
            .unwrap()
            .unwrap_err(),
        "selected path is not a directory"
    );
    let missing = dir.path().join("missing");
    let original = std::fs::canonicalize(&missing).unwrap_err().to_string();
    assert_eq!(
        std::thread::spawn(move || validate_project_directory(missing).run())
            .join()
            .unwrap()
            .unwrap_err(),
        original
    );
}

#[cfg(unix)]
#[test]
fn background_validation_uses_symlink_target_identity_and_name() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("target");
    std::fs::create_dir(&target).unwrap();
    let alias = dir.path().join("alias");
    std::os::unix::fs::symlink(&target, &alias).unwrap();
    let project = std::thread::spawn(move || validate_project_directory(alias).run())
        .join()
        .unwrap()
        .unwrap();
    assert_eq!(
        project.id,
        ProjectId::from_canonical_root(&target.canonicalize().unwrap()).unwrap()
    );
    assert_eq!(project.display_name, "target");
}
