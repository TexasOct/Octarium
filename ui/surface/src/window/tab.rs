//! Dock tab presentation contract.
//!
//! The host places, selects, drags and closes a tab row. A tab owns how it is
//! labelled and decorated: nothing here describes a resource kind, a mark or a
//! theme token.
use nsh_core::prelude::AnyElement;

/// One tab's presentation, supplied by the crate that owns the resource.
pub trait Tab {
    fn title(&self) -> String;
    /// The label used by close menus and confirmations; may differ from
    /// [`Tab::title`] while a loading or unnamed resource has a fallback.
    fn close_title(&self) -> String;
    fn accessibility(&self) -> String;
    fn dirty(&self) -> bool;
    /// The tab's own leading decoration, drawn on demand: a file icon, a
    /// status light over an agent brand, a terminal glyph.
    fn decoration(&self) -> AnyElement;
}
