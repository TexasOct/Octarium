//! Current-generation automatic queue-dispatch facts, not transcript history.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueuePauseReason {
    Cancelled,
    TurnFailed,
    SettingsChanged,
    InputRefused,
    Stopped,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct QueueState {
    pub pause: Option<QueuePauseReason>,
}

impl QueueState {
    pub fn new(pause: Option<QueuePauseReason>) -> Self {
        Self { pause }
    }
}
