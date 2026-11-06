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
//! The Files tree keeps its own Atom Material artwork in `octarium-ui-files`;
//! nothing here replaces file-type or folder artwork in that tree. A feature
//! that starts rendering a Kit icon absent from [`DRAWINGS`] adds its drawing
//! here instead of accepting the Kit artwork's heavier stroke.

use std::borrow::Cow;

use gpui_kit::{AssetSource, Result, SharedString};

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

const DRAWINGS: &[(&str, &[u8])] = drawings![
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
    "file-text",
    "files",
    "folder",
    "folder-open",
    "git-branch",
    "globe",
    "import",
    "inbox",
    "info",
    "inspector",
    "layout-dashboard",
    "loader",
    "loader-circle",
    "maximize",
    "message-square",
    "minimize",
    "minus",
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
    "settings",
    "settings-2",
    "sort-ascending",
    "sort-descending",
    "square",
    "square-terminal",
    "star",
    "star-fill",
    "terminal",
    "trash",
    "triangle-alert",
    "undo-2",
    "user",
    "window-close",
    "window-maximize",
    "window-minimize",
    "window-restore",
];

/// The family drawing for the asset path Kit asks for, if this family owns it.
fn drawing(path: &str) -> Option<&'static [u8]> {
    let name = path.strip_prefix("icons/")?.strip_suffix(".svg")?;
    DRAWINGS
        .binary_search_by(|(candidate, _)| (*candidate).cmp(name))
        .ok()
        .map(|index| DRAWINGS[index].1)
}

/// Application asset source: the Octarium family over the Kit icon catalog.
///
/// Install it at the executable boundary with `application().with_assets(..)`.
/// Paths this family owns keep their Kit name and change only their artwork;
/// every other Kit asset, including icons a feature has not adopted yet, keeps
/// loading from [`gpui_kit::assets::AllAssets`].
#[derive(Clone, Copy, Debug, Default)]
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match drawing(path) {
            Some(bytes) => Ok(Some(Cow::Borrowed(bytes))),
            None => gpui_kit::assets::AllAssets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        gpui_kit::assets::AllAssets.list(path)
    }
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

    #[test]
    fn drawings_rasterize_through_the_gpui_renderer() {
        use std::sync::Arc;

        let renderer = gpui_kit::SvgRenderer::new(Arc::new(Assets));
        for (name, bytes) in DRAWINGS {
            let image = renderer
                .render_single_frame(bytes, 1.)
                .unwrap_or_else(|error| panic!("{name} does not rasterize: {error}"));
            let pixels = image.as_bytes(0).expect("one frame");
            let lit = pixels
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|pixel| pixel[3] > 0)
                .count();
            assert!(lit >= 4, "{name} paints {lit} pixels; drawing is empty");
        }
    }

    #[test]
    fn assets_replace_family_paths_and_keep_the_kit_catalog() {
        let assets = Assets;
        let plus = assets
            .load("icons/plus.svg")
            .expect("family path loads")
            .expect("family path exists");
        assert_eq!(plus.as_ref(), drawing("icons/plus.svg").expect("owned"));

        let activity = assets
            .load("icons/activity.svg")
            .expect("Kit path loads")
            .expect("Kit path exists");
        let kit = gpui_kit::assets::AllAssets
            .load("icons/activity.svg")
            .expect("Kit load")
            .expect("Kit path exists");
        assert_eq!(activity, kit, "unowned paths keep the Kit artwork");

        let listed = assets.list("icons/").expect("catalog listing");
        assert!(listed.iter().any(|name| name.as_ref() == "icons/plus.svg"));
        assert!(
            listed
                .iter()
                .any(|name| name.as_ref() == "icons/activity.svg"),
            "listing still exposes icons the family does not own"
        );
    }
}
