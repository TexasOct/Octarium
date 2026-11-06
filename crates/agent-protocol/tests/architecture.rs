//! These checks inspect Cargo's resolved workspace declarations, excluding dev edges.
use std::{
    collections::{HashMap, HashSet},
    process::Command,
};

#[test]
fn backend_and_ui_production_dependency_graphs_exclude_concrete_adapters() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = Command::new(env!("CARGO"))
        .current_dir(&root)
        .args(["metadata", "--no-deps", "--format-version=1", "--offline"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let metadata: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let packages: HashMap<_, _> = metadata["packages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|package| (package["name"].as_str().unwrap(), package))
        .collect();
    for name in packages.keys().filter(|name| {
        **name == "octarium-host"
            || **name == "octarium-service"
            || **name == "octarium-agent-protocol"
            || **name == "octarium-domain"
            || **name == "octarium-test-support"
            || name.starts_with("octarium-ui-")
    }) {
        let mut pending = vec![*name];
        let mut seen = HashSet::new();
        while let Some(current) = pending.pop() {
            if !seen.insert(current) {
                continue;
            }
            assert!(
                !matches!(current, "octarium-pi" | "octarium-codex"),
                "{name} has a production path to concrete adapter {current}"
            );
            if let Some(package) = packages.get(current) {
                for dependency in package["dependencies"].as_array().unwrap() {
                    if dependency["kind"].as_str() != Some("dev") {
                        pending.push(dependency["name"].as_str().unwrap());
                    }
                }
            }
        }
    }
    let routing =
        std::fs::read_to_string(root.join("crates/sessions/src/resource/routing.rs")).unwrap();
    assert!(!routing.contains("apply_pi_event"));
    assert!(!routing.contains("Into<RuntimeEvent>"));
}
