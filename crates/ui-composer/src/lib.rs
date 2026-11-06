//! Draft-composer surface: frame geometry, toolbar and the attachment rail.
//!
//! Input presentation is shared with the other product fields in
//! `octarium-component`; this crate owns the composer frame, its toolbar and the
//! attachment rail, while features retain their editors, drafts and commands.
pub use octarium_component::input::{input, textarea};

pub mod attachments;
pub mod composer;
