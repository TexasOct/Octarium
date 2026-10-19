//! Factory-local leases for original persisted draft payloads.
use minipi_backend::persistence::{DraftStore, FileDraft};
use minipi_domain::workspace::{WorkspaceFileId, WorkspaceId};
use minipi_files_ui::client::*;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

#[derive(Clone, Default)]
pub struct DraftDelivery {
    scope: DraftDeliveryScope,
    payloads: Arc<Mutex<HashMap<u64, FileDraft>>>,
}
impl DraftDelivery {
    pub fn claim(
        &self,
        ticket: &dyn DraftRestoreTicket,
        workspace: &WorkspaceId,
        file: &WorkspaceFileId,
    ) -> Result<FileDraft, String> {
        if !self.scope.same_scope(ticket.origin())
            || ticket.workspace() != workspace
            || ticket.file() != file
        {
            return Err("Foreign draft delivery".into());
        }
        let mut payloads = self
            .payloads
            .lock()
            .map_err(|_| "Draft delivery lock poisoned")?;
        let draft = payloads
            .get(&ticket.delivery_id())
            .ok_or("Draft delivery already consumed")?;
        if draft.workspace_id != *workspace
            || draft.file_id != *file
            || draft.revision != ticket.revision()
        {
            return Err("Draft delivery metadata changed".into());
        }
        Ok(payloads.remove(&ticket.delivery_id()).unwrap())
    }
    fn queue(&self, draft: FileDraft) -> Result<Box<dyn DraftRestoreTicket>, String> {
        let id = self.scope.allocate()?;
        let ticket = Ticket {
            registry: self.clone(),
            id,
            workspace: draft.workspace_id.clone(),
            file: draft.file_id.clone(),
            revision: draft.revision,
        };
        self.payloads
            .lock()
            .map_err(|_| "Draft delivery lock poisoned")?
            .insert(id, draft);
        Ok(Box::new(ticket))
    }
}
struct Ticket {
    registry: DraftDelivery,
    id: u64,
    workspace: WorkspaceId,
    file: WorkspaceFileId,
    revision: u64,
}
impl DraftRestoreTicket for Ticket {
    fn origin(&self) -> &DraftDeliveryScope {
        &self.registry.scope
    }
    fn delivery_id(&self) -> u64 {
        self.id
    }
    fn workspace(&self) -> &WorkspaceId {
        &self.workspace
    }
    fn file(&self) -> &WorkspaceFileId {
        &self.file
    }
    fn revision(&self) -> u64 {
        self.revision
    }
}
impl Drop for Ticket {
    fn drop(&mut self) {
        if let Ok(mut payloads) = self.registry.payloads.lock() {
            payloads.remove(&self.id);
        }
    }
}
pub struct LocalDraftSource {
    pub store: DraftStore,
    pub delivery: DraftDelivery,
}
struct Load {
    store: DraftStore,
    delivery: DraftDelivery,
    workspace: WorkspaceId,
}
impl WorkspaceDraftSource for LocalDraftSource {
    fn load_workspace(
        &self,
        workspace: &WorkspaceId,
    ) -> Result<Box<dyn WorkspaceDraftLoad>, String> {
        Ok(Box::new(Load {
            store: self.store.clone(),
            delivery: self.delivery.clone(),
            workspace: workspace.clone(),
        }))
    }
}
impl WorkspaceDraftLoad for Load {
    fn run(self: Box<Self>) -> Result<WorkspaceDrafts, String> {
        let (drafts, warnings) = self.store.load_workspace(&self.workspace);
        let drafts = drafts
            .into_iter()
            .map(|draft| self.delivery.queue(draft))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(WorkspaceDrafts {
            workspace: self.workspace,
            drafts,
            warnings,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn draft() -> FileDraft {
        FileDraft {
            workspace_id: WorkspaceId::parse("work").unwrap(),
            file_id: WorkspaceFileId::new("file.txt").unwrap(),
            revision: 7,
            text: "retained".into(),
            baseline_text: None,
            baseline_fingerprint: None,
            line_ending: minipi_backend::files::LineEnding::None,
            source_state: minipi_backend::persistence::DraftSourceState::Deleted,
        }
    }
    #[test]
    fn foreign_equal_ids_cannot_claim_or_drop_other_registry_payload() {
        let a = DraftDelivery::default();
        let b = DraftDelivery::default();
        let original = draft();
        let ta = a.queue(original.clone()).unwrap();
        let tb = b.queue(original.clone()).unwrap();
        assert_eq!(ta.delivery_id(), tb.delivery_id());
        assert!(
            b.claim(ta.as_ref(), &original.workspace_id, &original.file_id)
                .is_err()
        );
        drop(ta);
        assert!(a.payloads.lock().unwrap().is_empty());
        assert_eq!(b.payloads.lock().unwrap().len(), 1);
        assert_eq!(
            b.claim(tb.as_ref(), &original.workspace_id, &original.file_id)
                .unwrap()
                .text,
            "retained"
        );
        assert!(
            b.claim(tb.as_ref(), &original.workspace_id, &original.file_id)
                .is_err()
        );
        drop(tb);
        assert!(b.payloads.lock().unwrap().is_empty());
    }
    #[test]
    fn cancelled_load_drops_all_original_payloads() {
        let registry = DraftDelivery::default();
        let tickets = vec![
            registry.queue(draft()).unwrap(),
            registry.queue(draft()).unwrap(),
        ];
        assert_eq!(registry.payloads.lock().unwrap().len(), 2);
        drop(tickets);
        assert!(registry.payloads.lock().unwrap().is_empty());
    }
}
