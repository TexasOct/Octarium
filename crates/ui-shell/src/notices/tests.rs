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
