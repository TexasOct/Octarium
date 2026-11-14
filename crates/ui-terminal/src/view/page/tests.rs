use super::*;

#[test]
fn exit_and_unknown_close_are_not_presented_as_running_or_closed() {
    assert!(matches!(
        state_copy(TerminalState::Exited, Some(7)),
        TerminalPageText::Exited(Some(7))
    ));
    assert!(matches!(
        state_copy(TerminalState::CloseFailed, None),
        TerminalPageText::CloseFailed
    ));
    assert!(matches!(
        state_copy(TerminalState::Launching, None),
        TerminalPageText::Starting
    ));
}
