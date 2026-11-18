//! Display navigation is independent of operation epochs and native input custody.
//!
//! The vocabulary lives in `octarium_ui_message::navigation` so the saved-history
//! owner and the NSH reading surface share one definition.
pub(crate) use octarium_ui_message::navigation::{
    Navigation, NavigationIntent, NavigationView, ViewportAnchor,
};
