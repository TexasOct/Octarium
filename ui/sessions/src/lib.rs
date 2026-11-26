//! The Sessions feature: one [`controller::SessionController`] per workspace,
//! the retained transcript scroll/paging/follow view in [`transcript`], and the
//! composer's UI-thread protocol in [`composer`].
//!
//! The controller owns the workspace observation, permission responding
//! interest and the single draft/queue/action/inspection custody for its
//! retained sessions, and hands views a weak [`controller::SessionHandle`].
//! Backend owns execution; there is no renderer host generic and no second
//! session owner.
pub mod composer;
pub mod context_usage;
pub mod controller;
pub mod history_feedback;
pub mod row;
pub mod transcript;

pub(crate) const COMPACT_COMMAND: &str = "compact";
