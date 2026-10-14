//! Application-owned Syntect resources and the retained GPUI editor seam.
//!
//! Construction and resource candidates run on the background executor. The
//! settings/Files owners observe `ResourceChanged` and call `EditorSyntax::refresh`
//! on their existing editor; neither resource nor appearance changes set text.
// Stage boundary: consumed by the serial Files/settings delivery next.
#![allow(dead_code)]
#![allow(unused_imports)]

mod adapter;
mod bundled;
mod parsing;
mod registry;
mod service;

#[cfg(test)]
pub(crate) use adapter::ReplyGate;
pub(crate) use adapter::{EditorSyntax, SyntaxAppearance};
pub(crate) use registry::{
    LanguageInfo, ResourceDiagnostic, ResourceKind, ResourceRegistry, ResourceStatus, ThemeInfo,
};
pub(crate) use service::{ResourceChanged, SyntaxResources};

#[cfg(test)]
mod tests;
