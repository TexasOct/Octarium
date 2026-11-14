//! Bounded original Atom Material file artwork, copied byte-for-byte with MIT
//! notices. Folders use the existing product outline SVGs/current theme color.
//! No generated theme loader, filesystem lookup or invented Git-state coloring.
use nsh_core::element::ImageSrc;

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

fn markup(artwork: Artwork) -> &'static str {
    match artwork {
        Artwork::Folder | Artwork::FolderOpen => {
            let path = if artwork == Artwork::FolderOpen {
                "icons/folder-open.svg"
            } else {
                "icons/folder.svg"
            };
            std::str::from_utf8(
                octarium_ui_theme::icons::drawing(path).expect("checked folder SVG"),
            )
            .expect("UTF-8 product artwork")
        }
        Artwork::File => include_str!("../../../resources/atom-material-icons/core/file.svg"),
        Artwork::Rust => include_str!("../../../resources/atom-material-icons/files/rust.svg"),
        Artwork::Toml => include_str!("../../../resources/atom-material-icons/files/toml.svg"),
        Artwork::Markdown => {
            include_str!("../../../resources/atom-material-icons/files/markdown.svg")
        }
        Artwork::Json => include_str!("../../../resources/atom-material-icons/files/json.svg"),
        Artwork::JavaScript => include_str!("../../../resources/atom-material-icons/files/js.svg"),
        Artwork::TypeScript => {
            include_str!("../../../resources/atom-material-icons/files/typeScript.svg")
        }
        Artwork::Python => include_str!("../../../resources/atom-material-icons/files/python.svg"),
        Artwork::Yaml => include_str!("../../../resources/atom-material-icons/files/yaml.svg"),
        Artwork::Shell => include_str!("../../../resources/atom-material-icons/files/shell.svg"),
        Artwork::Html => include_str!("../../../resources/atom-material-icons/files/html.svg"),
        Artwork::Css => include_str!("../../../resources/atom-material-icons/files/css.svg"),
        Artwork::Link => include_str!("../../../resources/atom-material-icons/core/link.svg"),
        Artwork::Loading => include_str!("../../../resources/atom-material-icons/core/loading.svg"),
        Artwork::Warning => include_str!("../../../resources/atom-material-icons/core/warning.svg"),
        Artwork::Error => include_str!("../../../resources/atom-material-icons/core/error.svg"),
    }
}

pub(super) fn source(
    kind: &TreeProjectionKind,
    name: &str,
    expanded: bool,
    symlink: bool,
) -> ImageSrc {
    ImageSrc::svg_markup(markup(artwork(kind, name, expanded, symlink)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn original_type_artwork_is_bounded_and_unknown_names_keep_fallback() {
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
            let svg = markup(expected);
            assert!(svg.contains("<svg"));
            assert!(
                !svg.contains("currentColor"),
                "original type fills are not templates"
            );
            if expected != Artwork::File {
                assert!(
                    svg.contains("MIT License"),
                    "embedded original copyright stays intact"
                );
            }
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
            let svg = markup(folder);
            assert!(svg.contains("fill=\"none\""));
            assert!(svg.contains("stroke=\"currentColor\""));
        }
    }
}
