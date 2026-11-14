use std::{
    collections::{BTreeSet, HashSet},
    fs,
    path::{Path, PathBuf},
};

use super::scanner::{rust_files, source, tokens};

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
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/ui-theme/resources/icons");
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
fn style_icon_names_have_product_drawings() {
    // `style::icon`, `icon_action` and `label_action` take a drawing's file
    // stem; an unknown name draws nothing, so a typo must fail here instead.
    let drawings = product_icon_drawings();
    let mut missing = BTreeSet::new();
    for file in workspace_sources() {
        let text = source(&file);
        for call in ["icon(\"", "icon_action(\"", "label_action(\""] {
            for (index, _) in text.match_indices(call) {
                let rest = &text[index + call.len()..];
                // The quote is escaped: the guards' source masker does not know
                // char literals and would read a bare one as an opening string.
                if let Some(end) = rest.find('\u{22}') {
                    let name = &rest[..end];
                    if !drawings.contains(name) {
                        missing.insert(format!("{name} ({})", file.display()));
                    }
                }
            }
        }
    }
    assert!(
        missing.is_empty(),
        "add drawings under crates/ui-theme/resources/icons for: {missing:?}"
    );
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
