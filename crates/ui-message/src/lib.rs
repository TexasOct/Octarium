//! Production transcript projection and prepared payloads for native painting.
//! Source correspondence, tool pairing and completion handoff have one owner;
//! mounted NSH views own focus, selection, disclosure and scroll geometry.
use octarium_domain as domain;
use octarium_i18n as i18n;
type SharedString = std::sync::Arc<str>;

pub mod content;
pub mod groups;
pub mod input;
pub mod locale;
pub use input as transcript_input;
pub mod presentation;
mod skill;
mod tool_summary;
pub mod work_time;
