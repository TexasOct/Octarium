//! Mount window-owned session hosts without changing their ownership.
use nsh_core::prelude::*;

use crate::nsh::window::{ViewState, session::hosts::SessionHost};

/// Shared by the production flat layer and mounted probes. Key changes alone
/// add/remove bodies; placement, geometry and selection never rebuild a row.
pub(crate) fn retained<E: IntoElement + 'static>(
    state: ViewState,
    row: impl Fn(SessionHost) -> E + 'static,
) -> impl IntoElement {
    #[cfg(feature = "nsh-gpui")]
    let clips = crate::nsh::gpui::presentation::capture_clips();
    each(
        move || state.session_hosts(),
        |host| host.id.clone(),
        move |host, _| {
            #[cfg(feature = "nsh-gpui")]
            let _clips = clips.as_ref().map(|clips| clips.enter());
            let host = host.get_untracked();
            host.mount();
            row(host)
        },
    )
}
