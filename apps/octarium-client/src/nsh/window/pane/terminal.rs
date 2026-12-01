//! Retained terminal tab projection shared by window state and the dock host.
//!
//! The projection and its tab presentation live in `octarium-ui-terminal`; the
//! window only keeps the map keyed by terminal binding request.
pub(crate) use octarium_ui_terminal::view::TabProjection as Projection;
