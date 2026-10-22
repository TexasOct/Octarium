//! Request-scoped startup publication. Failed activation still publishes legacy UI.
use crate::ports::{StartupPort, StartupResources, WorkspacePort};

pub struct StartupPublication<R> {
    pending: Option<u64>,
    resources: Option<R>,
}

impl<R> StartupPublication<R> {
    pub fn into_resources(self) -> Option<R> {
        self.resources
    }
    pub fn pending(request_id: u64) -> Self {
        Self {
            pending: Some(request_id),
            resources: None,
        }
    }
    pub fn resources(&self) -> Option<&R> {
        self.resources.as_ref()
    }
    pub fn resources_mut(&mut self) -> Option<&mut R> {
        self.resources.as_mut()
    }
    /// Return obsolete resources to the caller for explicit cleanup.
    pub fn publish(&mut self, request_id: u64, resources: R) -> Result<(), R> {
        if self.pending != Some(request_id) {
            return Err(resources);
        }
        self.pending = None;
        self.resources = Some(resources);
        Ok(())
    }
}

impl<M, P: WorkspacePort, W, D> StartupPublication<StartupResources<M, P, W, D>> {
    pub fn resolve<S>(
        &mut self,
        request_id: u64,
        startup: S,
    ) -> Result<(), Box<StartupResources<M, P, W, D>>>
    where
        S: StartupPort<Resources = StartupResources<M, P, W, D>>,
    {
        let resources = startup.resolve(request_id);
        self.publish(resources.request_id, resources)
            .map_err(Box::new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_startup_returns_original_resources_without_replacing_current() {
        let original = std::sync::Arc::new(());
        let stale = std::sync::Arc::new(());
        let mut publication = StartupPublication::pending(7);
        publication.publish(7, original.clone()).unwrap();
        let returned = publication.publish(6, stale.clone()).unwrap_err();
        assert!(std::sync::Arc::ptr_eq(&returned, &stale));
        assert!(std::sync::Arc::ptr_eq(
            publication.resources().unwrap(),
            &original
        ));
        assert!(publication.publish(7, stale).is_err());
    }
}
