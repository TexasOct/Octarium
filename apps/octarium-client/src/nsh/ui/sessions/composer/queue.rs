//! Display only: original workers own Stop, recovery claims, persistence and ACK.
use nsh_core::prelude::*;

use crate::nsh::ui::{
    shell::style::{self, ColorRole},
    state::ViewState,
};

pub(super) fn status(state: ViewState) -> impl IntoElement {
    text(move || {
        let Some(row) = state.current.get() else {
            return String::new();
        };
        [
            Some(row.recovery_status),
            row.permission_timeout,
            Some(row.stop.status),
        ]
        .into_iter()
        .flatten()
        .filter(|status| !status.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
    })
    .text_xs()
    .text_color(style::color(ColorRole::Muted))
}
