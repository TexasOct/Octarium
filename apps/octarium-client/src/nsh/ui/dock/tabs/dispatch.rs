//! One static dispatch from a pane item to the feature tab that draws it.
//!
//! No `dyn` and no registry: the three feature crates own their decoration, and
//! this is the only `match PaneItem` that builds a tab.
use nsh_core::prelude::IntoElement;
use nsh_core::prelude::{AnyElement, Memo};
use octarium_ui_surface::window::tab::Tab;
use octarium_ui_theme::style::StatusLight;

use super::resource::Context;
use crate::nsh::window::pane::item::PaneItem;

pub(super) fn decoration(
    item: &PaneItem,
    cx: &Context<'_>,
    status: Memo<StatusLight>,
) -> AnyElement {
    super::resource::tab(item, cx, Some(status)).map_or_else(
        || nsh_core::prelude::view().into_element(),
        |tab| tab.decoration(),
    )
}
