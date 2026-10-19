//! Shared syntax resources and worker-local incremental parsing.
mod bundled;
pub mod registry;
pub mod parsing;
pub use registry::{LanguageInfo, ResourceDiagnostic, ResourceKind, ResourceRegistry, ResourceStatus, ThemeInfo};
#[cfg(test)]
mod tests;
