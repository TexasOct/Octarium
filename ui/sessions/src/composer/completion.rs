//! Slash completion: the query scope, the menu rows and the insertion
//! the menu proposes to the composer binding.
//!
//! Catalog authority remains with the original controller-owned Discoveries in
//! `ui-sessions`.

use std::sync::Arc;

use octarium_api::SessionKey;

use self::query::Query;
use super::{
    binding::{Binding, Source},
    protocol::{CompletionEvent, CompletionKey, CompletionPolicy, EditorSnapshot, Selection},
};
use crate::controller::{
    CommandInventory, CompletionView, DiscoveryIntent, DiscoveryState, DiscoveryTarget,
};

mod query;

#[cfg(test)]
mod tests;

/// One Agent or application command row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Intent {
    pub command: String,
    pub description: String,
    pub(super) menu: u64,
}

impl Intent {
    pub fn label(&self) -> &str {
        &self.command
    }

    /// The menu generation this row was offered under. A row from an older
    /// menu never matches a current policy, so late callbacks are refused.
    pub fn menu(&self) -> u64 {
        self.menu
    }
}

/// The exact draft context a completion was discovered for.
#[derive(Clone, Debug, PartialEq)]
pub struct Scope {
    pub request: u64,
    pub source: Source,
    pub snapshot: EditorSnapshot,
    pub adopted: bool,
    pub target: Option<DiscoveryTarget>,
}

/// A completion the menu accepted, pending the editor's correlated adoption.
#[derive(Clone, Debug, PartialEq)]
pub struct Insertion {
    pub text: String,
    pub selection: Selection,
    pub scope: Scope,
    pub proposal: Option<u64>,
    pub confirmed: bool,
    pub version: u64,
}

/// The completion surface's state. Application rows are not Agent inventory.
#[derive(Clone, Default, PartialEq)]
pub struct Completion {
    pub insertion: Option<Insertion>,
    pub warning: String,
    pub retry: bool,
    pub refusal: Option<String>,
    rows: Vec<Intent>,
    selected: usize,
    scope: Option<Scope>,
    blocked: bool,
    inventory: Option<Arc<CommandInventory>>,
    inventory_usable: bool,
    offer_compact: bool,
    query: Option<Query>,
    menu: u64,
    sequence: u64,
    attempted: Vec<(u64, DiscoveryTarget)>,
    discovery: Option<(u64, DiscoveryTarget, u64)>,
    dismissed: Option<Scope>,
}

impl Completion {
    /// Whether the mounted editor offers the menu at all.
    pub fn policy(&self, binding: &Binding) -> Option<CompletionPolicy> {
        let scope = self.scope.as_ref()?;
        if self.blocked || self.rows.is_empty() || self.insertion.is_some() || !scope.adopted {
            return None;
        }
        let request = binding.completion_claim(&scope.source, &scope.snapshot)?;
        Some(CompletionPolicy {
            menu: self.menu,
            request,
            source: scope.source.clone(),
            snapshot: scope.snapshot.clone(),
        })
    }

    /// Reveal work must still name the actual current source, catalog and item.
    pub fn reveal_policy(
        &self,
        binding: &Binding,
        scope: &Scope,
        inventory: &Option<Arc<CommandInventory>>,
        intent: &Intent,
    ) -> Option<CompletionPolicy> {
        if self.scope.as_ref() != Some(scope)
            || &self.inventory != inventory
            || !self.selected(intent)
        {
            return None;
        }
        self.policy(binding)
    }

    pub fn rows(&self) -> Vec<Intent> {
        self.rows.clone()
    }

    pub fn selected_intent(&self) -> Option<Intent> {
        self.rows.get(self.selected).cloned()
    }

    pub fn is_blocked(&self) -> bool {
        self.blocked
    }

    pub fn selected(&self, intent: &Intent) -> bool {
        self.rows.get(self.selected) == Some(intent)
    }

    pub fn retry_scope(&self) -> Option<Scope> {
        self.retry.then(|| self.scope.clone()).flatten()
    }

    pub fn retry_matches(&self, scope: &Scope) -> bool {
        self.scope.as_ref() == Some(scope)
    }

    /// The pending discovery request and the exact target it names.
    pub fn discovery(&self) -> Option<(u64, DiscoveryIntent)> {
        let (request, target, submission) = self.discovery.as_ref()?;
        Some((
            *request,
            DiscoveryIntent {
                submission: *submission,
                target: target.clone(),
            },
        ))
    }

    pub fn refuse_admission(&mut self, error: String) {
        self.warning.clone_from(&error);
        self.refusal = Some(error);
        // A local refusal never reached the worker. Leave admitted discoveries
        // deduplicated, but allow a fresh slash query to try this one again.
        if let Some((request, target, _)) = self.discovery.take() {
            self.attempted
                .retain(|(owner, attempted)| *owner != request || attempted != &target);
        }
    }

    /// Coordination (pending edits/acks) blocks acceptance without hiding rows.
    pub fn set_blocked(&mut self, blocked: bool) {
        self.blocked = blocked;
    }

    /// Adopt the controller's worker-side discovery state for one session.
    pub fn acknowledge_discovery(&mut self, request: u64, key: &SessionKey, submission: u64) {
        if self
            .discovery
            .as_ref()
            .is_some_and(|(owner, target, pending)| {
                *owner == request && &target.session == key && submission >= *pending
            })
        {
            self.discovery = None;
        }
    }

    /// Fold the current row's projection into the menu. Returns whether the menu
    /// owes a discovery request; the caller submits it exactly once.
    pub fn sync(&mut self, scope: Option<Scope>, view: &CompletionView) -> bool {
        let query = scope
            .as_ref()
            .and_then(|scope| Query::capture(&scope.snapshot));
        let original_unsettled = matches!(
            view.state,
            DiscoveryState::Pending | DiscoveryState::Refused | DiscoveryState::Uncertain
        );
        let offer_compact = view.compaction
            && scope
                .as_ref()
                .zip(query.as_ref())
                .is_some_and(|(scope, query)| {
                    scope.snapshot.text[..query.start].trim().is_empty()
                        && crate::COMPACT_COMMAND.starts_with(&query.prefix)
                });
        let inventory_usable = view.inventory.as_ref().is_some_and(|inventory| {
            scope
                .as_ref()
                .and_then(|scope| scope.target.as_ref())
                .is_some_and(|target| {
                    inventory.lease.service == target.service
                        && inventory.lease.session == target.session
                        && Some(inventory.lease.generation) == target.generation
                        && inventory.incarnation == target.incarnation
                        && (!original_unsettled || inventory.version.is_some())
                })
        });
        let changed = self.scope != scope
            || self.inventory != view.inventory
            || self.offer_compact != offer_compact
            || self.inventory_usable != inventory_usable;
        self.offer_compact = offer_compact;
        self.inventory_usable = inventory_usable;
        if changed {
            self.menu = self.menu.saturating_add(1);
            self.selected = 0;
        }
        if self.scope != scope {
            self.dismissed = None;
        }
        let discovery_owner = |scope: Option<&Scope>| {
            scope.and_then(|scope| scope.target.clone().map(|target| (scope.request, target)))
        };
        if query.is_none()
            || (self.refusal.is_some()
                && discovery_owner(self.scope.as_ref()) != discovery_owner(scope.as_ref()))
        {
            self.refusal = None;
        }
        self.scope = scope;
        self.query = query;
        self.inventory = view.inventory.clone();
        let previous_rows = std::mem::take(&mut self.rows);
        self.warning.clear();
        if self.scope.is_some() && self.dismissed == self.scope {
            return false;
        }
        let Some(scope) = self
            .scope
            .as_ref()
            .filter(|scope| scope.adopted && scope.target == view.target)
        else {
            return false;
        };
        let Some(query) = self.query.as_ref() else {
            return false;
        };
        if let Some(warning) = self.refusal.as_ref().or_else(|| {
            matches!(
                view.state,
                DiscoveryState::Refused | DiscoveryState::Uncertain
            )
            .then_some(&view.status)
        }) {
            self.warning.clone_from(warning);
        }
        let Some(target) = scope
            .target
            .as_ref()
            .filter(|target| scope.source.key.as_ref() == Some(&target.session))
        else {
            return false;
        };
        // Frame publications often change unrelated facts. Reuse filtered rows
        // while the exact scope, catalog and capability are unchanged.
        if !changed && !previous_rows.is_empty() {
            self.rows = previous_rows;
        } else {
            if offer_compact {
                self.rows.push(Intent {
                    command: crate::COMPACT_COMMAND.into(),
                    description: "Application · Compact conversation context".into(),
                    menu: self.menu,
                });
            }
            if let Some(inventory) = view.inventory.as_ref().filter(|_| inventory_usable) {
                self.rows
                    .extend(inventory.commands.iter().filter_map(|command| {
                        let name = &command.name;
                        (!name.is_empty()
                            && !name.starts_with('/')
                            && !name.chars().any(char::is_whitespace)
                            && name != crate::COMPACT_COMMAND
                            && name.starts_with(&query.prefix))
                        .then(|| Intent {
                            command: name.clone(),
                            description: command.description.clone().unwrap_or_default(),
                            menu: self.menu,
                        })
                    }));
            }
        }
        if view.inventory.is_some() {
            return false;
        }
        if original_unsettled {
            return false;
        }
        if view.state == DiscoveryState::Idle
            && view.enabled
            && !self.blocked
            && self.refusal.is_none()
        {
            let target = target.clone();
            if !self.attempted.contains(&(scope.request, target.clone())) {
                let Some(submission) = self.sequence.checked_add(1) else {
                    return false;
                };
                self.sequence = submission;
                self.attempted.push((scope.request, target.clone()));
                self.discovery = Some((scope.request, target, submission));
                return true;
            }
        }
        false
    }

    /// Apply one menu key. Only Accept proposes an insertion; the rest move rows.
    pub fn key(&mut self, event: &CompletionEvent) -> Option<Insertion> {
        let scope = self.scope.as_ref()?;
        if self.blocked
            || self.rows.is_empty()
            || self.insertion.is_some()
            || event.policy.menu != self.menu
            || event.policy.source != scope.source
            || event.policy.snapshot != scope.snapshot
        {
            return None;
        }
        match event.key {
            CompletionKey::Down if !self.rows.is_empty() => {
                self.selected = (self.selected + 1) % self.rows.len();
                self.menu = self.menu.saturating_add(1);
                for row in &mut self.rows {
                    row.menu = self.menu;
                }
                None
            }
            CompletionKey::Up if !self.rows.is_empty() => {
                self.selected = (self.selected + self.rows.len() - 1) % self.rows.len();
                self.menu = self.menu.saturating_add(1);
                for row in &mut self.rows {
                    row.menu = self.menu;
                }
                None
            }
            CompletionKey::Accept => {
                let intent = self.rows.get(self.selected)?.clone();
                self.accept(&intent)
            }
            CompletionKey::Dismiss => {
                self.dismissed = self.scope.clone();
                self.rows.clear();
                None
            }
            _ => None,
        }
    }

    /// Accept one row explicitly; the menu never inserts behind the user's back.
    pub fn accept(&mut self, intent: &Intent) -> Option<Insertion> {
        if self.blocked || self.insertion.is_some() || !self.rows.contains(intent) {
            return None;
        }
        let scope = self.scope.clone()?;
        let (text, caret) = self
            .query
            .as_ref()?
            .insert(&scope.snapshot, intent.label())?;
        self.dismissed = Some(scope.clone());
        self.rows.clear();
        let insertion = Insertion {
            selection: Selection {
                anchor: caret,
                head: caret,
            },
            text,
            scope,
            proposal: None,
            confirmed: false,
            version: 0,
        };
        self.insertion = Some(insertion.clone());
        Some(insertion)
    }

    /// Record the correlated adoption that confirms one insertion.
    pub fn adopted_scope(&mut self, source: Source, current: EditorSnapshot, request: u64) {
        if let Some(insertion) = self.insertion.as_mut() {
            insertion.confirmed = true;
            insertion.version = request;
            insertion.scope.source = source;
            insertion.scope.snapshot = current;
        }
    }
}
