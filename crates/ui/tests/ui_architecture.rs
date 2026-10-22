//! Source-level guardrails for the UI extraction. These tests use only std so
//! the hierarchy can be checked without compiling or launching GPUI.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

const UI_CRATES: &[&str] = &[
    "minipi-ui",
    "minipi-text-ui",
    "minipi-terminal-ui",
    "minipi-shell-ui",
    "minipi-sessions-ui",
    "minipi-workspace-ui",
    "minipi-files-ui",
    "minipi-settings-ui",
    "minipi-subagents-ui",
    "minipi-app-ui",
    "minipi-syntax",
];

fn member_source(member: &str, relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(member.strip_prefix("minipi-").unwrap_or(member))
        .join("src")
        .join(relative)
}

fn source(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

// Remove comments and quoted text before looking for Rust identifiers. In
// particular, old module names in migration comments must not trigger checks.
fn code_only(input: &str) -> String {
    masked_source(input, true)
}

fn masked_source(input: &str, mask_strings: bool) -> String {
    let bytes = input.as_bytes();
    let mut output = bytes.to_vec();
    let mut i = 0;
    while i < bytes.len() {
        let start = i;
        let mut mask = true;
        if bytes[i..].starts_with(b"//") {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
        } else if bytes[i..].starts_with(b"/*") {
            i += 2;
            let mut depth = 1;
            while i < bytes.len() && depth > 0 {
                if bytes[i..].starts_with(b"/*") {
                    depth += 1;
                    i += 2;
                } else if bytes[i..].starts_with(b"*/") {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
        } else if bytes[i] == b'"' {
            mask = mask_strings;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(bytes.len());
                } else if bytes[i] == b'"' {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
        } else if bytes[i] == b'r' {
            let mut hashes = i + 1;
            while hashes < bytes.len() && bytes[hashes] == b'#' {
                hashes += 1;
            }
            if hashes < bytes.len() && bytes[hashes] == b'"' {
                mask = mask_strings;
                i = hashes + 1;
                while i < bytes.len() {
                    if bytes[i] == b'"'
                        && bytes.get(i + 1..i + 1 + hashes - start - 1)
                            == Some(&bytes[start + 1..hashes])
                    {
                        i += 1 + hashes - start - 1;
                        break;
                    }
                    i += 1;
                }
            } else {
                i += 1;
                continue;
            }
        } else {
            i += 1;
            continue;
        }
        if !mask {
            continue;
        }
        for byte in &mut output[start..i] {
            if *byte != b'\n' {
                *byte = b' ';
            }
        }
    }
    String::from_utf8(output).expect("valid UTF-8 Rust source")
}

fn tokens(input: &str) -> Vec<String> {
    let mut result = Vec::new();
    let mut word = String::new();
    for ch in code_only(input).chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            word.push(ch);
        } else {
            if !word.is_empty() {
                result.push(std::mem::take(&mut word));
            }
            if !ch.is_whitespace() {
                result.push(ch.to_string());
            }
        }
    }
    if !word.is_empty() {
        result.push(word);
    }
    result
}

fn has_sequence(tokens: &[String], expected: &[&str]) -> bool {
    tokens.windows(expected.len()).any(|window| {
        window
            .iter()
            .map(String::as_str)
            .eq(expected.iter().copied())
    })
}

fn service_dependencies_are_ui_neutral(input: &str) -> bool {
    let words = tokens(input);
    if words.iter().any(|word| {
        [
            "gpui",
            "gpui_kit",
            "gpui_component",
            "gpui_base",
            "gpui_pre",
        ]
        .contains(&word.as_str())
    }) || has_sequence(&words, &["ui", ":", ":"])
        || has_sequence(&words, &["mod", "ui"])
    {
        return false;
    }
    // Grouped and aliased imports can refer to UI without an `ui::` path.
    !words.iter().enumerate().any(|(index, word)| {
        word == "use"
            && words[index + 1..]
                .iter()
                .take_while(|word| word.as_str() != ";")
                .any(|word| word == "ui")
    })
}

fn exposes_open_app(words: &[String]) -> bool {
    exposes_public_entry(words, "open_app")
}

fn exposes_public_entry(words: &[String], name: &str) -> bool {
    if has_sequence(words, &["pub", "fn", name]) {
        return true;
    }
    words.windows(2).enumerate().any(|(index, window)| {
        if window[0] != "pub" || window[1] != "use" {
            return false;
        }
        let statement = &words[index + 2..];
        let Some(end) = statement.iter().position(|word| word == ";") else {
            return false;
        };
        statement[..end].iter().enumerate().any(|(index, word)| {
            word == name && [";", ",", "}"].contains(&statement[index + 1].as_str())
        })
    })
}

// The only include! exception is the existing performance fixture inside an
// inline #[cfg(test)] module. All other includes, including test shards, fail.
// More complex cfg expressions and out-of-line test modules need explicit review.
fn production_include_free(input: &str) -> bool {
    let words = tokens(input);
    let code = code_only(input);
    let identifier_byte = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_';
    let mut include_offsets = code.match_indices("include").filter_map(|(offset, _)| {
        let before = offset.checked_sub(1).map(|i| code.as_bytes()[i]);
        let after = code.as_bytes().get(offset + "include".len()).copied();
        (!before.is_some_and(identifier_byte) && !after.is_some_and(identifier_byte))
            .then_some(offset)
    });
    let mut test_scopes = Vec::new();
    for (index, word) in words.iter().enumerate() {
        if word == "{" {
            let starts_test_module = index >= 9
                && has_sequence(
                    &words[index - 9..index - 2],
                    &["#", "[", "cfg", "(", "test", ")", "]"],
                )
                && words[index - 2] == "mod";
            test_scopes.push(starts_test_module || test_scopes.last().copied().unwrap_or(false));
        } else if word == "}" {
            test_scopes.pop();
        } else if word == "include" {
            let offset = include_offsets.next().expect("include token offset");
            if words.get(index + 1).is_some_and(|next| next == "!") {
                let end = code[offset..].find(';').map(|end| offset + end);
                let allowed = test_scopes.last().copied().unwrap_or(false)
                    && end.is_some_and(|end| is_performance_fixture_include(&input[offset..end]));
                if !allowed {
                    return false;
                }
            }
        }
    }
    true
}

fn is_performance_fixture_include(invocation: &str) -> bool {
    let comments_removed = masked_source(invocation, false);
    let pieces: Vec<_> = comments_removed.split('"').collect();
    let mut words = tokens(invocation);
    words.retain(|word| word != ",");
    pieces.len() == 5
        && pieces[1] == "CARGO_MANIFEST_DIR"
        && pieces[3] == "/tests/fixtures/session_performance_fixture.rs"
        && words == tokens("include!(concat!(env!()))")
}

fn rust_files(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                files.extend(rust_files(&path));
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                files.push(path);
            }
        }
    }
    files
}

#[test]
fn scanner_preserves_ordinary_identifiers_containing_r() {
    assert_eq!(
        tokens("struct Resource { controller: String } mod components;"),
        [
            "struct",
            "Resource",
            "{",
            "controller",
            ":",
            "String",
            "}",
            "mod",
            "components",
            ";"
        ]
    );
}

#[test]
fn scanner_ignores_comments_and_nested_comments() {
    let input = "mod app; // mod old;\n/* mod hidden;\n/* mod nested; */ end */\nmod shell;";
    let words = tokens(input);
    assert!(has_sequence(&words, &["mod", "app", ";"]));
    assert!(has_sequence(&words, &["mod", "shell", ";"]));
    assert!(
        !words
            .iter()
            .any(|word| ["old", "hidden", "nested"].contains(&word.as_str()))
    );
    assert_newlines_preserved(input, &code_only(input));
}

fn assert_newlines_preserved(input: &str, masked: &str) {
    let positions = |text: &str| {
        text.match_indices('\n')
            .map(|(index, _)| index)
            .collect::<Vec<_>>()
    };
    assert_eq!(masked.len(), input.len());
    assert_eq!(positions(masked), positions(input));
}

#[test]
fn scanner_strips_raw_strings_and_keeps_newlines() {
    for literal in [
        "r\"mod fake;\nstill a string\"",
        "r#\"mod fake;\n\\\" // still a string\"#",
        "r##\"mod fake;\n\\\"# /* still a string */\"##",
    ] {
        let input = format!("let r = {literal};\nmod real;");
        assert_eq!(tokens(&input), ["let", "r", "=", ";", "mod", "real", ";"]);
        assert_newlines_preserved(&input, &code_only(&input));
    }
}

#[test]
fn service_dependency_guard_checks_paths_and_imports_without_matching_prose() {
    for input in [
        "use gpui_kit::component::dock::DockAreaState;",
        "use gpui_kit as kit;",
        "type State = gpui_component::dock::PanelState;",
        "use gpui_base::dock::PanelInfo;",
        "use gpui_pre::Pixels;",
        "use crate::ui::workspace::snapshot;",
        "use crate::{domain, ui as views};",
        "use super::super::{ui, domain};",
        "fn capture() { crate::ui::capture(); }",
        "mod ui;",
    ] {
        assert!(
            !service_dependencies_are_ui_neutral(input),
            "must reject UI dependency: {input}"
        );
    }
    assert!(service_dependencies_are_ui_neutral(
        "// GPUI bridge lives in gpui_kit and crate::ui.\nuse serde::{Deserialize, Serialize};\nlet label = \"gpui_kit::PanelState\";\nstruct UiStateV3 { dock: DockSnapshot }"
    ));
}

#[test]
fn workspace_and_persistence_contracts_have_no_ui_dependencies() {
    for owner in ["workspaces", "persistence"] {
        let directory = member_source("minipi-backend", owner);
        assert!(directory.is_dir(), "{} must exist", directory.display());
        for file in rust_files(&directory) {
            assert!(
                service_dependencies_are_ui_neutral(&source(&file)),
                "{} must use neutral snapshot data; GPUI adapters belong under ui",
                file.display()
            );
        }
    }
}

#[test]
fn production_include_guard_allows_only_the_scoped_performance_fixture() {
    assert!(!production_include_free("include!(\"implementation.rs\");"));
    assert!(!production_include_free(
        "#[cfg(test)] mod tests {} include!(\"implementation.rs\");"
    ));
    assert!(production_include_free(
        "#[cfg(test)] mod tests { include!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/tests/fixtures/session_performance_fixture.rs\")); }"
    ));
    assert!(!production_include_free(
        "#[cfg(test)] mod tests { include!(\"shard.rs\"); }"
    ));
    assert!(!production_include_free(
        "include!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/tests/fixtures/session_performance_fixture.rs\"));"
    ));
    assert!(!production_include_free(
        "#[cfg(test)] mod tests { include!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/tests/fixtures/session_performance_fixture.rs\", \"extra.rs\")); }"
    ));
    assert!(!production_include_free(
        "#[cfg(test)] mod tests { include!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/tests/fixtures/session_performance_fixture.rs\")); } mod app { include!(\"shard.rs\"); }"
    ));
    assert!(production_include_free(
        "// include!(\"implementation.rs\");\nmod app;"
    ));
    assert!(production_include_free(
        "#[cfg (test)] mod tests { include /* fixture */ ! ( concat! ( env! (\"CARGO_MANIFEST_DIR\"),\n\"/tests/fixtures/session_performance_fixture.rs\", ) ); }"
    ));
}

#[test]
fn public_open_app_guard_requires_a_public_entry() {
    assert!(exposes_open_app(&tokens("pub fn open_app() {}")));
    assert!(exposes_open_app(&tokens("pub use launch::open_app;")));
    assert!(exposes_open_app(&tokens(
        "pub use launch::start as open_app;"
    )));
    assert!(exposes_open_app(&tokens(
        "pub /* entry point */ use launch::{open_app, Other};"
    )));
    assert!(exposes_open_app(&tokens(
        "pub use launch::{start as open_app, Other};"
    )));
    assert!(!exposes_open_app(&tokens("fn open_app() {}")));
    assert!(!exposes_open_app(&tokens("pub(crate) fn open_app() {}")));
    assert!(!exposes_open_app(&tokens(
        "pub use launch::open_app as start;"
    )));
    assert!(!exposes_open_app(&tokens("// pub fn open_app() {}")));
    assert!(!exposes_open_app(&tokens("pub use open_app::Other;")));
    assert!(!exposes_open_app(&tokens("pub use launch::open_app")));
    assert!(!exposes_open_app(&tokens(
        "pub(crate) use launch::open_app;"
    )));
}

#[test]
fn root_is_a_real_thin_facade() {
    let path = member_source("minipi-app-ui", "lib.rs");
    let text = source(&path);
    let words = tokens(&text);
    for name in [
        "app",
        "background",
        "client",
        "lifecycle",
        "persistence",
        "ports",
        "startup",
    ] {
        assert!(
            has_sequence(&words, &["mod", name, ";"]),
            "{} must declare mod {name};",
            path.display()
        );
    }
    assert!(
        !has_sequence(&words, &["struct", "AppView"]),
        "AppView belongs in app-ui/src/app.rs"
    );
    assert!(
        !words
            .iter()
            .zip(words.iter().skip(1))
            .any(|(a, b)| a == "impl" && b == "AppView"),
        "AppView impls belong below the facade"
    );
    // The decomposed root is constructed by Desktop using these typed exports.
    // This checks the App UI boundary, not the deferred native launcher wiring.
    for entry in ["AppView", "RootStartupResources"] {
        assert!(
            exposes_public_entry(&words, entry),
            "{} must publicly re-export {entry}",
            path.display()
        );
    }
    assert!(has_sequence(
        &tokens(&source(&member_source("minipi-app-ui", "app.rs"))),
        &["pub", "fn", "new"]
    ));
    let meaningful_lines = code_only(&text)
        .lines()
        .filter(|line| !line.trim().is_empty())
        .count();
    assert!(
        meaningful_lines <= 100,
        "{} has {meaningful_lines} code lines; keep implementation below the facade",
        path.display()
    );
}

#[test]
fn ui_uses_modules_without_implementation_includes() {
    for file in UI_CRATES
        .iter()
        .flat_map(|owner| rust_files(&member_source(owner, "")))
    {
        assert!(
            production_include_free(&source(&file)),
            "{} must use Rust modules, not include! implementation shards",
            file.display()
        );
    }
}

#[test]
fn old_flat_ui_owners_are_gone() {
    for owner in UI_CRATES {
        for name in [
            "session_controller.rs",
            "session_panel.rs",
            "session_resource.rs",
            "workspace_dock.rs",
            "workspace_navigator.rs",
            "appearance.rs",
            "ui.rs",
            "ui",
        ] {
            let path = member_source(owner, name);
            assert!(
                !path.exists(),
                "move the obsolete owner or wrapper out of {}",
                path.display()
            );
        }
    }
    for name in [
        "panel/markdown.rs",
        "panel/markdown",
        "panel/retained_text.rs",
        "panel/retained_text",
        "panel/observed_stream.rs",
    ] {
        let path = member_source("minipi-sessions-ui", name);
        assert!(
            !path.exists(),
            "{} belongs to the Text or Subagents owner",
            path.display()
        );
    }
}

#[test]
fn reviewed_feature_hierarchy_exists() {
    let required = [
        ("minipi-app-ui", "app.rs"),
        ("minipi-app-ui", "startup.rs"),
        ("minipi-app-ui", "background.rs"),
        ("minipi-app-ui", "lifecycle.rs"),
        ("minipi-app-ui", "persistence.rs"),
        ("minipi-shell-ui", "view.rs"),
        ("minipi-shell-ui", "geometry.rs"),
        ("minipi-shell-ui", "chrome.rs"),
        ("minipi-shell-ui", "notices.rs"),
        ("minipi-workspace-ui", "navigation.rs"),
        ("minipi-workspace-ui", "dock.rs"),
        ("minipi-workspace-ui", "registration.rs"),
        ("minipi-workspace-ui", "snapshot.rs"),
        ("minipi-sessions-ui", "controller.rs"),
        ("minipi-sessions-ui", "resource.rs"),
        ("minipi-sessions-ui", "panel.rs"),
        ("minipi-sessions-ui", "controller/commands.rs"),
        ("minipi-sessions-ui", "controller/runtime.rs"),
        ("minipi-sessions-ui", "controller/lifecycle.rs"),
        ("minipi-sessions-ui", "controller/projection.rs"),
        ("minipi-subagents-ui", "stream.rs"),
        ("minipi-sessions-ui", "panel/composer.rs"),
        ("minipi-sessions-ui", "panel/activity.rs"),
        ("minipi-sessions-ui", "panel/extensions.rs"),
        ("minipi-backend", "sessions/resource.rs"),
        ("minipi-backend", "sessions/resource/state.rs"),
        ("minipi-backend", "sessions/resource/routing.rs"),
        ("minipi-backend", "sessions/resource/workspace.rs"),
        ("minipi-files-ui", "editor.rs"),
        ("minipi-files-ui", "navigator.rs"),
        ("minipi-files-ui", "surface.rs"),
        ("minipi-settings-ui", "state.rs"),
        ("minipi-settings-ui", "view.rs"),
        ("minipi-text-ui", "document.rs"),
        ("minipi-text-ui", "markdown.rs"),
        ("minipi-text-ui", "retained_text.rs"),
        ("minipi-terminal-ui", "panel.rs"),
        ("minipi-terminal-ui", "lifecycle.rs"),
        ("minipi-terminal-ui", "settlement.rs"),
        ("minipi-subagents-ui", "subagents.rs"),
        ("minipi-subagents-ui", "browser.rs"),
        ("minipi-syntax", "registry.rs"),
        ("minipi-ui", "components.rs"),
    ];
    let missing: Vec<_> = required
        .iter()
        .filter(|(owner, name)| !member_source(owner, name).is_file())
        .map(|(owner, name)| format!("{owner}/src/{name}"))
        .collect();
    assert!(
        missing.is_empty(),
        "missing reviewed UI modules: {}",
        missing.join(", ")
    );
}

#[test]
fn shared_components_have_feature_consumers_without_reverse_dependencies() {
    let component_files = rust_files(&member_source("minipi-ui", "components"));
    assert!(
        component_files
            .iter()
            .any(|file| file.file_name().is_some_and(|name| name != "mod.rs")),
        "components needs an extracted, reusable implementation"
    );
    let mut consumers: HashMap<String, HashSet<String>> = HashMap::new();
    for branch in UI_CRATES
        .iter()
        .copied()
        .filter(|owner| !["minipi-ui", "minipi-syntax"].contains(owner))
    {
        for file in rust_files(&member_source(branch, ""))
            .into_iter()
            .filter(|file| {
                !file
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("original_")
            })
        {
            let words = tokens(&source(&file));
            for (index, window) in words.windows(4).enumerate() {
                if window[0] != "components" || window[1] != ":" || window[2] != ":" {
                    continue;
                }
                if window[3] == "{" {
                    // Accept grouped imports such as components::{StatusChip, Notice}.
                    for item in words[index + 4..]
                        .split(|word| word == "}")
                        .next()
                        .unwrap_or(&[])
                    {
                        if item.chars().next().is_some_and(char::is_alphabetic)
                            && !["as", "self", "super", "crate"].contains(&item.as_str())
                        {
                            consumers
                                .entry(item.clone())
                                .or_default()
                                .insert(branch.to_owned());
                        }
                    }
                } else if window[3] != "*" {
                    consumers
                        .entry(window[3].clone())
                        .or_default()
                        .insert(branch.to_owned());
                }
            }
        }
    }
    assert!(
        consumers.values().any(|branches| branches.len() >= 2),
        "a shared component path must be used by at least two UI feature crates"
    );
    for file in component_files {
        let words = tokens(&source(&file));
        for forbidden in ["AppView", "SessionController"] {
            assert!(
                !words.iter().any(|word| word == forbidden),
                "{} must not depend on {forbidden}",
                file.display()
            );
        }
        for owner in UI_CRATES
            .iter()
            .filter(|owner| **owner != "minipi-ui" && **owner != "minipi-syntax")
        {
            let name = owner.replace('-', "_");
            assert!(
                !words.contains(&name),
                "{} must not depend on feature crate {owner}",
                file.display()
            );
        }
        for feature in ["app", "shell", "workspace", "sessions", "settings"] {
            let references_feature = words.windows(4).any(|window| {
                (window[0] == "ui" || window[0] == "super" || window[0] == "crate")
                    && window[1] == ":"
                    && window[2] == ":"
                    && window[3] == feature
            }) || words.windows(4).any(|window| {
                window[0] == "use"
                    && window[1] == "self"
                    && window[2] == ":"
                    && window[3] == feature
            });
            assert!(
                !references_feature,
                "{} references higher UI feature {feature}",
                file.display()
            );
        }
        assert!(
            !has_sequence(&words, &["include", "!"]),
            "{} must not use include!",
            file.display()
        );
    }
}

#[test]
fn shared_panel_codec_has_no_host_dependency_and_serves_feature_panels() {
    let facade = source(&member_source("minipi-ui", "panel.rs"));
    assert!(has_sequence(
        &tokens(&facade),
        &["pub", "fn", "encode_panel_state"]
    ));
    for file in [member_source("minipi-ui", "panel.rs")] {
        let words = tokens(&source(&file));
        for forbidden in [
            "minipi_backend",
            "minipi_pi",
            "minipi_workspace_ui",
            "AppView",
        ] {
            assert!(
                !words.iter().any(|word| word == forbidden),
                "{} must not depend on {forbidden}",
                file.display()
            );
        }
    }
    // Check actual mounted callers. Files exposes FilesSurface, not a Dock
    // panel; its former original_panel.rs preservation source is absent.
    for (owner, panel) in [
        ("minipi-sessions-ui", "panel.rs"),
        ("minipi-subagents-ui", "panel.rs"),
        ("minipi-terminal-ui", "panel.rs"),
    ] {
        let text = source(&member_source(owner, panel));
        let words = tokens(&text);
        assert!(
            has_sequence(
                &words,
                &[
                    "minipi_ui",
                    ":",
                    ":",
                    "panel",
                    ":",
                    ":",
                    "encode_panel_state"
                ]
            ),
            "{owner} must reference the shared panel codec"
        );
        assert!(
            has_sequence(&words, &["encode_panel_state", "("]),
            "{owner} must call the shared panel codec"
        );
        assert!(
            !has_sequence(&words, &["fn", "encode_panel_state"]),
            "{owner} must not duplicate the shared panel codec"
        );
        assert!(!text.contains("crate::ui::workspace::snapshot::encode_panel_state"));
    }
    let workspace = source(&member_source("minipi-workspace-ui", "snapshot.rs"));
    assert!(!has_sequence(
        &tokens(&workspace),
        &["fn", "encode_panel_state"]
    ));
}

#[test]
fn client_session_presentation_stores_observations_without_execution_authority() {
    let text = source(&member_source("minipi-sessions-ui", "resource/client.rs"));
    let words = tokens(&text);
    for forbidden in [
        "minipi_backend",
        "minipi_pi",
        "SessionResource",
        "RuntimeSupervisor",
        "ConversationState",
        "RpcResponse",
        "apply_pi_event",
        "route_runtime_event",
        "apply_history_batch",
    ] {
        assert!(
            !words.iter().any(|word| word == forbidden),
            "client presentation must not own {forbidden}"
        );
    }
    assert!(has_sequence(
        &words,
        &["snapshot", ":", "Option", "<", "SessionSnapshot", ">"]
    ));
    assert!(has_sequence(
        &words,
        &["TranscriptRead", ":", ":", "from_snapshot"]
    ));
}
