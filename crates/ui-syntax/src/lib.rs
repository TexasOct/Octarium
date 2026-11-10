//! Toolkit-neutral syntax resources and worker-local incremental parsing.
//!
//! [`registry`] owns the grammar/theme inventory and diagnostics,
//! [`bundled`] embeds the production resources, and [`parsing`] exposes
//! incremental parsing over a shared UTF-8 [`parsing::SourceText`] with LF byte
//! offsets. Nothing here holds a renderer type, reactive state or editor
//! surface: the retired GPUI editor/readonly adapters (`editor::EditorSyntax`,
//! `readonly::ReadonlySyntax`, the appearance/dispatch DTOs and the parser reply
//! gate) were removed with the renderer, so a new adapter maps these types
//! instead of inheriting event wiring.

mod bundled;
pub mod parsing;
pub mod registry;

pub use registry::{
    LanguageInfo, ResourceDiagnostic, ResourceKind, ResourceRegistry, ResourceStatus, ThemeInfo,
};

#[cfg(test)]
mod tests;
