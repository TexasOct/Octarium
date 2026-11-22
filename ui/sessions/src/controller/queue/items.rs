//! Authoritative queue cards and original ChangeQueueItem observers. No local queue.
use std::{collections::HashMap, sync::Arc};

use octarium_api::{
    BackendHandle, Command, CommandResult, ErrorCode, RequestHandle, RequestPoll, ServiceId,
    SessionKey,
    commands::{QueueItemAction, QueueItemReceipt, QueueRecoveryKey},
    identity::QueueItemId,
    snapshots::SessionSnapshot,
};
use octarium_domain::RuntimeState;
use octarium_i18n::message::{MessageId, UiText, UiValue};

use super::control::{StopTarget, valid_request};
use crate::controller::drafts::composer::Composers;

#[derive(Clone, PartialEq, Eq)]
pub struct QueueCard {
    pub item: QueueItemId,
    pub mode: octarium_api::commands::PromptMode,
    pub text: String,
    pub image_count: usize,
    pub mutable: bool,
    pub resume: bool,
    pub priority: bool,
}
#[derive(Clone, PartialEq)]
pub struct QueueView {
    pub target: Option<StopTarget>,
    pub cards: Vec<QueueCard>,
    pub paused: bool,
    pub steering: bool,
    pub status: UiText,
}
pub struct QueueIntent {
    pub submission: u64,
    pub target: StopTarget,
    pub item: QueueItemId,
    pub action: QueueItemAction,
}
impl Default for QueueView {
    fn default() -> Self {
        Self {
            target: None,
            cards: Vec::new(),
            paused: false,
            steering: false,
            status: UiText::verbatim(""),
        }
    }
}
impl QueueView {
    pub fn permits(&self, intent: &QueueIntent) -> bool {
        self.target.as_ref() == Some(&intent.target)
            && self.cards.iter().any(|card| {
                card.item == intent.item
                    && card.mutable
                    && match intent.action {
                        QueueItemAction::Resume => card.resume,
                        QueueItemAction::Priority => card.priority,
                        QueueItemAction::Edit | QueueItemAction::Delete => true,
                    }
            })
    }
}
struct Original {
    target: StopTarget,
    item: QueueItemId,
    action: QueueItemAction,
    handle: RequestHandle<CommandResult>,
    terminal: bool,
    blocked: bool,
    receipt: Option<QueueItemReceipt>,
    restored: bool,
    revision: u64,
    status: UiText,
}
#[derive(Default)]
pub(crate) struct Items {
    originals: Vec<Original>,
    refresh: bool,
}
impl Items {
    pub(crate) fn take_refresh(&mut self) -> bool {
        std::mem::take(&mut self.refresh)
    }
    pub(crate) fn view(
        &self,
        snapshot: &SessionSnapshot,
        service: Option<&ServiceId>,
    ) -> QueueView {
        let target = service.and_then(|s| StopTarget::from_snapshot(s, snapshot));
        let original = self
            .originals
            .iter()
            .rev()
            .find(|o| target.as_ref().is_some_and(|t| o.target.lease == t.lease));
        // Await a newer authoritative snapshot as well as terminal receipt; never
        // synthesize survivors or optimistically remove a caption.
        let blocked = self
            .originals
            .iter()
            .filter(|o| target.as_ref().is_some_and(|t| o.target.lease == t.lease))
            .any(|o| o.blocked || !o.restored)
            || original.is_some_and(|o| snapshot.revision <= o.revision);
        let capabilities = snapshot.input_capabilities.unwrap_or_default();
        let paused = snapshot.queue_state.is_some_and(|s| s.pause.is_some());
        let cards = snapshot
            .queue
            .iter()
            .enumerate()
            .map(|(index, card)| {
                let mutable = target
                    .as_ref()
                    .is_some_and(|t| card.item.lease() == &t.lease)
                    && card.mutable
                    && (capabilities.queue_steering || capabilities.queue_follow_up)
                    && !blocked
                    && !snapshot.transition_prepared
                    && !matches!(
                        snapshot.runtime,
                        RuntimeState::Starting | RuntimeState::Stopping
                    );
                QueueCard {
                    item: card.item.clone(),
                    mode: card.mode,
                    text: card.text.clone(),
                    image_count: card.image_count,
                    mutable,
                    priority: mutable
                        && (capabilities.queue_steering || capabilities.queue_follow_up),
                    resume: mutable
                        && index == 0
                        && paused
                        && capabilities.queue_resume
                        && !snapshot.settings.pending
                        && snapshot.settings.operation.is_none()
                        && snapshot.settings.failure.is_none()
                        && snapshot.settings.confirmed_lease.as_ref()
                            == target.as_ref().map(|t| &t.lease),
                }
            })
            .collect();
        QueueView {
            target,
            cards,
            paused,
            steering: capabilities.queue_steering,
            status: original
                .map(|o| o.status.clone())
                .unwrap_or_else(|| UiText::verbatim("")),
        }
    }
    pub(crate) fn submit(
        &mut self,
        backend: &BackendHandle,
        snapshot: &SessionSnapshot,
        intent: QueueIntent,
    ) -> Result<(), String> {
        if intent.item.lease().session != snapshot.key
            || !self
                .view(snapshot, Some(&backend.identity()))
                .permits(&intent)
        {
            return Err(
                "Queue action refused: exact target, capability or inventory changed.".into(),
            );
        }
        if self.originals.len() >= 1024 {
            return Err("Queue action custody is full; original receipts are retained.".into());
        }
        let handle = backend
            .command(Command::ChangeQueueItem {
                lease: intent.target.lease.clone(),
                item: intent.item.clone(),
                action: intent.action,
            })
            .map_err(|e| e.to_string())?;
        self.originals.push(Original {
            target: intent.target,
            item: intent.item,
            action: intent.action,
            handle,
            terminal: false,
            blocked: true,
            receipt: None,
            restored: false,
            revision: snapshot.revision,
            status: UiText::message(MessageId::SessionQueuePending),
        });
        Ok(())
    }
    pub(crate) fn tick(&mut self) -> bool {
        let mut changed = false;
        for o in &mut self.originals {
            if o.terminal {
                continue;
            }
            let result = match o.handle.try_poll() {
                Ok(RequestPoll::Pending) => continue,
                Err(e) if e.code == ErrorCode::Busy => continue,
                Err(e) => {
                    let status = UiText::message(MessageId::SessionQueueUnknown)
                        .with_arg("reason", UiValue::Text(e.to_string()));
                    changed |= status != o.status;
                    o.status = status;
                    continue;
                }
                Ok(RequestPoll::Ready(r)) => r,
            };
            changed = true;
            o.terminal = true;
            self.refresh = true;
            match result {
                Ok(CommandResult::QueueItemChanged(r))
                    if valid_request(o.handle.id(), &o.target.lease.service)
                        && r.request == *o.handle.id()
                        && valid_request(&r.operation, &o.target.lease.service)
                        && r.lease == o.target.lease
                        && r.item == o.item
                        && r.action == o.action =>
                {
                    o.blocked = r.error.as_ref().is_some_and(|e| {
                        super::control::uncertain(e.code) || e.code == ErrorCode::InvalidInput
                    });
                    o.status = match &r.error {
                        Some(e) => UiText::message(if o.blocked {
                            MessageId::SessionQueueUnknown
                        } else {
                            MessageId::SessionQueueRefused
                        })
                        .with_arg("reason", UiValue::Text(e.to_string())),
                        None => UiText::message(MessageId::SessionQueueApplied),
                    };
                    o.restored = r.recovery.is_empty();
                    o.receipt = Some(r);
                }
                Err(e) => {
                    o.blocked = !valid_request(o.handle.id(), &o.target.lease.service)
                        || (super::control::uncertain(e.code) || e.code == ErrorCode::InvalidInput);
                    o.restored = true;
                    o.revision = 0; // Pre-admission refusal changed no queue inventory.
                    o.status = UiText::message(if o.blocked {
                        MessageId::SessionQueueUnknown
                    } else {
                        MessageId::SessionQueueRefused
                    })
                    .with_arg("reason", UiValue::Text(e.to_string()));
                }
                _ => {
                    o.status = UiText::message(MessageId::SessionQueueMalformed);
                }
            }
        }
        changed
    }
    pub(crate) fn restore(
        &mut self,
        composers: &mut Composers,
        snapshots: &HashMap<octarium_api::SessionKey, Arc<SessionSnapshot>>,
        pinned: &dyn Fn(&SessionKey) -> bool,
    ) -> bool {
        let mut changed = false;
        for o in &mut self.originals {
            if o.restored {
                continue;
            }
            let Some(r) = &o.receipt else {
                continue;
            };
            let key = QueueRecoveryKey {
                operation: r.operation.clone(),
                lease: r.lease.clone(),
            };
            if pinned(&key.lease.session) {
                continue;
            }
            let Some(snapshot) = snapshots.get(&key.lease.session) else {
                continue;
            };
            if composers.observe(&key.lease.session).is_err() {
                continue;
            }
            if composers.recovery_ambiguous(&key) {
                o.status = UiText::message(MessageId::SessionQueueLegacyProof);
                continue;
            }
            changed |= if r.action == QueueItemAction::Edit
                && r.error.is_none()
                && r.disposition == octarium_api::commands::QueueItemDisposition::Applied
            {
                composers.import_edited_item(&key, &r.recovery, snapshot)
            } else {
                composers.import_item_receipt(&key, &r.recovery, snapshot)
            };
            if composers.item_receipt_durable(&key) {
                o.restored = true;
                changed = true;
            }
        }
        changed
    }
    pub(crate) fn is_settled(&self) -> bool {
        self.originals.iter().all(|o| o.terminal && o.restored)
    }
}

#[cfg(test)]
mod tests;
