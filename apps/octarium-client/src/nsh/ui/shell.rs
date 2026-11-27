//! Window chrome and responsive outer layout.
pub(crate) mod inspector;
pub(crate) mod layout;
#[cfg(feature = "gpui")]
pub(crate) mod material;
#[cfg(test)]
pub(crate) mod menu;
pub(crate) mod naming;
pub(crate) mod sidebar;
pub(crate) mod titlebar;
