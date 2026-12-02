//! Composition root for built-in resource kinds.
//!
//! Behavior that reads an item's payload lives here, so drag, placement,
//! closing and persistence can ask by kind id without matching the identity
//! enum themselves.
pub(crate) mod close;
pub(crate) mod drag;
pub(crate) mod pane;
pub(crate) mod persistence;
pub(crate) mod primary;
pub(crate) mod restore;
pub(crate) mod select;
