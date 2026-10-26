//! Shared syntax resources, worker-local incremental parsing, and the retained
//! editor highlight adapter with its application resource service.
mod bundled;
mod editor;
pub mod parsing;
mod readonly;
pub mod registry;
pub use editor::{
    EditorSyntax, ResourceChanged, SyntaxAppearance, SyntaxDispatch, SyntaxReply, SyntaxResources,
};
pub use readonly::{ForegroundHighlights, ReadonlySyntax, set_readonly_resources};
pub use registry::{
    LanguageInfo, ResourceDiagnostic, ResourceKind, ResourceRegistry, ResourceStatus, ThemeInfo,
};
#[cfg(test)]
mod tests;
