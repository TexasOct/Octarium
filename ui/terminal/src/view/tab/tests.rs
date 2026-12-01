use octarium_api::{
    BackendId, ServiceId, WorkspaceKey,
    terminal_agents::{
        TerminalAgentCoverage, TerminalAgentKind as Kind, TerminalAgentLifecycle,
        TerminalAgentRunId, TerminalAgentTurn, TerminalAgentWork,
    },
};
use octarium_domain::{
    settings::locale::SupportedLocale,
    workspace::{WorkspaceId, WorkspaceTerminalId},
};

use super::*;

fn snapshot(kind: Kind) -> TerminalAgentSnapshot {
    let backend = BackendId::parse("local").unwrap();
    TerminalAgentSnapshot::starting(
        TerminalAgentRunId::new(
            ServiceId {
                backend: backend.clone(),
                epoch: 1,
            },
            WorkspaceTerminalId::new(),
            1,
        ),
        WorkspaceKey {
            backend,
            workspace: WorkspaceId::new(),
        },
        kind,
    )
}

#[test]
fn terminal_tab_label_uses_session_name_without_product_prefix() {
    for locale in [SupportedLocale::EnUs, SupportedLocale::ZhCn] {
        let mut copy = I18n::new(locale);
        for (kind, product) in [
            (Kind::Pi, "Pi"),
            (Kind::Codex, "Codex"),
            (Kind::ClaudeCode, "Claude Code"),
            (Kind::OpenCode, "OpenCode"),
        ] {
            let mut agent = snapshot(kind);
            for name in [
                Some("分析当前的 daemon 的占用"),
                Some("Pi project"),
                Some("  "),
                None,
            ] {
                agent.session_name = name.map(str::to_owned);
                let label =
                    terminal_tab_label(&mut copy, TerminalTabState::Running, None, Some(&agent));
                let expected = name
                    .filter(|name| !name.trim().is_empty())
                    .unwrap_or(product);
                assert_eq!(label.title, expected);
                assert_eq!(label.close_title, expected);
                assert_eq!(label.agent, Some(kind));
                assert!(label.accessibility.starts_with(&format!("{expected} · ")));
            }
        }
        assert!(copy.diagnostics().is_empty());
    }
}

#[test]
fn terminal_tab_label_keeps_intent_separate_from_observed_status() {
    let mut copy = I18n::new(SupportedLocale::EnUs);
    let fallback = terminal_tab_label(&mut copy, TerminalTabState::NotStarted, None, None);
    let title = copy.tr(MessageId::TerminalTitle, &[]);
    let status = copy.tr(MessageId::TerminalNotStarted, &[]);
    assert_eq!(fallback.title, title);
    assert!(fallback.close_title.is_empty());
    assert_eq!(fallback.agent, None);
    assert_eq!(fallback.accessibility, format!("{title} · {status}"));

    let intended = terminal_tab_label(&mut copy, TerminalTabState::Starting, Some(Kind::Pi), None);
    assert_eq!(intended.agent, Some(Kind::Pi));
    assert_eq!(
        intended.accessibility,
        format!("Pi · {}", copy.tr(MessageId::TerminalStarting, &[]))
    );

    let mut agent = snapshot(Kind::Codex);
    agent.lifecycle = TerminalAgentLifecycle::StartFailed;
    agent.coverage = TerminalAgentCoverage::Disconnected;
    agent.work = TerminalAgentWork::Working;
    agent.last_turn = TerminalAgentTurn::Failed;
    for (state, lifecycle, status) in [
        (
            TerminalTabState::Failed,
            TerminalAgentLifecycle::StartFailed,
            MessageId::TerminalAgentStartFailed,
        ),
        (
            TerminalTabState::Exited,
            TerminalAgentLifecycle::Exited,
            MessageId::TerminalAgentExited,
        ),
        (
            TerminalTabState::Running,
            TerminalAgentLifecycle::Alive,
            MessageId::TerminalAgentUnknown,
        ),
    ] {
        agent.lifecycle = lifecycle;
        let observed = terminal_tab_label(&mut copy, state, Some(Kind::Pi), Some(&agent));
        assert_eq!(observed.agent, Some(Kind::Codex));
        assert_eq!(
            observed.accessibility,
            format!(
                "Codex · {} · {} · {}",
                copy.tr(status, &[]),
                copy.tr(MessageId::TerminalAgentDisconnected, &[]),
                copy.tr(MessageId::TerminalAgentTurnFailed, &[]),
            )
        );
    }
}

#[test]
fn a_terminal_without_a_binding_asks_with_the_generic_copy() {
    let prompt = terminal_close_prompt(None);
    let mut copy = I18n::new(SupportedLocale::EnUs);
    assert_eq!(
        copy.render(&prompt.title),
        copy.tr(MessageId::TerminalConfirmCloseTitle, &[])
    );
    assert_eq!(
        copy.render(&prompt.confirm_label),
        copy.tr(MessageId::TerminalCloseAction, &[])
    );
    assert_eq!(prompt.icon, "terminal");
    assert!(prompt.danger);
}

#[test]
fn a_localized_close_prompt_never_falls_back_to_an_empty_title() {
    for locale in [SupportedLocale::EnUs, SupportedLocale::ZhCn] {
        let mut copy = I18n::new(locale);
        let prompt = terminal_close_prompt(None);
        assert!(!copy.render(&prompt.title).trim().is_empty());
        assert!(!copy.render(&prompt.detail).trim().is_empty());
    }
}
