//! Logging-only batch custody. Open receipts are not history-hydration readiness.
use std::collections::HashMap;

use octarium_logging::{EventSpec, FieldKind, FieldSpec, Level, LogScope, OperationOrigin};

use super::{SessionController, SessionId};
use crate::host::SessionHost;

static SUMMARY: EventSpec = EventSpec::new(
    "octarium::workspace",
    Level::Info,
    "workspace.sessions.restore.summary",
    "Session restoration open summary",
    &[
        FieldSpec::new("total", FieldKind::Unsigned),
        FieldSpec::new("opened", FieldKind::Unsigned),
        FieldSpec::new("failed", FieldKind::Unsigned),
        FieldSpec::new("abandoned", FieldKind::Unsigned),
        FieldSpec::new("duration_ms", FieldKind::Unsigned),
        FieldSpec::new("membership_closed", FieldKind::Boolean),
        FieldSpec::new("boundary", FieldKind::Label(&["backend_open_receipt"])),
        FieldSpec::new("scope", FieldKind::Label(&["attempted_opens"])),
        FieldSpec::new("attempts_observed", FieldKind::Boolean),
    ],
);
#[cfg(test)]
pub(crate) static INVENTORY: &[&EventSpec] = &[&SUMMARY];

pub(super) struct RestoreBatch {
    pub(super) scope: LogScope,
    pending: HashMap<SessionId, u64>,
    sealed: bool,
    opened: u64,
    failed: u64,
    abandoned: u64,
}

impl RestoreBatch {
    fn new(scope: LogScope) -> Self {
        Self {
            scope: scope.with_origin(OperationOrigin::Restore),
            pending: HashMap::new(),
            sealed: false,
            opened: 0,
            failed: 0,
            abandoned: 0,
        }
    }
}

impl<H: SessionHost + 'static> SessionController<H> {
    pub(crate) fn begin_restore_logging(&mut self, scope: LogScope) {
        if let Some(batch) = &mut self.restore_batch {
            // A new explicit restore can arrive while original receipts from
            // the same owner are still pending. Extend that unfinished batch.
            batch.sealed = false;
        } else {
            self.restore_batch = Some(RestoreBatch::new(scope));
        }
    }

    pub(crate) fn seal_restore_logging(&mut self) {
        if let Some(batch) = &mut self.restore_batch {
            batch.sealed = true;
        }
        self.finish_restore_logging();
    }

    pub(super) fn register_restore_open(&mut self, id: &SessionId, token: u64) -> Option<LogScope> {
        let batch = self.restore_batch.as_mut().filter(|batch| !batch.sealed)?;
        batch.pending.insert(id.clone(), token);
        Some(batch.scope.clone())
    }

    pub(super) fn observe_restore_open(
        &mut self,
        id: &SessionId,
        token: u64,
        result: RestoreOutcome,
    ) {
        let Some(batch) = &mut self.restore_batch else {
            return;
        };
        if batch.pending.get(id) != Some(&token) {
            return;
        }
        batch.pending.remove(id);
        match result {
            RestoreOutcome::Opened => batch.opened += 1,
            RestoreOutcome::Failed => batch.failed += 1,
            RestoreOutcome::Abandoned => batch.abandoned += 1,
        }
        self.finish_restore_logging();
    }

    fn finish_restore_logging(&mut self) {
        if !self
            .restore_batch
            .as_ref()
            .is_some_and(|batch| batch.sealed && batch.pending.is_empty())
        {
            return;
        }
        // Drop emits once. The same fallback records unobserved originals if
        // the final controller owner disappears before its receipts arrive.
        self.restore_batch.take();
    }
}

impl Drop for RestoreBatch {
    fn drop(&mut self) {
        // Abandonment means this observer cannot report the original outcome;
        // it does not claim the Backend cancelled or had no effects.
        let abandoned = self.abandoned + self.pending.len() as u64;
        let total = self.opened + self.failed + abandoned;
        if total == 0 {
            return;
        }
        self.scope.run(|| {
            octarium_logging::info!(
                &SUMMARY,
                total = unsigned(total),
                opened = unsigned(self.opened),
                failed = unsigned(self.failed),
                abandoned = unsigned(abandoned),
                boundary = label("backend_open_receipt"),
                scope = label("attempted_opens"),
                attempts_observed = boolean(abandoned == 0),
                membership_closed = boolean(self.sealed),
                duration_ms = unsigned(
                    self.scope
                        .started()
                        .elapsed()
                        .as_millis()
                        .min(u64::MAX as u128) as u64
                )
            );
        });
    }
}

pub(super) enum RestoreOutcome {
    Opened,
    Failed,
    Abandoned,
}

#[cfg(test)]
mod tests {
    #[test]
    fn event_inventory_is_valid() {
        octarium_logging::validate_inventory(super::INVENTORY).unwrap();
    }
}
