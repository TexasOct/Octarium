//! Window-scoped close orchestration: prompts, phases and the custody queue.
//!
//! The host owns the queue and settlement; a feature crate owns what a close
//! asks and how it runs. Nothing here names a resource kind, a workspace or a
//! window state.
use octarium_i18n::message::{MessageId, UiText};

#[cfg(test)]
mod tests;

/// One structured item rendered inside a close confirmation dialog (for
/// example a count of running sessions or unsaved files).
#[derive(Clone, Debug, PartialEq)]
pub struct ClosePromptItem {
    pub icon: &'static str,
    pub label: UiText,
    pub danger: bool,
}

/// Caller- or resource-authored presentation for a close confirmation dialog.
#[derive(Clone, Debug, PartialEq)]
pub struct ClosePrompt {
    pub title: UiText,
    pub detail: UiText,
    pub confirm_label: UiText,
    pub cancel_label: Option<UiText>,
    pub danger: bool,
    pub icon: &'static str,
    pub items: Vec<ClosePromptItem>,
}

impl ClosePrompt {
    /// A close confirmation prompt with injected title and detail copy.
    pub fn new(title: UiText, detail: UiText) -> Self {
        Self {
            title,
            detail,
            confirm_label: UiText::message(MessageId::WorkspaceCloseTab),
            cancel_label: None,
            danger: true,
            icon: "triangle-alert",
            items: Vec::new(),
        }
    }

    pub fn with_confirm_label(mut self, label: UiText) -> Self {
        self.confirm_label = label;
        self
    }

    pub fn with_cancel_label(mut self, label: UiText) -> Self {
        self.cancel_label = Some(label);
        self
    }

    pub fn with_danger(mut self, danger: bool) -> Self {
        self.danger = danger;
        self
    }

    pub fn with_icon(mut self, icon: &'static str) -> Self {
        self.icon = icon;
        self
    }

    pub fn with_items(mut self, items: Vec<ClosePromptItem>) -> Self {
        self.items = items;
        self
    }
}

impl Default for ClosePrompt {
    fn default() -> Self {
        Self::new(
            UiText::message(MessageId::WorkspaceCloseTab),
            UiText::message(MessageId::WorkspaceCloseExplanation),
        )
    }
}

/// The custody stage of one admitted close.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClosePhase {
    Confirming,
    Pending,
    Failed(String),
    /// The mutation may have run. Keep custody and prohibit another close.
    Unknown(String),
}

/// What a host captures at admission. The host owns the contents; the queue
/// only needs a scope so one leaf (or window) keeps one outstanding close.
pub trait CloseScope: Clone + PartialEq {
    /// Requests with equal scopes are never admitted twice, even at capacity.
    fn close_scope(&self) -> u64;
}

/// One admitted close: its exact capture, prompt, phase and visibility.
#[derive(Clone, Debug, PartialEq)]
pub struct CloseRequest<C> {
    pub id: u64,
    pub capture: C,
    pub phase: ClosePhase,
    pub prompt: ClosePrompt,
    /// Explicit prompts stay visible while settling. Direct requests only
    /// present actual decisions or exceptional outcomes.
    pub show_progress: bool,
}

/// The window's close custody queue. Admission, cancellation and settlement
/// are bookkeeping only: no resource is executed from here.
#[derive(Clone, PartialEq)]
pub struct CloseQueue<C> {
    next: u64,
    pub unavailable: bool,
    pub requests: Vec<CloseRequest<C>>,
}

impl<C> Default for CloseQueue<C> {
    fn default() -> Self {
        Self {
            next: 0,
            unavailable: false,
            requests: Vec::new(),
        }
    }
}

impl<C: CloseScope> CloseQueue<C> {
    /// Admits a close whose prompt stays visible while it settles.
    pub fn request(&mut self, capture: C, prompt: ClosePrompt) -> Option<u64> {
        self.enqueue(capture, prompt, true)
    }

    /// The request the dialog shows, newest first: progress a caller asked to
    /// show, a terminal outcome, or a decision the resource still owns.
    pub fn foreground(&self, decisions: &[u64]) -> Option<&CloseRequest<C>> {
        self.requests.iter().rev().find(|request| {
            request.show_progress
                || matches!(
                    request.phase,
                    ClosePhase::Failed(_) | ClosePhase::Unknown(_)
                )
                || decisions.contains(&request.id)
        })
    }

    /// Admits one close. A pending original is never replaced or replayed by a
    /// new click, even when the queue is at capacity.
    pub fn enqueue(&mut self, capture: C, prompt: ClosePrompt, show_progress: bool) -> Option<u64> {
        let scope = capture.close_scope();
        if self
            .requests
            .iter()
            .any(|request| request.capture.close_scope() == scope)
        {
            return None;
        }
        let Some(id) = self.next.checked_add(1).filter(|_| self.requests.len() < 8) else {
            self.unavailable = true;
            return None;
        };
        self.next = id;
        self.requests.push(CloseRequest {
            id,
            capture,
            phase: ClosePhase::Confirming,
            prompt,
            show_progress,
        });
        Some(id)
    }

    pub fn cancel(&mut self, id: u64) {
        self.requests.retain(|request| {
            request.id != id
                || matches!(request.phase, ClosePhase::Pending | ClosePhase::Unknown(_))
        });
    }

    pub fn cancel_pending(&mut self, id: u64, capture: &C) -> bool {
        let Some(index) = self.requests.iter().position(|request| {
            request.id == id && &request.capture == capture && request.phase == ClosePhase::Pending
        }) else {
            return false;
        };
        self.requests.remove(index);
        true
    }

    /// Exactly-once admission. The host retains this capture and receipt even
    /// when the user navigates elsewhere; no mutation is replayed here.
    pub fn confirm(&mut self, id: u64) -> Option<C> {
        let request = self
            .requests
            .iter_mut()
            .find(|request| request.id == id && request.phase == ClosePhase::Confirming)?;
        request.phase = ClosePhase::Pending;
        Some(request.capture.clone())
    }

    pub fn invalidate(&mut self, id: u64) {
        if let Some(request) = self
            .requests
            .iter_mut()
            .find(|request| request.id == id && request.phase == ClosePhase::Confirming)
        {
            // An empty reason uses the typed, localized unavailable explanation.
            request.phase = ClosePhase::Failed(String::new());
        }
    }

    pub fn fail(&mut self, id: u64, capture: &C, error: String, unknown: bool) -> bool {
        let Some(request) = self.requests.iter_mut().find(|request| {
            request.id == id
                && &request.capture == capture
                && matches!(request.phase, ClosePhase::Pending | ClosePhase::Unknown(_))
        }) else {
            return false;
        };
        request.phase = if unknown {
            ClosePhase::Unknown(error)
        } else {
            ClosePhase::Failed(error)
        };
        true
    }

    pub fn resolve(&mut self, id: u64, capture: &C) -> bool {
        let Some(index) = self.requests.iter().position(|request| {
            request.id == id
                && &request.capture == capture
                && matches!(request.phase, ClosePhase::Pending | ClosePhase::Unknown(_))
        }) else {
            return false;
        };
        self.requests.remove(index);
        true
    }
}

/// What closing one resource means before the user has been asked.
#[derive(Clone, Debug, PartialEq)]
pub enum CloseKind {
    /// Close without asking and without an operation to run.
    Direct,
    /// Ask first; the prompt copy belongs to the feature crate.
    Confirm(ClosePrompt),
    /// Ask with a save/discard/keep decision owned by the resource.
    Decide(ClosePrompt),
}

impl CloseKind {
    /// Files are asked about before processes are stopped.
    pub fn order(&self) -> CloseOrder {
        match self {
            Self::Direct | Self::Confirm(_) => CloseOrder::Process,
            Self::Decide(_) => CloseOrder::Decision,
        }
    }

    pub fn prompt(&self) -> Option<&ClosePrompt> {
        match self {
            Self::Direct => None,
            Self::Confirm(prompt) | Self::Decide(prompt) => Some(prompt),
        }
    }
}

/// A registered kind's close consent, from its own identity and host facts.
///
/// Only the closing behavior is constrained here; a kind that cannot close
/// simply does not register a source.
pub trait CloseKindSource {
    fn id(&self) -> &'static str;
    fn close_kind(
        &self,
        identity: &dyn std::any::Any,
        host: Option<&dyn std::any::Any>,
    ) -> Option<CloseKind>;
}

/// The registered close-consent sources, keyed by identity id.
#[derive(Default)]
pub struct CloseKindSources {
    sources: Vec<(&'static str, &'static dyn CloseKindSource)>,
}

impl CloseKindSources {
    pub fn register(&mut self, source: &'static dyn CloseKindSource) {
        self.sources.push((source.id(), source));
    }

    pub fn close_kind(
        &self,
        id: &'static str,
        identity: &dyn std::any::Any,
        host: Option<&dyn std::any::Any>,
    ) -> Option<CloseKind> {
        self.sources
            .iter()
            .find(|(key, _)| *key == id)
            .and_then(|(_, source)| source.close_kind(identity, host))
    }
}

/// One resource kind's row in a window-wide close summary.
///
/// The host counts live instances; the kind owns its icon, wording and danger
/// flag, so adding a kind does not touch close policy.
pub trait CloseSummary {
    /// Stable kind id, so counts and rows match without relying on order.
    fn id(&self) -> &'static str;
    fn row(&self, count: usize) -> Option<ClosePromptItem>;
    /// Live instances of this kind, counted from the host's typed snapshot.
    fn count(&self, snapshots: &dyn CloseSnapshots) -> usize {
        let _ = snapshots;
        0
    }
}

/// Typed snapshots the window can hand to each resource kind.
///
/// The host stores one snapshot per kind id; a kind downcasts to its own
/// snapshot type, so `CloseSummary` never exposes domain types to the surface.
pub trait CloseSnapshots {
    fn snapshot(&self, kind: &'static str) -> Option<&dyn std::any::Any>;
}

/// The registered kinds that contribute rows to a window close summary.
#[derive(Default)]
pub struct CloseGroups {
    groups: Vec<(&'static str, &'static dyn CloseSummary)>,
}

impl CloseGroups {
    pub fn register(&mut self, group: &'static dyn CloseSummary) {
        self.groups.push((group.id(), group));
    }

    /// Rows in registration order, using caller-supplied counts (a pane sees
    /// only its own items, not window-wide snapshots).
    pub fn rows_for(&self, count: impl Fn(&'static str) -> usize) -> Vec<ClosePromptItem> {
        self.groups
            .iter()
            .filter_map(|(id, group)| group.row(count(id)))
            .collect()
    }

    /// Rows in registration order, each counted by its own kind.
    pub fn rows(&self, snapshots: &dyn CloseSnapshots) -> Vec<ClosePromptItem> {
        self.groups
            .iter()
            .filter_map(|(_, group)| group.row(group.count(snapshots)))
            .collect()
    }
}

/// Settlement order within one close sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CloseOrder {
    /// Unsaved-file decisions run first.
    Decision,
    /// Sessions and terminal processes stop after them.
    Process,
}

/// The user's answer to a [`CloseKind::Decide`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseDecision {
    Save,
    Discard,
    KeepOpen,
}

/// Where one running close is, polled by the host without re-encoding it.
#[derive(Clone, Debug, PartialEq)]
pub enum CloseProgress {
    Pending,
    Closed,
    Cancelled,
    Failed { error: String, unknown: bool },
}

/// One resource's close operation, owned across frames by the host.
///
/// Object safe: the host erases it once into [`CloseHandle`].
pub trait CloseJob: 'static {
    fn poll(&self) -> CloseProgress;
    fn decide(&self, decision: CloseDecision) -> Result<(), String>;
    /// Whether the host must collect a save/discard decision before polling on.
    fn needs_decision(&self) -> bool {
        false
    }
}

/// The host's handle to an admitted close operation.
pub struct CloseHandle(Box<dyn CloseJob>);

impl CloseHandle {
    pub fn new(job: impl CloseJob) -> Self {
        Self(Box::new(job))
    }

    pub fn poll(&self) -> CloseProgress {
        self.0.poll()
    }

    pub fn decide(&self, decision: CloseDecision) -> Result<(), String> {
        self.0.decide(decision)
    }

    pub fn needs_decision(&self) -> bool {
        self.0.needs_decision()
    }
}

impl std::fmt::Debug for CloseHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CloseHandle")
    }
}

/// One closeable window resource: a tab, or a window-scoped target.
///
/// The crate owns whether consent is needed, the copy, and how the close runs;
/// the host owns admission, ordering and settlement.
pub trait Closeable {
    fn close_kind(&self) -> CloseKind;

    /// Whether this tab still holds live work: a running session, a live
    /// process, unsaved edits. Window-level prompts count these instead of
    /// re-deriving resource state.
    fn active(&self) -> bool;
}

/// The single erasure point for a closeable value. `into_kind`
/// consumes it, so a borrowed target never outlives one admission.
pub struct CloseTarget<'a>(Option<Box<dyn Closeable + 'a>>);

impl<'a> CloseTarget<'a> {
    pub fn new(target: impl Closeable + 'a) -> Self {
        Self(Some(Box::new(target)))
    }

    /// The consent kind, once per target. Execution is the host's, so no job
    /// is derived here.
    pub fn into_kind(mut self) -> Option<CloseKind> {
        Some(self.0.take()?.close_kind())
    }
}

const _: () = {
    #[allow(dead_code, reason = "compile-time object-safety assertion")]
    fn assert_object_safe(_: &dyn Closeable, _: &dyn CloseJob) {}
};
