//! Bounded Catppuccin Icons file and folder artwork (MIT, see
//! `resources/catppuccin-icons/`), one Latte and one Mocha copy each, selected by
//! the current appearance. The Files tree and the dock's file tab draw the same
//! [`file_source`]. Links and semantic states keep the bounded Atom core glyphs.
//! No generated theme loader, filesystem lookup or invented Git-state coloring.
use nsh_core::element::{ImageSrc, dark};

use crate::navigator::projection::TreeProjectionKind;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Artwork {
    File,
    Folder,
    FolderOpen,
    Rust,
    Toml,
    Markdown,
    Json,
    JavaScript,
    TypeScript,
    Python,
    Yaml,
    Shell,
    Html,
    Css,
    Link,
    Loading,
    Warning,
    Error,
}

fn artwork(kind: &TreeProjectionKind, name: &str, expanded: bool, symlink: bool) -> Artwork {
    match kind {
        TreeProjectionKind::Loading => Artwork::Loading,
        TreeProjectionKind::Error { .. } => Artwork::Error,
        TreeProjectionKind::UnsupportedFilename { .. } => Artwork::Warning,
        TreeProjectionKind::File | TreeProjectionKind::Directory if symlink => Artwork::Link,
        TreeProjectionKind::Directory if expanded => Artwork::FolderOpen,
        TreeProjectionKind::Directory => Artwork::Folder,
        TreeProjectionKind::File => file_artwork(name),
        TreeProjectionKind::Sentinel => Artwork::File,
    }
}

/// Deliberately bounded, filename-derived presentation only. Never a file ID or
/// an editor-language claim. Unknown/extensionless names keep the fallback.
fn file_artwork(name: &str) -> Artwork {
    match name.rsplit_once('.').map(|(_, extension)| extension) {
        Some("rs") => Artwork::Rust,
        Some("toml") => Artwork::Toml,
        Some("md" | "markdown") => Artwork::Markdown,
        Some("json" | "jsonc") => Artwork::Json,
        Some("js" | "mjs" | "cjs") => Artwork::JavaScript,
        Some("ts" | "mts" | "cts") => Artwork::TypeScript,
        Some("py" | "pyi") => Artwork::Python,
        Some("yaml" | "yml") => Artwork::Yaml,
        Some("sh" | "bash" | "zsh") => Artwork::Shell,
        Some("html" | "htm") => Artwork::Html,
        Some("css") => Artwork::Css,
        _ => Artwork::File,
    }
}

fn same(svg: &'static str) -> (&'static str, &'static str) {
    (svg, svg)
}

/// The Latte (light) and Mocha (dark) markup for one artwork.
fn flavors(artwork: Artwork) -> (&'static str, &'static str) {
    match artwork {
        Artwork::Folder => (
            include_str!("../../../resources/catppuccin-icons/latte/_folder.svg"),
            include_str!("../../../resources/catppuccin-icons/mocha/_folder.svg"),
        ),
        Artwork::FolderOpen => (
            include_str!("../../../resources/catppuccin-icons/latte/_folder_open.svg"),
            include_str!("../../../resources/catppuccin-icons/mocha/_folder_open.svg"),
        ),
        Artwork::File => (
            include_str!("../../../resources/catppuccin-icons/latte/_file.svg"),
            include_str!("../../../resources/catppuccin-icons/mocha/_file.svg"),
        ),
        Artwork::Rust => (
            include_str!("../../../resources/catppuccin-icons/latte/rust.svg"),
            include_str!("../../../resources/catppuccin-icons/mocha/rust.svg"),
        ),
        Artwork::Toml => (
            include_str!("../../../resources/catppuccin-icons/latte/toml.svg"),
            include_str!("../../../resources/catppuccin-icons/mocha/toml.svg"),
        ),
        Artwork::Markdown => (
            include_str!("../../../resources/catppuccin-icons/latte/markdown.svg"),
            include_str!("../../../resources/catppuccin-icons/mocha/markdown.svg"),
        ),
        Artwork::Json => (
            include_str!("../../../resources/catppuccin-icons/latte/json.svg"),
            include_str!("../../../resources/catppuccin-icons/mocha/json.svg"),
        ),
        Artwork::JavaScript => (
            include_str!("../../../resources/catppuccin-icons/latte/javascript.svg"),
            include_str!("../../../resources/catppuccin-icons/mocha/javascript.svg"),
        ),
        Artwork::TypeScript => (
            include_str!("../../../resources/catppuccin-icons/latte/typescript.svg"),
            include_str!("../../../resources/catppuccin-icons/mocha/typescript.svg"),
        ),
        Artwork::Python => (
            include_str!("../../../resources/catppuccin-icons/latte/python.svg"),
            include_str!("../../../resources/catppuccin-icons/mocha/python.svg"),
        ),
        Artwork::Yaml => (
            include_str!("../../../resources/catppuccin-icons/latte/yaml.svg"),
            include_str!("../../../resources/catppuccin-icons/mocha/yaml.svg"),
        ),
        Artwork::Shell => (
            include_str!("../../../resources/catppuccin-icons/latte/bash.svg"),
            include_str!("../../../resources/catppuccin-icons/mocha/bash.svg"),
        ),
        Artwork::Html => (
            include_str!("../../../resources/catppuccin-icons/latte/html.svg"),
            include_str!("../../../resources/catppuccin-icons/mocha/html.svg"),
        ),
        Artwork::Css => (
            include_str!("../../../resources/catppuccin-icons/latte/css.svg"),
            include_str!("../../../resources/catppuccin-icons/mocha/css.svg"),
        ),
        Artwork::Link => same(include_str!(
            "../../../resources/atom-material-icons/core/link.svg"
        )),
        Artwork::Loading => same(include_str!(
            "../../../resources/atom-material-icons/core/loading.svg"
        )),
        Artwork::Warning => same(include_str!(
            "../../../resources/atom-material-icons/core/warning.svg"
        )),
        Artwork::Error => same(include_str!(
            "../../../resources/atom-material-icons/core/error.svg"
        )),
    }
}

fn markup(artwork: Artwork, dark: bool) -> &'static str {
    let (latte, mocha) = flavors(artwork);
    if dark { mocha } else { latte }
}

pub(super) fn source(
    kind: &TreeProjectionKind,
    name: &str,
    expanded: bool,
    symlink: bool,
) -> ImageSrc {
    ImageSrc::svg_markup(markup(artwork(kind, name, expanded, symlink), dark()))
}

/// The artwork of a plain file named `name`: the dock's file tab draws exactly
/// what the Files tree draws for that file.
pub fn file_source(name: &str) -> ImageSrc {
    source(&TreeProjectionKind::File, name, false, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catppuccin_file_artwork_is_bounded_and_unknown_names_keep_fallback() {
        for (name, expected) in [
            ("lib.rs", Artwork::Rust),
            ("Cargo.toml", Artwork::Toml),
            ("README.md", Artwork::Markdown),
            ("settings.json", Artwork::Json),
            ("settings.jsonc", Artwork::Json),
            ("main.js", Artwork::JavaScript),
            ("main.ts", Artwork::TypeScript),
            ("main.py", Artwork::Python),
            ("ci.yml", Artwork::Yaml),
            ("run.sh", Artwork::Shell),
            ("index.html", Artwork::Html),
            ("main.css", Artwork::Css),
            ("unknown.banana", Artwork::File),
            ("LICENSE", Artwork::File),
        ] {
            assert_eq!(
                artwork(&TreeProjectionKind::File, name, false, false),
                expected
            );
            for dark in [false, true] {
                let svg = markup(expected, dark);
                assert!(svg.contains("<svg"));
                assert!(
                    !svg.contains("currentColor"),
                    "Catppuccin fills are fixed per flavor, not templates"
                );
            }
            assert_ne!(
                markup(expected, false),
                markup(expected, true),
                "Latte and Mocha are distinct drawings"
            );
        }
    }

    #[test]
    fn status_and_symlink_precedence_survive_filename_associations() {
        for (kind, expanded, symlink, expected) in [
            (TreeProjectionKind::Directory, false, false, Artwork::Folder),
            (
                TreeProjectionKind::Directory,
                true,
                false,
                Artwork::FolderOpen,
            ),
            (TreeProjectionKind::Directory, true, true, Artwork::Link),
            (TreeProjectionKind::File, false, true, Artwork::Link),
            (TreeProjectionKind::Loading, true, true, Artwork::Loading),
            (
                TreeProjectionKind::Error {
                    error: crate::WorkspaceError::Denied,
                },
                true,
                true,
                Artwork::Error,
            ),
            (
                TreeProjectionKind::UnsupportedFilename { count: 2 },
                false,
                true,
                Artwork::Warning,
            ),
            (TreeProjectionKind::Sentinel, false, false, Artwork::File),
        ] {
            assert_eq!(artwork(&kind, "lib.rs", expanded, symlink), expected);
        }
        for folder in [Artwork::Folder, Artwork::FolderOpen] {
            for dark in [false, true] {
                let svg = markup(folder, dark);
                assert!(svg.contains("<svg"));
                assert!(
                    !svg.contains("currentColor"),
                    "Catppuccin folders are fixed per flavor, not templates"
                );
            }
            assert_ne!(markup(folder, false), markup(folder, true));
        }
    }
}
