use std::{collections::BTreeSet, fs, path::Path};

// The component package directory does not follow the `octarium-` prefix strip,
// so every manifest this file reads maps through here explicitly.
fn member_dir(member: &str) -> &str {
    match member {
        "octarium-component" => "ui-component",
        other => other.strip_prefix("octarium-").unwrap_or(other),
    }
}

/// Guard this crate's direct production declarations. The acceptance metadata
/// receipt separately checks Cargo's resolved names/versions; dev-only backend
/// fixtures do not expand the framework's production boundary.
#[test]
fn framework_declares_only_shared_production_layers() {
    let allowed = BTreeSet::from([
        "gpui-kit",
        "octarium-component",
        "octarium-domain",
        "octarium-ui-theme",
        "serde_json",
    ]);
    let mut declared = BTreeSet::new();
    let mut section = "";
    for line in include_str!("../Cargo.toml").lines().map(str::trim) {
        if line.starts_with('[') {
            section = line.trim_start_matches('[').trim_end_matches(']');
            if !section.contains("dev-dependencies")
                && let Some((_, package)) = section.split_once("dependencies.")
            {
                declared.insert(package.trim_matches('"'));
            }
            continue;
        }
        if (section == "dependencies"
            || section == "build-dependencies"
            || section.ends_with(".dependencies")
            || section.ends_with(".build-dependencies"))
            && !section.contains("dev-dependencies")
            && let Some((key, _)) = line.split_once('=')
        {
            declared.insert(key.trim().split('.').next().unwrap().trim_matches('"'));
        }
    }
    assert!(
        declared.is_subset(&allowed),
        "production dependencies outside shared layers: {:?}",
        declared.difference(&allowed).collect::<Vec<_>>()
    );
}

// This is a declaration check, not a Cargo resolver. Keep it fail-closed for
// aliases and multiline values: a manifest syntax expansion needs an explicit
// test update, rather than silently hiding a new dependency edge.
fn production_dependencies(manifest: &str) -> BTreeSet<String> {
    let mut section = "";
    let mut dependencies = BTreeSet::new();
    for line in manifest.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            section = line.trim_start_matches('[').trim_end_matches(']');
            assert!(
                !section.contains("dependencies."),
                "dependency subtables need reviewed parsing: {section}"
            );
            continue;
        }
        let production = section == "dependencies"
            || section == "build-dependencies"
            || section.ends_with(".dependencies")
            || section.ends_with(".build-dependencies");
        if !production {
            continue;
        }
        let (key, value) = line.split_once('=').expect("dependency declaration");
        assert!(
            !value.contains("package") && !value.trim_end().ends_with(['{', ',']),
            "aliased/multiline dependency needs reviewed parsing: {line}"
        );
        dependencies.insert(
            key.trim()
                .trim_matches('"')
                .split('.')
                .next()
                .unwrap()
                .into(),
        );
    }
    dependencies
}

#[test]
fn shared_production_paths_cannot_point_back_to_framework_or_features() {
    // Follow the current local production closure, including octarium-ui-syntax
    // behind shared UI. Dev-only backend fixtures intentionally stay outside.
    let owners: &[(&str, &[&str])] = &[
        (
            "octarium-ui-framework",
            &[
                "gpui-kit",
                "octarium-component",
                "octarium-domain",
                "octarium-ui-theme",
                "serde_json",
            ],
        ),
        (
            "octarium-ui-theme",
            &["gpui-kit", "octarium-domain", "serde", "serde_json"],
        ),
        ("octarium-component", &["gpui-kit", "octarium-ui-theme"]),
        ("octarium-domain", &["serde", "serde_json"]),
        ("octarium-ui-syntax", &["gpui-kit", "syntect"]),
    ];
    for (owner, allowed) in owners {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join(member_dir(owner))
            .join("Cargo.toml");
        let manifest = fs::read_to_string(&path).unwrap();
        let declared = production_dependencies(&manifest);
        let allowed: BTreeSet<_> = allowed.iter().map(|name| name.to_string()).collect();
        assert!(
            declared.is_subset(&allowed),
            "{} introduces a reverse or unreviewed production edge: {:?}",
            path.display(),
            declared.difference(&allowed).collect::<Vec<_>>()
        );
    }
}

#[test]
fn declaration_guard_includes_target_and_build_edges_but_excludes_dev_fixtures() {
    let declarations = production_dependencies(
        r#"
[dependencies]
octarium-ui.workspace = true
[build-dependencies]
octarium-domain.workspace = true
[target.'cfg(unix)'.dependencies]
octarium-ui-sessions.workspace = true
[target.'cfg(windows)'.build-dependencies]
octarium-ui-app.workspace = true
[dev-dependencies]
octarium-host.workspace = true
[target.'cfg(unix)'.dev-dependencies]
octarium-ui-terminal.workspace = true
"#,
    );
    assert_eq!(
        declarations,
        BTreeSet::from([
            "octarium-ui".into(),
            "octarium-domain".into(),
            "octarium-ui-sessions".into(),
            "octarium-ui-app".into(),
        ])
    );
    for hidden in [
        "[dependencies]\nshared = { package = \"octarium-ui-sessions\", version = \"*\" }",
        "[dependencies.shared]\npackage = \"octarium-ui-sessions\"",
        "[dependencies]\nshared = {\npackage = \"octarium-ui-sessions\"\n}",
    ] {
        assert!(std::panic::catch_unwind(|| production_dependencies(hidden)).is_err());
    }
}
