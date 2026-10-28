//! Markdown adapts AST source/language into the shared readonly code leaf.
//! Direct tool payloads cross the same rendering seam without fabricated fences.
#[cfg(test)]
use gpui_kit::SharedString;

pub(super) use crate::readonly_code::CodeText;
#[cfg(test)]
use crate::readonly_code::{OBSERVATIONS, Observation};

#[cfg(test)]
mod tests;
