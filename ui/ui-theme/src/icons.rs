//! Octarium's product icon family and the asset source that installs it.
//!
//! Every drawing uses one family grid: a 24 unit box and one outline stroke of
//! 1.65 with round caps and joins. Artwork comes from two established sources —
//! the Quiet preview drawings and the Lucide set the icon catalog ships — so
//! margins, containers and internal spacing are the ones those features already
//! use instead of a hand-drawn approximation. Kit keeps owning icon names and
//! behavior; these files replace the artwork rendered by chrome, navigation,
//! transcript, inspector and overlays so the whole product shows one family.
//! Filled drawings such as `resources/icons/star-fill.svg` carry state, not
//! decoration.
//!
//! The Files tree's Atom Material artwork (7 tracked SVGs under
//! `octarium-ui-files/resources/atom-material-icons/`) is separate from this
//! family and currently has no code consumer; nothing here replaces it. A feature
//! that starts rendering a Kit icon absent from [`DRAWINGS`] adds its drawing
//! here instead of accepting the Kit artwork's heavier stroke.
//!
//! This module is neutral data: the family grid, the embedded drawings and the
//! path lookup carry no renderer type. A renderer adapter owns installation
//! (asset source, image decode) and maps [`drawing`] into its own asset API.

/// One embedded drawing: the icon name and its SVG source.
///
/// Sorted by name, which [`drawing`] relies on. Keep the list in step with the
/// icon names the application renders; the UI architecture guard fails when a
/// used name has no drawing.
macro_rules! drawings {
    ($($name:literal),* $(,)?) => {
        &[$((
            $name,
            include_bytes!(concat!("../resources/icons/", $name, ".svg")) as &[u8],
        )),*]
    };
}

pub const DRAWINGS: &[(&str, &[u8])] = drawings![
    "arrow-down",
    "arrow-right",
    "arrow-up",
    "asterisk",
    "ban",
    "book-open",
    "bot",
    "brain",
    "brain-circuit",
    "calendar",
    "case-sensitive",
    "check",
    "chevron-down",
    "chevron-left",
    "chevron-right",
    "chevron-up",
    "chevrons-up-down",
    "circle-check",
    "circle-gauge",
    "circle-minus",
    "circle-x",
    "clock",
    "close",
    "code",
    "columns-2",
    "copy",
    "dash",
    "ellipsis",
    "external-link",
    "eye",
    "eye-off",
    "file",
    "file-plus",
    "file-text",
    "files",
    "folder",
    "folder-open",
    "folder-plus",
    "git-branch",
    "globe",
    "image",
    "import",
    "inbox",
    "info",
    "inspector",
    "layout-dashboard",
    "list",
    "loader",
    "loader-circle",
    "maximize",
    "message-square",
    "minimize",
    "minus",
    "moon",
    "palette",
    "panel-bottom",
    "panel-bottom-open",
    "panel-left",
    "panel-left-close",
    "panel-left-open",
    "panel-right",
    "panel-right-close",
    "panel-right-open",
    "paperclip",
    "pause",
    "pencil",
    "plus",
    "refresh-cw",
    "replace",
    "rows-2",
    "save",
    "search",
    "server",
    "settings",
    "settings-2",
    "sort-ascending",
    "sort-descending",
    "square",
    "square-terminal",
    "star",
    "star-fill",
    "sun",
    "terminal",
    "trash",
    "triangle-alert",
    "undo-2",
    "user",
    "window-close",
    "window-maximize",
    "window-minimize",
    "window-restore",
    "worktree",
    "wrench",
];

/// The family drawing for the asset path Kit asks for, if this family owns it.
pub fn drawing(path: &str) -> Option<&'static [u8]> {
    let name = path.strip_prefix("icons/")?.strip_suffix(".svg")?;
    DRAWINGS
        .binary_search_by(|(candidate, _)| (*candidate).cmp(name))
        .ok()
        .map(|index| DRAWINGS[index].1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Drawings that state something by fill instead of stroke alone.
    const FILLED: &[&str] = &["star-fill"];

    #[test]
    fn drawings_are_sorted_and_unique() {
        for pair in DRAWINGS.windows(2) {
            assert!(
                pair[0].0 < pair[1].0,
                "{} must sort before {}",
                pair[0].0,
                pair[1].0
            );
        }
    }

    #[test]
    fn drawings_answer_only_kit_icon_paths() {
        assert!(drawing("icons/plus.svg").is_some());
        assert!(drawing("icons/brain.svg").is_some());
        assert!(drawing("icons/brain-circuit.svg").is_some());
        assert!(drawing("plus.svg").is_none());
        assert!(drawing("icons/plus.png").is_none());
        assert!(drawing("other/plus.svg").is_none());
    }

    #[test]
    fn modern_foundation_icons_are_registered_and_close_is_reused() {
        for name in [
            "sun",
            "moon",
            "list",
            "circle-gauge",
            "image",
            "close",
            "wrench",
        ] {
            assert!(drawing(&format!("icons/{name}.svg")).is_some(), "{name}");
        }
    }

    #[test]
    fn drawings_keep_the_product_outline_geometry() {
        for (name, bytes) in DRAWINGS {
            let path = format!("icons/{name}.svg");
            let svg = std::str::from_utf8(bytes).expect("drawing is UTF-8");
            assert!(svg.starts_with("<svg xmlns="), "{path} is not an SVG");
            for attribute in [
                "viewBox=\"0 0 24 24\"",
                "stroke=\"currentColor\"",
                "stroke-width=\"1.65\"",
                "stroke-linecap=\"round\"",
                "stroke-linejoin=\"round\"",
            ] {
                assert!(svg.contains(attribute), "{path} must declare {attribute}");
            }
            let fill = if FILLED.contains(name) {
                "fill=\"currentColor\""
            } else {
                "fill=\"none\""
            };
            assert!(svg.contains(fill), "{path} must declare {fill}");
            assert!(
                !svg.contains('#'),
                "{path} must stay tintable instead of naming a color"
            );
        }
    }
}
