//! Original scoped request ownership; actual completion establishes eligibility.
use minipi_api::{Query, QueryResult, RequestHandle, RequestPoll, WorkspaceKey};
use minipi_backend::app::WorkspaceAcquireToken;

use crate::startup::NativeStartupResources;
pub struct SeedDiscovery {
    handle: minipi_api::BackendHandle,
    prior: Option<minipi_backend::workspaces::dock::WorkspaceSnapshot>,
    request: RequestHandle<QueryResult>,
    token: WorkspaceAcquireToken,
    workspace: WorkspaceKey,
    cancelled: bool,
    settled: bool,
}
pub use minipi_ui_app::client::DiscoveryReadback as SeedReadback;
impl minipi_ui_app::client::SessionDiscovery for NativeStartupResources {
    fn begin_discovery(
        &self,
    ) -> Result<Option<Box<dyn minipi_ui_app::client::DiscoveryRequest<Self>>>, String> {
        if self.0.selected.is_none() {
            return Ok(None);
        }
        self.begin_seed_discovery().map(|request| {
            Some(Box::new(request) as Box<dyn minipi_ui_app::client::DiscoveryRequest<Self>>)
        })
    }
}
impl minipi_ui_app::client::DiscoveryRequest<NativeStartupResources> for SeedDiscovery {
    fn poll(&mut self, resources: &NativeStartupResources) -> Result<Option<SeedReadback>, String> {
        SeedDiscovery::poll(self, resources)
    }
    fn cancel(&mut self) -> Result<minipi_api::Cancellation, String> {
        SeedDiscovery::cancel(self)
    }
}
impl NativeStartupResources {
    pub fn begin_seed_discovery(&self) -> Result<SeedDiscovery, String> {
        let scope = self
            .0
            .selected
            .as_ref()
            .ok_or("No selected workspace acquisition")?;
        let owner = self
            .0
            .owner
            .as_ref()
            .ok_or("Backend owner is unavailable")?;
        if !owner.0.workspace_tokens().contains(&scope.token) {
            return Err("workspace acquisition is no longer current".into());
        }
        let handle = owner
            .0
            .workspace_handle(&scope.workspace)
            .map_err(|error| error.to_string())?;
        let request = handle
            .query(Query::DiscoverSessions {
                workspace: scope.workspace.clone(),
            })
            .map_err(|error| error.to_string())?;
        Ok(SeedDiscovery {
            handle,
            prior: self
                .0
                .writer
                .metadata
                .snapshots
                .get(&scope.workspace.workspace)
                .cloned(),
            request,
            token: scope.token.clone(),
            workspace: scope.workspace.clone(),
            cancelled: false,
            settled: false,
        })
    }
}
impl SeedDiscovery {
    pub fn cancel(&mut self) -> Result<minipi_api::Cancellation, String> {
        self.cancelled = true;
        self.handle
            .cancel(self.request.id())
            .map_err(|error| error.to_string())
    }
    pub fn poll(
        &mut self,
        resources: &NativeStartupResources,
    ) -> Result<Option<SeedReadback>, String> {
        if self.settled {
            return Ok(None);
        }
        let valid =
            resources.0.selected.as_ref().is_some_and(|scope| {
                scope.token == self.token && scope.workspace == self.workspace
            }) && resources.0.owner.as_ref().is_some_and(|owner| {
                owner.0.workspace_tokens().contains(&self.token)
                    && owner.0.workspace_handle(&self.workspace).is_ok()
            });
        if !valid {
            self.cancelled = true;
        }
        let RequestPoll::Ready(result) =
            self.request.try_poll().map_err(|error| error.to_string())?
        else {
            return Ok(None);
        };
        self.settled = true;
        if self.cancelled {
            return Err("discovery adoption cancelled or scope retired".into());
        }
        let QueryResult::Sessions(records) = result.map_err(|error| error.to_string())? else {
            return Err("unexpected discovery result".into());
        };
        let metadata = &resources.0.writer.metadata;
        let mut owned = Vec::new();
        let mut unowned = Vec::new();
        for record in records {
            if record.key.workspace != self.workspace || record.key.session != record.summary.id {
                return Err("catalog record disagrees with current scope".into());
            }
            match metadata.session_owner(&record.summary.id) {
                Some(owner) if owner == &self.workspace.workspace => owned.push(record.summary),
                None => unowned.push(record.summary),
                _ => {}
            }
        }
        let catalog = owned
            .iter()
            .map(|summary| (summary.id.clone(), summary.clone()))
            .collect();
        let eligible = self
            .prior
            .as_ref()
            .map(|snapshot| {
                crate::capture::restored_with_catalog(snapshot, metadata, Some(&catalog)).sessions
            })
            .unwrap_or_default();
        Ok(Some(SeedReadback {
            catalog: minipi_ui_app::client::DiscoveredCatalog { owned, unowned },
            eligible,
        }))
    }
}
impl Drop for SeedDiscovery {
    fn drop(&mut self) {
        if !self.settled {
            let _ = self.handle.cancel(self.request.id());
        }
    }
}
