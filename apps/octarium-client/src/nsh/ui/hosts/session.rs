//! Mount window-owned session hosts without changing their ownership.
use nsh_core::prelude::*;

use crate::nsh::window::{ViewState, session::hosts::SessionHost};

/// Stable reading ownership is the logical session, not its SEND-sensitive
/// native composer incarnation. The caller keys/mounts composers independently.
pub(crate) fn readings<E: IntoElement + 'static>(
    state: ViewState,
    row: impl Fn(octarium_api::SessionKey, Memo<Vec<SessionHost>>) -> E + 'static,
) -> impl IntoElement {
    #[cfg(feature = "nsh-gpui")]
    let clips = crate::nsh::gpui::presentation::capture_clips();
    let listing = state.clone();
    each(
        move || listing.session_instances(),
        |instance| instance.key.clone(),
        move |instance, _| {
            #[cfg(feature = "nsh-gpui")]
            let _clips = clips.as_ref().map(|clips| clips.enter());
            let instance = instance.get_untracked();
            let hosts = instance.hosts(&state);
            row(instance.key, hosts)
        },
    )
}

/// Shared by the production flat layer and mounted probes. Key changes alone
/// add/remove bodies; placement, geometry and selection never rebuild a row.
#[cfg(test)]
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
