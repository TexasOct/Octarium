//! Source-level guardrails for the UI extraction. These tests use only std so
//! the hierarchy can be checked without compiling or launching GPUI.

use std::{
    collections::{BTreeSet, HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

const UI_CRATES: &[&str] = &[
    "octarium-ui-theme",
    "octarium-component",
    "octarium-ui-text",
    "octarium-ui-terminal",
    "octarium-ui-shell",
    "octarium-ui-sessions",
    "octarium-ui-workspace",
    "octarium-ui-files",
    "octarium-ui-settings",
    "octarium-ui-subagents",
    "octarium-ui-app",
    "octarium-ui-syntax",
];

// Several packages have no directory matching their package name by the
// usual `octarium-` prefix strip, so the members this file scans are mapped
// explicitly. A missing directory is then a broken guard, not a silent pass.
fn member_dir(member: &str) -> &str {
    match member {
        "octarium-component" => "ui-component",
        other => other.strip_prefix("octarium-").unwrap_or(other),
    }
}

fn member_source(member: &str, relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(member_dir(member))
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

// Implementation includes are forbidden. The scoped performance fixture and
// the syntax crate's exact build-generated resource table are data exceptions.
// More complex cfg expressions and out-of-line test modules need explicit review.
fn production_include_free(input: &str) -> bool {
    production_include_free_in(input, false)
}

fn production_include_free_in(input: &str, syntax_resource_owner: bool) -> bool {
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
                let allowed = end.is_some_and(|end| {
                    let invocation = &input[offset..end];
                    (test_scopes.last().copied().unwrap_or(false)
                        && is_performance_fixture_include(invocation))
                        || (syntax_resource_owner
                            && is_generated_include(invocation, "OUT_DIR", "/bundled_syntax.rs"))
                });
                if !allowed {
                    return false;
                }
            }
        }
    }
    true
}

fn is_performance_fixture_include(invocation: &str) -> bool {
    is_generated_include(
        invocation,
        "CARGO_MANIFEST_DIR",
        "/tests/fixtures/session_performance_fixture.rs",
    )
}

fn is_generated_include(invocation: &str, environment: &str, filename: &str) -> bool {
    let comments_removed = masked_source(invocation, false);
    let pieces: Vec<_> = comments_removed.split('"').collect();
    let mut words = tokens(invocation);
    words.retain(|word| word != ",");
    pieces.len() == 5
        && pieces[1] == environment
        && pieces[3] == filename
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

// A module's name equals its file name, so production code declares `mod foo;`
// beside `foo.rs`. `#[path]` remaps that identity and is reserved for test
// modules (`#[cfg(test)]`, `tests/`, `*/tests.rs`).
fn path_registrations_without_test_gate(input: &str) -> Vec<String> {
    let code = masked_source(input, false);
    let lines: Vec<&str> = code.lines().collect();
    let mut ungated = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if !trimmed.starts_with("#[path") {
            continue;
        }
        let gated = lines[..index]
            .iter()
            .rev()
            .map(|line| line.trim())
            .take_while(|line| line.starts_with("#["))
            .any(|line| line.contains("cfg(test)"));
        if !gated {
            ungated.push(format!("{}: {trimmed}", index + 1));
        }
    }
    ungated
}

fn is_test_module_file(path: &Path) -> bool {
    path.file_name().is_some_and(|name| name == "tests.rs")
        || path.to_string_lossy().contains("/tests/")
}

// Production sources of every crate and app, excluding test-module files.
fn production_rust_files(workspace: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for group in ["crates", "apps"] {
        let group_dir = workspace.join(group);
        let entries = fs::read_dir(&group_dir)
            .unwrap_or_else(|error| panic!("{}: {error}", group_dir.display()));
        for entry in entries.flatten() {
            files.extend(rust_files(&entry.path().join("src")));
        }
    }
    files.retain(|path| !is_test_module_file(path));
    files.sort();
    files
}

fn production_control_tokens(input: &str) -> Vec<String> {
    let words = tokens(input);
    let mut out = Vec::new();
    let mut i = 0;
    while i < words.len() {
        if has_sequence(
            &words[i..words.len().min(i + 7)],
            &["#", "[", "cfg", "(", "test", ")", "]"],
        ) {
            i += 7;
            while i < words.len() && words[i] != "{" && words[i] != ";" {
                i += 1;
            }
            if words.get(i).is_some_and(|word| word == "{") {
                let mut depth = 1;
                i += 1;
                while i < words.len() && depth > 0 {
                    if words[i] == "{" {
                        depth += 1;
                    }
                    if words[i] == "}" {
                        depth -= 1;
                    }
                    i += 1;
                }
            } else {
                i += 1;
            }
        } else {
            out.push(words[i].clone());
            i += 1;
        }
    }
    out
}

fn common_control_bypasses(input: &str) -> Vec<String> {
    let words = production_control_tokens(input);
    let imports: Vec<_> = words
        .iter()
        .enumerate()
        .filter(|(_, word)| *word == "use")
        .map(|(i, _)| words[i + 1..].split(|word| word == ";").next().unwrap())
        .collect();
    let mut stock_roots: HashSet<_> = ["gpui_kit", "gpui_component", "gpui_base"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    loop {
        let previous = stock_roots.len();
        for import in &imports {
            if !import.iter().any(|word| stock_roots.contains(word)) {
                continue;
            }
            for alias in import.windows(3) {
                if alias[1] == "as"
                    && alias[2] != "_"
                    && (stock_roots.contains(&alias[0])
                        || ["component", "menu"].contains(&alias[0].as_str()))
                {
                    stock_roots.insert(alias[2].clone());
                }
            }
        }
        if previous == stock_roots.len() {
            break;
        }
    }
    let mut names: HashSet<_> = [
        "Button",
        "ButtonCustomVariant",
        "Input",
        "Textarea",
        "Tooltip",
        "HoverCard",
        "Popover",
        "PopupMenu",
        "ContextMenu",
        "Tab",
        "Tabs",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    for part in words.windows(3) {
        if names.contains(&part[0]) && part[1] == "as" {
            names.insert(part[2].clone());
        }
    }
    for (i, _) in words.iter().enumerate().filter(|(_, word)| *word == "type") {
        if words.get(i + 2).is_some_and(|word| word == "=") {
            let value = words[i + 3..].split(|word| word == ";").next().unwrap();
            if value.iter().any(|word| names.contains(word)) {
                names.insert(words[i + 1].clone());
            }
        }
    }
    let mut found = Vec::new();
    for part in words.windows(5) {
        if names.contains(&part[0])
            && part[1] == ":"
            && part[2] == ":"
            && ["new", "build", "element", "default"].contains(&part[3].as_str())
            && part[4] == "("
        {
            found.push(format!("{}::{}", part[0], part[3]));
        }
    }
    for import in imports {
        if import.iter().any(|word| stock_roots.contains(word))
            && (import
                .iter()
                .any(|word| ["DropdownMenu", "ContextMenuExt"].contains(&word.as_str()))
                || (import.iter().any(|word| word == "*")
                    && import
                        .iter()
                        .any(|word| ["menu", "component"].contains(&word.as_str()))))
        {
            found.push("stock menu attachment trait".to_owned());
        }
    }
    for (i, _) in words
        .iter()
        .enumerate()
        .filter(|(_, word)| stock_roots.contains(*word))
    {
        let path = words[i..]
            .split(|word| word == "(" || word == ";")
            .next()
            .unwrap();
        if has_sequence(path, &["DropdownMenu", ":", ":", "dropdown_menu"])
            || has_sequence(
                path,
                &["DropdownMenu", ":", ":", "dropdown_menu_with_anchor"],
            )
            || has_sequence(path, &["ContextMenuExt", ":", ":", "context_menu"])
        {
            found.push("qualified stock menu attachment".to_owned());
        }
    }
    found
}

#[test]
fn production_common_controls_use_shared_recipes() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for group in ["apps", "crates"] {
        for entry in fs::read_dir(root.join(group)).unwrap().flatten() {
            let owner = entry.path();
            files.extend(rust_files(&owner.join("src")).into_iter().filter(|file| {
                let primitive_owner = owner.file_name().is_some_and(|name| name == "ui-component")
                    && file.parent() == Some(owner.join("src").as_path())
                    && matches!(
                        file.file_name().and_then(|name| name.to_str()),
                        Some(
                            "controls.rs" | "input.rs" | "overlay.rs" | "menu.rs" | "pane_tabs.rs"
                        )
                    );
                !primitive_owner
                    && !file.components().any(|part| part.as_os_str() == "tests")
                    && !matches!(
                        file.file_stem().unwrap().to_str(),
                        Some("tests" | "test_support")
                    )
                    && !file
                        .file_stem()
                        .unwrap()
                        .to_string_lossy()
                        .ends_with("_tests")
            }));
        }
    }
    assert!(!files.is_empty());
    let violations: Vec<_> = files
        .iter()
        .flat_map(|path| {
            // These roles deliberately differ from ordinary commands. New
            // general-purpose button skins belong in octarium-component instead.
            let feature_style_owner = [
                "crates/ui-sessions/src/panel/settings.rs", // Model/Thinking trigger.
                "crates/ui-subagents/src/controls.rs",      // Placement affordances.
                "crates/ui-subagents/src/subagents/tree.rs", // Row-owned fills/disclosure.
            ]
            .iter()
            .any(|owner| path == &root.join(owner));
            common_control_bypasses(&source(path))
                .into_iter()
                .filter(move |item| !(feature_style_owner && item == "ButtonCustomVariant::new"))
                .map(|item| format!("{}: {item}", path.strip_prefix(&root).unwrap().display()))
        })
        .collect();
    assert!(
        violations.is_empty(),
        "Use octarium_component constructors/menu traits:\n{}",
        violations.join("\n")
    );
}

#[test]
fn control_boundary_detects_aliases_without_rejecting_types_or_test_items() {
    assert!(
        !common_control_bypasses(
            "use gpui_kit::component::button::{Button as RawButton}; fn f() { RawButton::new(id); }"
        )
        .is_empty()
    );
    assert!(
        !common_control_bypasses("use gpui_kit::component::menu::{DropdownMenu as _};").is_empty()
    );
    assert!(!common_control_bypasses("gpui_kit::base::Button::new(id)").is_empty());
    assert!(!common_control_bypasses("let button = octarium_component::controls::button(id).custom(ButtonCustomVariant::new(cx));").is_empty());
    assert!(
        !common_control_bypasses(
            "use gpui_kit::component::button::ButtonCustomVariant as LocalSkin; LocalSkin::new(cx)"
        )
        .is_empty()
    );
    assert!(!common_control_bypasses("use gpui_kit::component::menu::*;").is_empty());
    for alias in [
        "use gpui_kit::component::menu as stock_menu; stock_menu::DropdownMenu::dropdown_menu(button, build)",
        "use gpui_kit as kit; use kit::component::{menu as stock_menu}; stock_menu::ContextMenuExt::context_menu(element, build)",
        "use gpui_kit as kit; use kit::component::menu::DropdownMenu as _;",
    ] {
        assert!(
            !common_control_bypasses(alias).is_empty(),
            "missed alias: {alias}"
        );
    }
    assert!(
        !common_control_bypasses(
            "gpui_kit::component::menu::DropdownMenu::dropdown_menu(button, build)"
        )
        .is_empty()
    );
    assert!(
        !common_control_bypasses("type Raw = gpui_kit::component::button::Button; Raw::new(id)")
            .is_empty()
    );
    assert!(
        common_control_bypasses(
            r##"// Button::new(id)
        const S: &str = r#"Input::new(state)"#;
        #[cfg(test)] mod tests { fn f() { Tooltip::new("test"); } }
        fn f() { octarium_component::controls::button(id); }
    "##
        )
        .is_empty()
    );
    assert!(common_control_bypasses("fn f(button: Button) -> Button { button }").is_empty());
}

fn declares_shortcut_bindings(input: &str) -> bool {
    production_control_tokens(input)
        .iter()
        .any(|word| matches!(word.as_str(), "bind_keys" | "KeyBinding"))
}

#[test]
fn production_shortcut_bindings_have_one_shared_owner() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let owner = root.join("crates/ui-component/src/shortcuts.rs");
    let children = root.join("crates/ui-component/src/shortcuts");
    let mut violations = Vec::new();
    let mut checked = 0;
    for group in ["apps", "crates"] {
        for entry in fs::read_dir(root.join(group)).unwrap().flatten() {
            for path in rust_files(&entry.path().join("src")) {
                let stem = path.file_stem().unwrap().to_string_lossy();
                if path == owner || path.starts_with(&children)
                    || path.components().any(|part| part.as_os_str() == "tests")
                    || matches!(stem.as_ref(), "tests" | "test_support") || stem.ends_with("_tests")
                    // These whole modules are mounted under #[cfg(test)] by
                    // ui-text's facade, not production keyboard declarations.
                    || path.starts_with(root.join("crates/ui-text/src/controls"))
                {
                    continue;
                }
                checked += 1;
                if declares_shortcut_bindings(&source(&path)) {
                    violations.push(path.strip_prefix(&root).unwrap().display().to_string());
                }
            }
        }
    }
    assert!(checked > 0);
    assert!(
        violations.is_empty(),
        "Declare and bind Octarium shortcuts in octarium_component::shortcuts:\n{}",
        violations.join("\n")
    );
}

#[test]
fn shortcut_boundary_detects_aliases_and_ignores_test_fixtures_and_prose() {
    assert!(declares_shortcut_bindings("cx.bind_keys(keys);"));
    assert!(declares_shortcut_bindings(
        "use gpui_kit::KeyBinding as Binding;"
    ));
    assert!(declares_shortcut_bindings(
        "kit::KeyBinding::new(key, action, None);"
    ));
    assert!(!declares_shortcut_bindings(
        "// cx.bind_keys(keys);\nlet hint = \"KeyBinding\";"
    ));
    assert!(!declares_shortcut_bindings(
        "#[cfg(test)] fn fixture() { cx.bind_keys(keys); }"
    ));
    assert!(!declares_shortcut_bindings(
        "shortcuts::init(cx); element.on_action(handle);"
    ));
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
        let directory = member_source("octarium-store", owner);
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
fn production_modules_are_declared_by_matching_file_names() {
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    let files = production_rust_files(&workspace);
    assert!(
        files.len() > 100,
        "expected production sources under crates/*/src and apps/*/src, found {}",
        files.len()
    );
    let violations: Vec<String> = files
        .iter()
        .flat_map(|file| {
            path_registrations_without_test_gate(&source(file))
                .into_iter()
                .map(move |line| format!("{}:{line}", file.display()))
        })
        .collect();
    assert!(
        violations.is_empty(),
        "`#[path]` is reserved for test-only modules; move the file to match its module name instead:\n{}",
        violations.join("\n")
    );
}

#[test]
fn path_registration_guard_separates_production_from_test_modules() {
    assert_eq!(
        path_registrations_without_test_gate("#[path = \"owner.rs\"]\nmod stream_owner;"),
        vec!["1: #[path = \"owner.rs\"]".to_string()]
    );
    assert!(
        path_registrations_without_test_gate(
            "#[cfg(test)]\n#[path = \"references/tests.rs\"]\nmod tests;"
        )
        .is_empty()
    );
    assert!(
        path_registrations_without_test_gate("// #[path = \"owner.rs\"]\nmod owner;").is_empty()
    );
    assert_eq!(
        path_registrations_without_test_gate(
            "mod a;\n#[cfg(not(test))]\n#[path = \"b/c.rs\"]\nmod c;"
        )
        .len(),
        1
    );
    assert!(
        production_rust_files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(".."))
            .iter()
            .all(|path| !is_test_module_file(path))
    );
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
fn generated_syntax_table_exception_does_not_admit_implementation_shards() {
    let manifest = "include!(concat!(env!(\"OUT_DIR\"), \"/bundled_syntax.rs\"));";
    assert!(!production_include_free(manifest));
    assert!(production_include_free_in(manifest, true));
    for input in [
        "include!(\"implementation.rs\");",
        "include!(concat!(env!(\"OUT_DIR\"), \"/implementation.rs\"));",
        "include!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/bundled_syntax.rs\"));",
        "include!(concat!(env!(\"OUT_DIR\"), \"/bundled_syntax.rs\", \"/extra.rs\"));",
    ] {
        assert!(!production_include_free_in(input, true), "{input}");
    }
    assert!(!production_include_free_in(
        &format!("{manifest}\ninclude!(\"implementation.rs\");"),
        true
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
    let path = member_source("octarium-ui-app", "lib.rs");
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
        "AppView belongs in ui-app/src/app.rs"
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
        &tokens(&source(&member_source("octarium-ui-app", "app.rs"))),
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
    let syntax_resource_owner = member_source("octarium-ui-syntax", "bundled.rs");
    for file in UI_CRATES
        .iter()
        .flat_map(|owner| rust_files(&member_source(owner, "")))
    {
        assert!(
            production_include_free_in(&source(&file), file == syntax_resource_owner),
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
        let path = member_source("octarium-ui-sessions", name);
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
        ("octarium-ui-app", "app.rs"),
        ("octarium-ui-app", "startup.rs"),
        ("octarium-ui-app", "background.rs"),
        ("octarium-ui-app", "lifecycle.rs"),
        ("octarium-ui-app", "persistence.rs"),
        ("octarium-ui-shell", "view.rs"),
        ("octarium-ui-shell", "geometry.rs"),
        ("octarium-ui-shell", "chrome.rs"),
        ("octarium-ui-shell", "notices.rs"),
        ("octarium-ui-workspace", "navigation.rs"),
        ("octarium-ui-workspace", "dock.rs"),
        ("octarium-ui-workspace", "registration.rs"),
        ("octarium-ui-workspace", "snapshot.rs"),
        ("octarium-ui-sessions", "controller.rs"),
        ("octarium-ui-sessions", "resource.rs"),
        ("octarium-ui-sessions", "panel.rs"),
        ("octarium-ui-sessions", "controller/commands.rs"),
        ("octarium-ui-sessions", "controller/runtime.rs"),
        ("octarium-ui-sessions", "controller/lifecycle.rs"),
        ("octarium-ui-sessions", "controller/projection.rs"),
        ("octarium-ui-subagents", "stream.rs"),
        ("octarium-ui-sessions", "panel/composer.rs"),
        ("octarium-ui-sessions", "panel/activity.rs"),
        ("octarium-ui-sessions", "panel/extensions.rs"),
        ("octarium-sessions", "resource.rs"),
        ("octarium-sessions", "resource/state.rs"),
        ("octarium-sessions", "resource/routing.rs"),
        ("octarium-sessions", "resource/workspace.rs"),
        ("octarium-ui-files", "editor.rs"),
        ("octarium-ui-files", "navigator.rs"),
        ("octarium-ui-files", "surface.rs"),
        ("octarium-ui-settings", "state.rs"),
        ("octarium-ui-settings", "view.rs"),
        ("octarium-ui-text", "document.rs"),
        ("octarium-ui-text", "markdown.rs"),
        ("octarium-ui-text", "retained_text.rs"),
        ("octarium-ui-terminal", "panel.rs"),
        ("octarium-ui-terminal", "lifecycle.rs"),
        ("octarium-ui-terminal", "settlement.rs"),
        ("octarium-ui-subagents", "subagents.rs"),
        ("octarium-ui-subagents", "browser.rs"),
        ("octarium-ui-syntax", "registry.rs"),
        ("octarium-ui-syntax", "editor.rs"),
        ("octarium-ui-theme", "lib.rs"),
        ("octarium-component", "lib.rs"),
        ("octarium-ui-framework", "snapshot.rs"),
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
fn retired_flat_ui_package_is_gone() {
    // The legacy `octarium-ui` package was a re-export facade plus three
    // capability owners. Each capability now lives with its real owner, so a
    // reintroduced facade crate, dependency edge or feature gate is a
    // regression rather than a build convenience.
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let legacy = workspace.join("crates/ui");
    assert!(
        !legacy.exists(),
        "{} must stay retired; edit the owning crate instead",
        legacy.display()
    );
    let root = fs::read_to_string(workspace.join("Cargo.toml")).unwrap();
    assert!(
        !root.lines().any(declares_flat_ui_package),
        "the root workspace must not declare the retired octarium-ui package"
    );
    let mut manifests: Vec<PathBuf> = Vec::new();
    for group in ["apps", "crates"] {
        for entry in fs::read_dir(workspace.join(group)).unwrap().flatten() {
            let manifest = entry.path().join("Cargo.toml");
            if manifest.is_file() {
                manifests.push(manifest);
            }
        }
    }
    assert!(!manifests.is_empty(), "workspace members must be readable");
    for manifest in manifests {
        let text = fs::read_to_string(&manifest).unwrap();
        assert!(
            !text.lines().any(declares_flat_ui_package),
            "{} must not depend on the retired octarium-ui package",
            manifest.display()
        );
        assert!(
            !text
                .split(|c: char| c.is_whitespace() || "[]\"',=(){}".contains(c))
                .any(|token| token == "dep:octarium-ui"),
            "{} must not gate a feature on the retired octarium-ui package",
            manifest.display()
        );
    }
}

fn declares_flat_ui_package(line: &str) -> bool {
    line.trim()
        .strip_prefix("octarium-ui")
        .is_some_and(|rest| rest.starts_with(" =") || rest.starts_with(".workspace"))
}

#[test]
fn shared_components_have_feature_consumers_without_reverse_dependencies() {
    let component_files = rust_files(&member_source("octarium-component", ""));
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
        .filter(|owner| !["octarium-component", "octarium-ui-syntax"].contains(owner))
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
                if window[0] != "octarium_component" || window[1] != ":" || window[2] != ":" {
                    continue;
                }
                if window[3] == "{" {
                    // Accept grouped imports such as octarium_component::{StatusChip, Notice}.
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
            .filter(|owner| **owner != "octarium-ui-theme" && **owner != "octarium-ui-syntax")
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
    let facade = source(&member_source("octarium-ui-framework", "snapshot.rs"));
    assert!(has_sequence(
        &tokens(&facade),
        &["pub", "fn", "encode_panel_state"]
    ));
    for file in [member_source("octarium-ui-framework", "snapshot.rs")] {
        let words = tokens(&source(&file));
        for forbidden in ["octarium_pi", "octarium_ui_workspace", "AppView"] {
            assert!(
                !words.iter().any(|word| word == forbidden),
                "{} must not depend on {forbidden}",
                file.display()
            );
        }
    }
    // Check actual mounted callers. Files exposes FilesSurface, not a Dock
    // panel; its former original_panel.rs preservation source is absent. The
    // session dock adapter owns its Panel impl in panel/dock.rs, not the
    // panel.rs module facade.
    for (owner, panel) in [
        ("octarium-ui-sessions", "panel/dock.rs"),
        ("octarium-ui-subagents", "panel.rs"),
        ("octarium-ui-terminal", "panel.rs"),
    ] {
        let text = source(&member_source(owner, panel));
        let words = tokens(&text);
        assert!(
            has_sequence(
                &words,
                &["octarium_ui_framework", ":", ":", "encode_panel_state"]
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
    let workspace = source(&member_source("octarium-ui-workspace", "snapshot.rs"));
    assert!(!has_sequence(
        &tokens(&workspace),
        &["fn", "encode_panel_state"]
    ));
}

#[test]
fn client_session_presentation_stores_observations_without_execution_authority() {
    let text = source(&member_source("octarium-ui-sessions", "resource/client.rs"));
    let words = tokens(&text);
    for forbidden in [
        "octarium_pi",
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
        &[
            "snapshot",
            ":",
            "Option",
            "<",
            "Arc",
            "<",
            "SessionSnapshot",
            ">",
            ">"
        ]
    ));
    assert!(has_sequence(
        &words,
        &["TranscriptRead", ":", ":", "from_snapshot"]
    ));
}

// Kit names one drawing per Lucide file; the product family owns one drawing
// per name any UI crate renders. The variant rule inverts Kit's build script
// (`refresh-cw` -> `RefreshCw`, `columns-2` -> `Columns2`).
fn icon_file_name(variant: &str) -> String {
    let mut name = String::with_capacity(variant.len() + 2);
    let mut previous = None;
    for ch in variant.chars() {
        if previous.is_some_and(|previous: char| {
            (ch.is_ascii_uppercase()
                && (previous.is_ascii_lowercase() || previous.is_ascii_digit()))
                || (ch.is_ascii_digit() && previous.is_ascii_alphabetic())
        }) {
            name.push('-');
        }
        name.extend(ch.to_lowercase());
        previous = Some(ch);
    }
    name
}

fn product_icon_drawings() -> HashSet<String> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui-theme/resources/icons");
    let drawings: HashSet<String> = fs::read_dir(&dir)
        .unwrap_or_else(|error| panic!("{}: {error}", dir.display()))
        .flatten()
        .filter_map(|entry| entry.path().file_stem().map(|stem| stem.to_owned()))
        .map(|stem| stem.to_string_lossy().into_owned())
        .collect();
    assert!(!drawings.is_empty(), "{} holds no drawings", dir.display());
    drawings
}

fn workspace_sources() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    ["crates", "apps"]
        .iter()
        .flat_map(|owner| rust_files(&root.join(owner)))
        .collect()
}

#[test]
fn icon_file_names_invert_the_kit_variant_rule() {
    for (variant, name) in [
        ("Plus", "plus"),
        ("RefreshCw", "refresh-cw"),
        ("Columns2", "columns-2"),
        ("ChevronsUpDown", "chevrons-up-down"),
        ("WindowRestore", "window-restore"),
        ("StarFill", "star-fill"),
        ("LoaderCircle", "loader-circle"),
    ] {
        assert_eq!(icon_file_name(variant), name);
    }
}

#[test]
fn ui_crates_render_the_product_icon_family() {
    let drawings = product_icon_drawings();
    let mut missing = BTreeSet::new();
    for file in workspace_sources() {
        let words = tokens(&source(&file));
        for window in words.windows(4) {
            if window[0] == "IconName" && window[1] == ":" && window[2] == ":" {
                let name = icon_file_name(&window[3]);
                if !drawings.contains(&name) {
                    missing.insert(format!("{name} ({})", window[3]));
                }
            }
        }
    }
    assert!(
        missing.is_empty(),
        "add Octarium drawings under crates/ui-theme/resources/icons for: {missing:?}"
    );
}
