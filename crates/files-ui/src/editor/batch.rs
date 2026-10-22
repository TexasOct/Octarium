//! UI-owned all-resource capture preflight, separate from background persistence.
use super::RetainedEditor;
use crate::client::{DraftCapture, DraftPersisted, EditorStatus};
use gpui_kit::{App, Entity};
use minipi_domain::workspace::{WorkspaceFileId, WorkspaceId};
use std::collections::BTreeSet;
#[cfg(test)]
mod controls;

fn exact_unique_membership<T: Ord>(
    captured: impl IntoIterator<Item = T>,
    current: impl IntoIterator<Item = T>,
) -> bool {
    let captured: Vec<_> = captured.into_iter().collect();
    let current: Vec<_> = current.into_iter().collect();
    let captured_set: BTreeSet<_> = captured.iter().collect();
    let current_set: BTreeSet<_> = current.iter().collect();
    captured.len() == captured_set.len()
        && current.len() == current_set.len()
        && captured_set == current_set
}

pub struct DraftBatch {
    resources: Vec<(Entity<RetainedEditor>, u64)>,
    expected: Vec<(usize, WorkspaceId, WorkspaceFileId, u64)>,
}

pub struct DraftBatchJob {
    captures: Vec<Box<dyn DraftCapture>>,
}
impl DraftBatchJob {
    /// Background-only; original opaque drafts remain adapter-owned throughout.
    pub fn run(self) -> Result<Vec<DraftPersisted>, String> {
        self.captures
            .into_iter()
            .map(|capture| capture.persist())
            .collect()
    }
}

impl DraftBatch {
    pub fn capture(
        resources: &[Entity<RetainedEditor>],
        cx: &App,
    ) -> Result<(Self, DraftBatchJob), String> {
        if !exact_unique_membership(
            resources.iter().map(Entity::entity_id),
            resources.iter().map(Entity::entity_id),
        ) {
            return Err("Duplicate retained editor in draft capture".into());
        }
        let mut revisions = Vec::with_capacity(resources.len());
        let mut captures = Vec::new();
        let mut expected = Vec::new();
        for (index, entity) in resources.iter().enumerate() {
            let resource = entity.read(cx);
            revisions.push((entity.clone(), resource.edit_revision()));
            if let Some(capture) = resource.capture(cx)? {
                expected.push((
                    index,
                    capture.workspace().clone(),
                    capture.file().clone(),
                    capture.edit_revision(),
                ));
                captures.push(capture);
            }
        }
        Ok((
            Self {
                resources: revisions,
                expected,
            },
            DraftBatchJob { captures },
        ))
    }

    /// Includes clean editors that produced no draft. Exact resource membership
    /// and every edit revision are checked; a later Saving state refuses release.
    pub fn preflight(&self, current: &[Entity<RetainedEditor>], cx: &App) -> Result<(), String> {
        if !exact_unique_membership(
            self.resources.iter().map(|(entity, _)| entity.entity_id()),
            current.iter().map(Entity::entity_id),
        ) || self.resources.iter().any(|(entity, revision)| {
            !current
                .iter()
                .any(|candidate| candidate.entity_id() == entity.entity_id())
                || entity.read(cx).edit_revision() != *revision
                || matches!(entity.read(cx).status().status, EditorStatus::Saving)
        }) {
            return Err(
                "Editor changed while drafts were saved; retry the workspace switch".into(),
            );
        }
        Ok(())
    }

    /// Consume only a successful original job result, then revalidate the entire
    /// captured set before stopping retained owners. Caller removes its views
    /// only after this succeeds. Failure leaves every owner mounted and running.
    pub fn release(
        self,
        current: &[Entity<RetainedEditor>],
        receipts: Vec<DraftPersisted>,
        cx: &mut App,
    ) -> Result<(), String> {
        self.preflight(current, cx)?;
        if receipts.len() != self.expected.len()
            || self.expected.iter().zip(&receipts).any(
                |((_, workspace, file, revision), receipt)| {
                    workspace != &receipt.workspace
                        || file != &receipt.file
                        || revision != &receipt.edit_revision
                },
            )
        {
            return Err("Draft persistence acknowledgment does not match capture".into());
        }
        for ((index, _, _, _), receipt) in self.expected.iter().zip(&receipts) {
            self.resources[*index]
                .0
                .update(cx, |resource, _| resource.acknowledge_capture(receipt))?;
        }
        self.preflight(current, cx)?;
        for (entity, _) in self.resources {
            entity.update(cx, |resource, _| resource.stop());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::exact_unique_membership;
    #[test]
    fn duplicate_capture_cannot_hide_a_replaced_resource() {
        assert!(!exact_unique_membership([1, 1], [1, 2]));
        assert!(!exact_unique_membership([1, 2], [1, 1]));
        assert!(!exact_unique_membership([1, 1], [1, 1]));
        assert!(!exact_unique_membership([1, 2], [1, 3]));
        assert!(exact_unique_membership([1, 2], [2, 1]));
        assert!(exact_unique_membership(Vec::<u64>::new(), Vec::new()));
    }
}
