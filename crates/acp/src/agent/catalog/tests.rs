use super::*;

#[cfg(unix)]
#[test]
fn registered_process_pins_physical_storage_when_home_alias_is_retargeted() {
    let tmp = tempfile::tempdir().unwrap();
    let a = tmp.path().join("a");
    let b = tmp.path().join("b");
    let alias = tmp.path().join("home");
    std::fs::create_dir_all(&a).unwrap();
    std::fs::create_dir_all(&b).unwrap();
    std::os::unix::fs::symlink(&a, &alias).unwrap();
    let config = AcpAgentConfig::new("/bin/sh").env("CODEX_HOME", alias.to_str().unwrap());
    let catalog = Catalog::new(config.clone());
    let workspace = tmp.path().canonicalize().unwrap();
    let identity = catalog.identity(&workspace, "remote").unwrap();
    std::fs::remove_file(&alias).unwrap();
    std::os::unix::fs::symlink(&b, &alias).unwrap();
    assert_eq!(
        catalog.decode(&identity.locator).unwrap(),
        (workspace, "remote".into())
    );
    assert_eq!(
        catalog.process_config().unwrap().environment()["CODEX_HOME"],
        a.canonicalize().unwrap().to_str().unwrap()
    );
    assert!(
        Catalog::new(config).decode(&identity.locator).is_err(),
        "new registration under a different physical store cannot reuse the old locator"
    );
}

#[cfg(unix)]
#[test]
fn absent_store_pins_existing_ancestors_and_foreign_authority_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let physical = tmp.path().join("physical");
    let alias = tmp.path().join("alias");
    std::fs::create_dir_all(&physical).unwrap();
    std::os::unix::fs::symlink(&physical, &alias).unwrap();
    let config = AcpAgentConfig::new("/bin/sh")
        .env("CODEX_HOME", alias.join("not-created").to_str().unwrap());
    let catalog = Catalog::new(config.clone());
    let expected = physical.canonicalize().unwrap().join("not-created");
    assert_eq!(
        catalog.process_config().unwrap().environment()["CODEX_HOME"],
        expected.to_str().unwrap()
    );
    let workspace = tmp.path().canonicalize().unwrap();
    let identity = catalog.identity(&workspace, "remote").unwrap();
    assert_eq!(
        Catalog::new(config).decode(&identity.locator).unwrap(),
        (workspace.clone(), "remote".into())
    );
    let foreign = Catalog::new(
        AcpAgentConfig::new("/bin/sh")
            .env("CODEX_HOME", tmp.path().join("other").to_str().unwrap()),
    );
    assert!(foreign.decode(&identity.locator).is_err());
    let mut altered = identity;
    altered.authority = Some(tmp.path().join("foreign"));
    assert!(catalog.validate_identity(&altered).is_err());
    assert_eq!(
        catalog.identity(&workspace, "remote").unwrap().session_id.0,
        "remote"
    );
}
