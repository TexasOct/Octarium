//! Per-window overlay custody. Popup-content owners retain leases through exit;
//! native above-scene surfaces keep their runtime, input and focus ownership.
use std::{cell::Cell, rc::Rc};

use nsh_core::prelude::*;

#[derive(Clone, Copy)]
pub struct Occlusion(Signal<usize>);

impl Occlusion {
    pub fn install() -> Self {
        let owner = Self(signal(0));
        provide_context(owner);
        owner
    }
    pub fn blocked(self) -> bool {
        self.0.try_get().is_some_and(|count| count > 0)
    }
}

#[derive(Clone)]
pub struct Lease(Rc<LeaseState>);
struct LeaseState {
    owner: Option<Occlusion>,
    active: Cell<bool>,
}
impl LeaseState {
    fn set(&self, active: bool) {
        if self.active.replace(active) == active {
            return;
        }
        if let Some(owner) = self.owner {
            // Root-owned signals may already be disposed when a popup's owner
            // cleans up. Never read reactively or panic during late release.
            untracked(|| {
                if let Some(count) = owner.0.try_get() {
                    owner.0.try_set(if active {
                        count + 1
                    } else {
                        count.saturating_sub(1)
                    });
                }
            });
        }
    }
}
impl Lease {
    pub fn new() -> Self {
        let lease = Self(Rc::new(LeaseState {
            owner: use_context::<Occlusion>(),
            active: Cell::new(false),
        }));
        let cleanup_lease = lease.clone();
        cleanup(move || cleanup_lease.set(false));
        lease
    }
    pub fn set(&self, active: bool) {
        self.0.set(active);
    }
}
impl Default for Lease {
    fn default() -> Self {
        Self::new()
    }
}
impl Drop for LeaseState {
    fn drop(&mut self) {
        self.set(false);
    }
}

/// FIRST child inside Menu's lazy popup content, never beside its trigger.
/// The framework binds this owner before inserting the overlay, retains it
/// through exit/reopen, and disposes it even when lifecycle Open was canceled.
pub fn menu() -> nsh_base::MenuElement {
    nsh_base::menu().child(content_guard())
}
fn content_guard() -> impl IntoElement {
    when(
        || true,
        || {
            modal();
        },
    )
}

/// Held for the mounted modal owner's complete lifetime.
pub fn modal() {
    let lease = Lease::new();
    lease.set(true);
}

#[cfg(test)]
mod tests;
