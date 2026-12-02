//! The Git NSH panes: status drawer, commit graph, commit detail and the
//! tiled Git window.
//!
//! Panes read the App's published model through [`GitModel`] on the App's own
//! signal, so tracked and untracked reads keep the App's semantics. Every
//! action that leaves this feature is a closure the App injects.
use std::rc::Rc;

use octarium_i18n::message::UiText;
use octarium_ui_theme::design::FeedbackLevel;

pub mod git;

/// What the Git panes read from the App's published model. Geometry, surface
/// and window custody belong to the App; these bodies only fill a pane.
pub trait GitModel: Clone + 'static {
    fn git(&self) -> &crate::reader::GitView;

    /// A local composition pin that suppresses preview reads, if the host has
    /// one; older adapters simply never block.
    fn composing(&self) -> bool {
        false
    }
}

/// Host-owned notification delivery for immediate Git action refusals.
#[derive(Clone)]
pub struct GitFeedback(pub Rc<dyn Fn(UiText, FeedbackLevel)>);

/// Route retained failures through the host without mounting a notice row.
pub(crate) fn observe_error(read: impl Fn() -> Option<String> + 'static) {
    use nsh_core::prelude::*;

    let notify = use_context::<GitFeedback>();
    let last = std::cell::RefCell::new(None);
    effect(move || {
        let next = read().filter(|error| !error.is_empty());
        if *last.borrow() != next {
            if let (Some(notify), Some(error)) = (&notify, &next) {
                (notify.0)(UiText::verbatim(error), FeedbackLevel::Error);
            }
            *last.borrow_mut() = next;
        }
    });
}
