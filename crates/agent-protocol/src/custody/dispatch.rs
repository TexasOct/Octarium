//! Owned, generation-local inhibition of host-managed automatic queue dispatch.

/// An owned inhibition token. Dropping it releases only the captured generation;
/// implementations must wake their owner rather than dispatch from `Drop`.
/// This is neither a transport receipt nor physical response-drain proof.
pub struct QueueDispatchHold {
    release: Option<Box<dyn FnOnce() + Send>>,
}

impl QueueDispatchHold {
    pub fn new(release: impl FnOnce() + Send + 'static) -> Self {
        Self {
            release: Some(Box::new(release)),
        }
    }
}

impl Drop for QueueDispatchHold {
    fn drop(&mut self) {
        if let Some(release) = self.release.take() {
            release();
        }
    }
}
