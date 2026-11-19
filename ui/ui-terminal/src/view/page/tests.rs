use octarium_domain::settings::locale::SupportedLocale;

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

#[test]
fn terminal_copy_follows_locale_without_changing_external_payloads() {
    let mut copy = I18n::new(SupportedLocale::EnUs);
    let english = localize_terminal_page_text(&mut copy, TerminalPageText::Title);
    copy.set_locale(SupportedLocale::ZhCn);
    assert_ne!(
        english,
        localize_terminal_page_text(&mut copy, TerminalPageText::Title)
    );
    let message = localize_terminal_page_text(
        &mut copy,
        TerminalPageText::Receipt(TerminalReceipt {
            kind: TerminalReceiptKind::Launch,
            request: 123,
            generation: 456,
            result: Err("verbatim daemon payload".into()),
        }),
    );
    assert!(message.contains("123"));
    assert!(message.contains("456"));
    assert!(message.contains("verbatim daemon payload"));
}
