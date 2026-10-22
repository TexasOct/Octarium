/// Severity of one shell toast, which picks its accent icon and color.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NoticeKind {
    Error,
    Info,
}

#[cfg(test)]
mod tests {
    use super::{NoticeKind, ShellState};
    #[test]
    fn duplicate_errors_preserve_order_and_exact_dismissal() {
        let mut state = ShellState::default();
        state.push_banner("first".into());
        state.push_banner("first".into());
        state.push_notice(NoticeKind::Info, "first".into());
        state.push_banner(" ".into());
        assert_eq!(state.notices.len(), 2);
        let first = state.notices[0].id;
        state.dismiss_notice(first);
        assert_eq!(state.notices.len(), 1);
        assert_eq!(state.notices[0].kind, NoticeKind::Info);
        state.clear_banner();
        assert!(state.notices.is_empty());
    }
}

/// One dismissible shell toast.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ShellNotice {
    pub id: u64,
    pub kind: NoticeKind,
    pub message: String,
}

#[derive(Default)]
pub(crate) struct ShellState {
    pub(crate) notices: Vec<ShellNotice>,
    notice_seq: u64,
}
impl ShellState {
    /// Records one error toast. An identical message already on the stack is
    /// left alone, so a retry loop cannot bury the window in copies.
    #[cfg(test)]
    pub fn push_banner(&mut self, message: String) {
        self.push_notice(NoticeKind::Error, message);
    }

    pub fn push_notice(&mut self, kind: NoticeKind, message: String) {
        if message.trim().is_empty() {
            return;
        }
        if self
            .notices
            .iter()
            .any(|notice| notice.kind == kind && notice.message == message)
        {
            return;
        }
        self.notice_seq = self.notice_seq.wrapping_add(1);
        let id = self.notice_seq;
        self.notices.push(ShellNotice { id, kind, message });
    }

    /// Drops every toast. Stands in for the old `banner = None` clears.
    pub fn clear_banner(&mut self) {
        self.notices.clear();
    }

    pub fn dismiss_notice(&mut self, id: u64) {
        self.notices.retain(|notice| notice.id != id);
    }

    /// Newest error message, for tests that still read the shell's last error.
    #[cfg(test)]
    pub fn latest_banner(&self) -> Option<&str> {
        self.notices
            .iter()
            .rev()
            .find(|notice| notice.kind == NoticeKind::Error)
            .map(|notice| notice.message.as_str())
    }
}
