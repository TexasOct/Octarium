use super::*;
use crate::agent::TEST_PRODUCT;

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
    let catalog = Catalog::new(TEST_PRODUCT, config.clone());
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
        Catalog::new(TEST_PRODUCT, config)
            .decode(&identity.locator)
            .is_err(),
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
    let catalog = Catalog::new(TEST_PRODUCT, config.clone());
    let expected = physical.canonicalize().unwrap().join("not-created");
    assert_eq!(
        catalog.process_config().unwrap().environment()["CODEX_HOME"],
        expected.to_str().unwrap()
    );
    let workspace = tmp.path().canonicalize().unwrap();
    let identity = catalog.identity(&workspace, "remote").unwrap();
    assert_eq!(
        Catalog::new(TEST_PRODUCT, config)
            .decode(&identity.locator)
            .unwrap(),
        (workspace.clone(), "remote".into())
    );
    let foreign = Catalog::new(
        TEST_PRODUCT,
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

#[cfg(unix)]
#[test]
fn products_keep_separate_namespaces_storage_and_discovery_authority() {
    let tmp = tempfile::tempdir().unwrap();
    let workspace = tmp.path().canonicalize().unwrap();
    let antigravity = Catalog::new(
        Product::new("agy", ".gemini/antigravity-cli", None, &["PATH", "HOME"]),
        AcpAgentConfig::new("/bin/sh"),
    );
    let codex = Catalog::new(TEST_PRODUCT, AcpAgentConfig::new("/bin/sh"));
    let codex_identity = codex.identity(&workspace, "remote").unwrap();
    assert!(matches!(
        &codex_identity.locator,
        NativeSessionRef::Opaque { namespace, .. } if namespace == "codex-acp"
    ));
    assert!(antigravity.decode(&codex_identity.locator).is_err());
    assert!(
        antigravity
            .storage_root(&workspace)
            .unwrap()
            .ends_with("agy")
    );
    let antigravity_identity = antigravity.identity(&workspace, "remote").unwrap();
    assert!(matches!(
        &antigravity_identity.locator,
        NativeSessionRef::Opaque { namespace, .. } if namespace == "agy"
    ));
    assert!(codex.decode(&antigravity_identity.locator).is_err());
}

#[cfg(unix)]
#[test]
fn a_product_without_a_relocation_variable_derives_its_store_from_home() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let antigravity = Catalog::new(
        Product::new("agy", ".gemini/antigravity-cli", None, &["PATH", "HOME"]),
        AcpAgentConfig::new("/bin/sh").env("HOME", home.to_str().unwrap()),
    );
    let workspace = tmp.path().canonicalize().unwrap();
    let identity = antigravity.identity(&workspace, "remote").unwrap();
    assert_eq!(
        identity.authority,
        Some(home.canonicalize().unwrap().join(".gemini/antigravity-cli"))
    );
    let config = antigravity.process_config().unwrap();
    assert!(!config.environment().contains_key("CODEX_HOME"));
    assert_eq!(config.environment()["HOME"], home.to_str().unwrap());
}

#[test]
fn a_model_without_an_advertised_thinking_list_is_stated_as_off() {
    // Antigravity lists Claude and observer models beside its Gemini models, and
    // only some of them carry a `thought_level` option. A model without one is
    // `off`, never an empty list with a default outside it.
    let inventory = Inventory {
        response: serde_json::from_value(serde_json::json!({
            "sessionId": "probe",
            "configOptions": [{
                "id": "opaque-model", "name": "Model", "category": "model", "type": "select",
                "currentValue": "sonnet",
                "options": [
                    {"value": "sonnet", "name": "Sonnet"},
                    {"value": "gemini", "name": "Gemini"}
                ]
            }]
        }))
        .unwrap(),
        levels: vec![("gemini".into(), vec![ThinkingLevel::from("high")])],
    };
    let catalog = catalog_from("agy", &inventory);
    let sonnet = ModelIdentity::new("agy", "sonnet");
    let capability = catalog.capabilities_of(&sonnet).expect("sonnet entry");
    assert_eq!(capability.levels, [ThinkingLevel::Off]);
    assert_eq!(capability.default_thinking, ThinkingLevel::Off);
    assert_eq!(capability.continuation_thinking, ThinkingLevel::Off);
    assert!(!catalog.model(&sonnet).unwrap().reasoning);
    let gemini = ModelIdentity::new("agy", "gemini");
    let capability = catalog.capabilities_of(&gemini).expect("gemini entry");
    assert_eq!(capability.levels, [ThinkingLevel::from("high")]);
    assert_eq!(capability.default_thinking, ThinkingLevel::from("high"));
    assert!(catalog.model(&gemini).unwrap().reasoning);
    assert_eq!(
        catalog
            .default
            .model
            .as_ref()
            .map(|model| model.id.as_str()),
        Some("sonnet")
    );
    assert_eq!(catalog.default.thinking, None);
}
