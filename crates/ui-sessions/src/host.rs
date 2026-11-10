//! Host seam for the session controller (renderer-neutral, statically dispatched).
//!
//! The controller owns client-side decisions (opening/closing, queue control,
//! typed commands, drafting); a renderer supplies only what the controller cannot
//! know: how to wake a frame, how to create the resource/panel pair, and how to
//! deliver five panel commands. Those are the three traits below.
//!
//! Zero-overhead contract (see
//! `docs/plans/11-06-nsh-ui-migration/design-host-trait-and-startup-seam.md` §4):
//!
//! - Every callback is a **generic** parameter, so a concrete host is monomorphized and inlined: no
//!   `dyn`, no per-call boxing, no vtable.
//! - Handles are `Copy`: the GPUI adapter's `Entity<T>` is `Copy`, and the neutral test host uses
//!   an arena index, so passing a handle costs a register move.
//! - `update` mutates in place through `&mut`; nothing clones a `SessionResource` just to satisfy
//!   the seam.
//!
//! The traits are deliberately **not** object-safe. That is what keeps the seam a
//! compile-time replacement instead of a runtime plugin layer.

use octarium_api::commands::QueuePayload;
use octarium_domain::{session::DraftMode, settings::locale::SupportedLocale};

use crate::resource::SessionResource;

/// Host capabilities the controller needs. One implementation exists per renderer.
pub trait SessionHost {
    /// Handle to one session's retained resource state.
    type Resource: SessionResourceHandle;
    /// Handle to one session's panel (the view that receives commands).
    type Panel: SessionPanelPort;

    /// Schedule one frame for this controller. Implementations forward directly.
    fn notify(&self);

    /// Create the retained resource for a newly opened session.
    fn create_resource(&self, init: impl FnOnce(&mut SessionResource)) -> Self::Resource;

    /// Create the panel for a newly opened session.
    fn create_panel(&self, init: impl FnOnce(&mut Self::Panel)) -> Self::Panel;
}

/// Read/write access to one session's retained resource.
///
/// `Copy` keeps handle passing free; `update` borrows in place so the controller
/// never clones the resource to hand it over.
pub trait SessionResourceHandle: Copy {
    fn read<R>(&self, f: impl FnOnce(&SessionResource) -> R) -> R;
    fn update<R>(&self, f: impl FnOnce(&mut SessionResource) -> R) -> R;
}

/// Commands the controller sends to one session's panel.
///
/// This is the intent, not the drawing: an adapter may defer the visible effect to
/// its next frame. `set_locale` in particular used to need a `Window`; the port says
/// "this session's locale changed" and the adapter decides how to realize it.
pub trait SessionPanelPort: Copy {
    /// Surface a command failure notice (verbatim text, already localized).
    fn show_command_failure(&self, detail: &str);
    /// Capture the current draft before queue state is replaced.
    fn prepare_queue_restoration(&self);
    /// Replace the queue cards and the busy flag.
    fn set_queue_cards(&self, cards: Vec<QueueCard>, busy: bool);
    /// Apply a locale change to copy already on screen.
    fn set_locale(&self, locale: SupportedLocale);
    /// Clear the busy flag after a queue action settles.
    fn finish_queue_action(&self);
}

/// One queued prompt, as the controller decides to show it.
///
/// Moved here from the retired `controller/queue.rs` because the panel port carries
/// it; it is plain data with no renderer type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueueCard {
    pub target: QueueTarget,
    pub mutable: bool,
    pub text: String,
    pub images: usize,
}

/// Exact identity of one queued prompt, for edit/delete/priority requests.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueueTarget {
    pub generation: u64,
    pub request: String,
    pub item: Option<octarium_api::identity::QueueItemId>,
}

/// Queue mutations a panel can request. The controller validates; the backend executes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueueAction {
    Edit,
    Delete,
    Priority,
    Resume,
}

/// The payload a restored queue item carries back into the draft.
pub type QueueRestore = QueuePayload;

/// The draft mode a queue action restores into.
pub type QueueMode = DraftMode;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_host::{TestHost, last_panel, notify_count, reset};

    #[test]
    fn handles_are_copy_and_deliver_panel_commands() {
        reset();
        let host = TestHost::new();
        let resource = host.create_resource(|resource| resource.draft_loading = true);
        let panel = host.create_panel(|panel| panel.set_locale(SupportedLocale::EnUs));

        let copy = resource;
        assert!(copy.read(|resource| resource.draft_loading));
        resource.update(|resource| resource.draft_loading = false);
        assert!(!copy.read(|resource| resource.draft_loading));

        panel.show_command_failure("busy");
        panel.prepare_queue_restoration();
        panel.set_queue_cards(Vec::new(), true);
        panel.finish_queue_action();

        let record = last_panel().expect("panel created");
        assert_eq!(record.failures, vec!["busy".to_owned()]);
        assert_eq!(record.prepared, 1);
        assert_eq!(record.finished, 1);
    }

    #[test]
    fn notify_is_forwarded_once_per_call() {
        reset();
        let host = TestHost::new();
        host.notify();
        host.notify();
        assert_eq!(notify_count(), 2);
    }

    #[test]
    fn queue_cards_carry_no_renderer_type() {
        let card = QueueCard {
            target: QueueTarget {
                generation: 7,
                request: "req".into(),
                item: None,
            },
            mutable: true,
            text: "next".into(),
            images: 2,
        };
        let moved = card.clone();
        assert_eq!(moved.target.generation, 7);
        assert_eq!(moved.images, 2);
    }
}
