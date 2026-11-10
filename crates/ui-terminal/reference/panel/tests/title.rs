use gpui_kit::{Entity, Subscription, test::TestWindowExt as _};
use octarium_api::{
    BackendId, ServiceId, WorkspaceKey,
    terminal_agents::{
        TerminalAgentCoverage as C, TerminalAgentKind, TerminalAgentLifecycle as L,
        TerminalAgentRunId, TerminalAgentSnapshot, TerminalAgentTurn as T, TerminalAgentWork as W,
    },
};

use super::*;

type FixturePanel = TerminalPanel<Fixture>;

fn starting_snapshot(id: &WorkspaceTerminalId) -> TerminalAgentSnapshot {
    let service = ServiceId {
        backend: BackendId::parse("backend").unwrap(),
        epoch: 1,
    };
    let workspace = WorkspaceKey {
        backend: service.backend.clone(),
        workspace: octarium_domain::workspace::WorkspaceId::new(),
    };
    TerminalAgentSnapshot::starting(
        TerminalAgentRunId::new(service, id.clone(), 1),
        workspace,
        TerminalAgentKind::OpenCode,
    )
}

#[gpui_kit::test]
fn agent_status_is_overlaid_on_the_tab_mark_not_the_terminal_body(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        octarium_ui_theme::register_themes(cx);
    });
    let id = WorkspaceTerminalId::new();
    let status_id = SharedString::from(format!("terminal-agent-status-{}", id.as_str()));
    let icon_id = SharedString::from(format!("terminal-agent-icon-{}", id.as_str()));
    let mut snapshot = starting_snapshot(&id);
    let runtime = Arc::new(Fixture::new());
    runtime.set_agent_snapshot(snapshot.clone());
    let supplied = runtime.clone();
    let (root, cx) = cx.add_window_view(move |window, cx| {
        let panel =
            cx.new(|cx| TerminalPanel::new(id, PathBuf::from("/"), Factory(supplied), window, cx));
        let observation = cx.observe(&panel, |_, _, cx| cx.notify());
        TitleRoot {
            panel,
            _observation: observation,
        }
    });
    cx.run_until_parked();
    let panel = root.read_with(cx, |root, _| root.panel.clone());
    cx.update(|window, cx| {
        window.render_frame(cx);
        let dot = window.find(status_id.clone()).bounds();
        let icon = window.find(icon_id.clone()).bounds();
        assert!(dot.center().x > icon.center().x);
        assert!(dot.center().y > icon.center().y);
        assert_eq!(dot.right(), icon.right());
        assert_eq!(dot.bottom(), icon.bottom());
        assert!(window.simulate_next_frame(cx) > 0, "starting pulses");
    });
    // Only the title is mounted: status must refresh even without painting the
    // terminal body or receiving PTY output, as with an inactive Dock tab.
    for (work, turn, message, dot) in [
        (
            W::Working,
            T::InProgress,
            MessageId::TerminalAgentWorking,
            true,
        ),
        (
            W::WaitingForInput,
            T::InProgress,
            MessageId::TerminalAgentWaitingForInput,
            true,
        ),
        (
            W::WaitingForPermission,
            T::InProgress,
            MessageId::TerminalAgentWaitingForPermission,
            true,
        ),
        (W::Ready, T::Failed, MessageId::TerminalAgentReady, true),
        (W::Ready, T::Ended, MessageId::TerminalAgentReady, false),
    ] {
        snapshot.lifecycle = L::Alive;
        snapshot.coverage = C::Partial;
        snapshot.work = work;
        snapshot.last_turn = turn;
        snapshot.revision += 1;
        runtime.set_agent_snapshot(snapshot.clone());
        runtime.mark_changed();
        assert!(panel.update(cx, |panel, cx| panel.poll(cx)));
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.simulate_next_frame(cx);
            window.render_frame(cx);
            let icon = window.find(icon_id.clone());
            assert!(icon.label().unwrap().contains(&copy(message, &[])));
            assert!(
                icon.label()
                    .unwrap()
                    .contains(&copy(MessageId::TerminalAgentPartial, &[]))
            );
            assert_eq!(window.try_find(status_id.clone()).is_some(), dot);
            if work != W::Working {
                assert_eq!(
                    window.simulate_next_frame(cx),
                    0,
                    "steady/idle must stop pulsing"
                );
            }
        });
    }
    assert!(runtime.writes().is_empty());
}

#[gpui_kit::test]
fn agent_status_never_reduces_the_terminal_viewport(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        octarium_ui_theme::register_themes(cx);
    });
    let id = WorkspaceTerminalId::new();
    let mut snapshot = starting_snapshot(&id);
    let runtime = Arc::new(Fixture::new());
    let supplied = runtime.clone();
    let (panel, cx) = cx.add_window_view(move |window, cx| {
        TerminalPanel::new(id, PathBuf::from("/"), Factory(supplied), window, cx)
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    let shell_bounds = panel.read_with(cx, |panel, _| panel.bounds);
    assert!(shell_bounds.size.height > px(0.));
    for work in [W::Unknown, W::Working, W::WaitingForPermission, W::Ready] {
        snapshot.lifecycle = L::Alive;
        snapshot.work = work;
        runtime.set_agent_snapshot(snapshot.clone());
        runtime.mark_changed();
        assert!(panel.update(cx, |panel, cx| panel.poll(cx)));
        cx.run_until_parked();
        cx.update(|window, cx| window.render_frame(cx));
        assert_eq!(panel.read_with(cx, |panel, _| panel.bounds), shell_bounds);
    }
    assert!(runtime.writes().is_empty());
}

#[gpui_kit::test]
fn agent_tab_mark_scales_across_appearances_and_locales(cx: &mut TestAppContext) {
    use gpui_kit::component::{Theme, ThemeMode, locale, set_locale};

    cx.update(|cx| {
        gpui_kit::init(cx);
        octarium_ui_theme::register_themes(cx);
    });
    let original_locale = locale().to_string();
    let id = WorkspaceTerminalId::new();
    let status_id = SharedString::from(format!("terminal-agent-status-{}", id.as_str()));
    let icon_id = SharedString::from(format!("terminal-agent-icon-{}", id.as_str()));
    let name_id = SharedString::from(format!("terminal-agent-name-{}", id.as_str()));
    let mut snapshot = starting_snapshot(&id);
    snapshot.lifecycle = L::Alive;
    snapshot.work = W::WaitingForPermission;
    snapshot.session_name = Some("长会话名称 / Long session name 🛠 ".repeat(12));
    let runtime = Arc::new(Fixture::new());
    runtime.set_agent_snapshot(snapshot.clone());
    let supplied = runtime.clone();
    let (root, cx) = cx.add_window_view(move |window, cx| {
        let panel =
            cx.new(|cx| TerminalPanel::new(id, PathBuf::from("/"), Factory(supplied), window, cx));
        let observation = cx.observe(&panel, |_, _, cx| cx.notify());
        TitleRoot {
            panel,
            _observation: observation,
        }
    });
    cx.run_until_parked();
    let panel = root.read_with(cx, |root, _| root.panel.clone());
    for kind in [
        TerminalAgentKind::ClaudeCode,
        TerminalAgentKind::Codex,
        TerminalAgentKind::OpenCode,
        TerminalAgentKind::Pi,
    ] {
        snapshot.kind = kind;
        runtime.set_agent_snapshot(snapshot.clone());
        runtime.mark_changed();
        assert!(panel.update(cx, |panel, cx| panel.poll(cx)));
        for language in ["en-US", "zh-CN"] {
            set_locale(language);
            for mode in [ThemeMode::Light, ThemeMode::Dark] {
                for rem in [16., 20.] {
                    for width in [320., 1200.] {
                        cx.simulate_resize(gpui_kit::size(px(width), px(300.)));
                        cx.update(|window, cx| {
                            Theme::change(mode, Some(window), cx);
                            Theme::update(cx, |theme| theme.font_size = px(rem));
                            window.set_rem_size(px(rem));
                            window.render_frame(cx);
                            let icon = window.find(icon_id.clone());
                            let dot = window.find(status_id.clone());
                            assert_eq!(icon.bounds().size, gpui_kit::size(px(rem), px(rem)));
                            // Taffy snaps fractional rem sizes to the pixel grid.
                            let expected_dot = px(rem * 7. / 16.);
                            assert!((dot.bounds().size.width - expected_dot).abs() <= px(0.5));
                            assert!((dot.bounds().size.height - expected_dot).abs() <= px(0.5));
                            assert_eq!(dot.bounds().right(), icon.bounds().right());
                            assert_eq!(dot.bounds().bottom(), icon.bounds().bottom());
                            assert!(icon.label().unwrap().contains(&copy(
                                MessageId::TerminalAgentWaitingForPermission,
                                &[]
                            )));
                            assert!(icon.label().unwrap().starts_with(kind.name()));
                            assert_eq!(dot.label(), icon.label());
                            assert!(window.find(name_id.clone()).bounds().right() <= px(width));
                        });
                    }
                }
            }
        }
    }
    set_locale(&original_locale);
    assert!(runtime.writes().is_empty());
}

struct TitleRoot {
    panel: Entity<FixturePanel>,
    _observation: Subscription,
}

impl Render for TitleRoot {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.panel
            .update(cx, |panel, cx| panel.title(window, cx).into_any_element())
    }
}

#[gpui_kit::test]
fn session_name_refreshes_the_rendered_tab_without_terminal_output(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        octarium_ui_theme::register_themes(cx);
    });
    let id = WorkspaceTerminalId::new();
    let title_id = SharedString::from(format!("terminal-agent-name-{}", id.as_str()));
    let mut snapshot = starting_snapshot(&id);
    let runtime = Arc::new(Fixture::new());
    runtime.set_agent_snapshot(snapshot.clone());
    let supplied = runtime.clone();
    let (root, cx) = cx.add_window_view(move |window, cx| {
        let panel =
            cx.new(|cx| TerminalPanel::new(id, PathBuf::from("/"), Factory(supplied), window, cx));
        let observation = cx.observe(&panel, |_, _, cx| cx.notify());
        TitleRoot {
            panel,
            _observation: observation,
        }
    });
    cx.run_until_parked();
    let panel = root.read_with(cx, |root, _| root.panel.clone());
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find(title_id.clone()).value(), Some("OpenCode"));
    });
    for name in [Some("当前任务"), Some("Renamed while idle"), None] {
        snapshot.session_name = name.map(str::to_owned);
        snapshot.revision += 1;
        runtime.set_agent_snapshot(snapshot.clone());
        runtime.mark_changed();
        assert!(panel.update(cx, |panel, cx| panel.poll(cx)));
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert_eq!(
                window.find(title_id.clone()).value(),
                Some(name.unwrap_or("OpenCode"))
            );
        });
    }
    assert!(
        runtime.writes().is_empty(),
        "metadata must not inject PTY input"
    );
}
