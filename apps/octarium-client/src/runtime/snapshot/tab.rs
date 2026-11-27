//! Session facts for tabs, derived from the same admitted snapshot as the row.
use octarium_api::snapshots::SessionSnapshot;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Success,
    Error,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct NativeTab {
    /// Exact advertised agent; the tab resolves its mark from this key, so
    /// native and ACP Codex share one mark without a second mapping table.
    pub(crate) settings_agent: Option<String>,
    pub(crate) history_loading: bool,
    pub(crate) completion: Option<(String, Outcome)>,
    pub(crate) unread: bool,
    /// Producer-reported epoch seconds. `None` is unknown; it is never rendered
    /// as an elapsed/relative time or as an invented current activity.
    pub(crate) last_activity: Option<u64>,
}

impl NativeTab {
    pub(crate) fn from_snapshot(snapshot: &SessionSnapshot) -> Self {
        let completion = snapshot.conversation.work_completion.map(|work| {
            (
                format!("work:{}", work.duration.as_nanos()),
                if work.failed {
                    Outcome::Error
                } else {
                    Outcome::Success
                },
            )
        });
        Self {
            settings_agent: snapshot.settings.agent.clone(),
            history_loading: snapshot
                .opening
                .as_ref()
                .is_some_and(|opening| opening.history_loading),
            completion,
            unread: snapshot.summary.unread_activity,
            last_activity: (snapshot.summary.last_activity != 0)
                .then_some(snapshot.summary.last_activity),
        }
    }
}
