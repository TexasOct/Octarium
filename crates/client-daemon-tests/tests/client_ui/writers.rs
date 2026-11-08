//! Client writer lifecycle through remote startup, without daemon-owned writers.
use std::time::{Duration, Instant};

use octarium_client::startup::NativeStartupResources;
use octarium_store::persistence::UiStateV3;
use octarium_ui_app::{
    client::{
        ClientPreferencesWriter, CloseFailureReason, ClosePhase, NativeWindowResources, Preferences,
    },
    persistence::{CloseFlushOutcome, PairedCloseWriters},
};

use super::fixture::ClientFixture;

fn receive<T>(cx: &mut gpui_kit::TestAppContext, result: &std::sync::mpsc::Receiver<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        cx.background_executor
            .advance_clock(Duration::from_millis(2));
        cx.run_until_parked();
        if let Ok(value) = result.try_recv() {
            return value;
        }
        assert!(Instant::now() < deadline, "writer did not retire");
        std::thread::yield_now();
    }
}

#[gpui_kit::test]
fn remote_preferences_retire_through_app(cx: &mut gpui_kit::TestAppContext) {
    let fixture = ClientFixture::new(&UiStateV3::default());
    let mut resources = fixture.resources(1);
    let store = fixture.client_store();
    let mut preferences = store.load().unwrap();
    preferences.locale_override = Some("zh-CN".into());
    resources
        .writer
        .schedule_preferences(Preferences {
            appearance: preferences.appearance,
            theme_preset: preferences.theme_preset,
            locale_override: preferences.locale_override.clone(),
        })
        .unwrap();
    let fonts = octarium_domain::settings::fonts::FontPreferences::default();
    resources.writer.schedule_fonts(fonts.clone()).unwrap();
    resources
        .writer
        .schedule_syntax_theme(octarium_domain::settings::syntax::SyntaxThemePatch::Light(
            Some("InspiredGitHub".into()),
        ))
        .unwrap();
    let revision = resources
        .writer
        .schedule_navigation(octarium_ui_app::client::Navigation {
            project_order: vec![],
            workspace_order: vec![],
            active_workspace: None,
        })
        .unwrap();
    assert_eq!(
        resources
            .writer
            .activated
            .as_ref()
            .unwrap()
            .flush(Duration::from_secs(3))
            .unwrap(),
        revision
    );
    let result = resources.writer.retire_until(
        cx.background_executor.clone(),
        Instant::now() + Duration::from_secs(3),
    );
    // The paired outcome's revision belongs to the absent GUI metadata writer.
    assert_eq!(
        receive(cx, &result),
        CloseFlushOutcome::Persisted { revision: 0 }
    );
    assert_eq!(store.load().unwrap(), preferences);
    assert_eq!(store.load_fonts().unwrap(), fonts);
    assert_eq!(
        store.load_syntax_themes().unwrap().light.as_deref(),
        Some("InspiredGitHub")
    );
    let document = store.load_document().unwrap();
    assert!(document.active_workspace.is_none());
    assert!(
        document
            .backends
            .iter()
            .all(|backend| backend.project_order.is_empty() && backend.workspace_order.is_empty())
    );
    assert!(matches!(
        result.try_recv(),
        Err(std::sync::mpsc::TryRecvError::Disconnected)
    ));
}

#[test]
fn remote_writer_shutdown_rejects_new_fonts_and_navigation() {
    let fixture = ClientFixture::new(&UiStateV3::default());
    let mut resources = fixture.resources(5);
    resources
        .writer
        .activated
        .as_mut()
        .unwrap()
        .shutdown(Duration::from_secs(3))
        .unwrap();
    assert!(resources.writer.schedule_fonts(Default::default()).is_err());
    assert!(
        resources
            .writer
            .schedule_navigation(octarium_ui_app::client::Navigation {
                project_order: vec![],
                workspace_order: vec![],
                active_workspace: None,
            })
            .is_err()
    );
}

#[gpui_kit::test]
fn remote_writer_preserves_supplied_expired_deadline(cx: &mut gpui_kit::TestAppContext) {
    let fixture = ClientFixture::new(&UiStateV3::default());
    let resources = fixture.resources(2);
    let result = resources.writer.retire_until(
        cx.background_executor.clone(),
        Instant::now() - Duration::from_millis(1),
    );
    let CloseFlushOutcome::Failed {
        failure_reason,
        reason,
    } = receive(cx, &result)
    else {
        panic!("expired close succeeded");
    };
    assert_eq!(failure_reason, CloseFailureReason::DeadlineExceeded);
    assert_eq!(
        reason,
        "timed out after 2 seconds waiting for client preference shutdown"
    );
    assert!(matches!(
        result.try_recv(),
        Err(std::sync::mpsc::TryRecvError::Disconnected)
    ));
}

#[gpui_kit::test]
fn native_classified_admission_and_retirement_keep_actual_deadline_reason(
    cx: &mut gpui_kit::TestAppContext,
) {
    let fixture = ClientFixture::new(&UiStateV3::default());
    let mut native = NativeStartupResources::new(fixture.resources(3));
    let expired = Instant::now() - Duration::from_millis(1);
    let failure = native.hold_close_admission_classified(expired).unwrap_err();
    assert_eq!(failure.phase(), ClosePhase::Admission);
    assert_eq!(failure.reason(), CloseFailureReason::DeadlineExceeded);
    assert_eq!(
        failure.into_detail(),
        "DeadlineExceeded: client admission deadline elapsed"
    );
    let deadline = Instant::now() + Duration::from_secs(3);
    native.hold_close_admission_classified(deadline).unwrap();
    let failure = native
        .hold_close_admission_classified(deadline)
        .unwrap_err();
    assert_eq!(failure.phase(), ClosePhase::Admission);
    assert_eq!(failure.reason(), CloseFailureReason::Busy);
    assert_eq!(
        failure.into_detail(),
        "workspace shutdown admission is already held"
    );
    let result = native.retire_window_classified(cx.background_executor.clone(), expired);
    let failure = receive(cx, &result).unwrap_err();
    assert_eq!(failure.reason(), CloseFailureReason::DeadlineExceeded);
    match failure.phase() {
        ClosePhase::Writers => assert_eq!(
            failure.into_detail(),
            "timed out after 2 seconds waiting for client preference shutdown"
        ),
        ClosePhase::Retirement => {
            assert_eq!(failure.into_detail(), "native close deadline exceeded")
        }
        phase => panic!("unexpected deadline failure phase: {phase:?}"),
    }
    assert!(matches!(
        result.try_recv(),
        Err(std::sync::mpsc::TryRecvError::Disconnected)
    ));
}

#[gpui_kit::test]
fn native_classified_retirement_success_delivers_once_after_client_receipt(
    cx: &mut gpui_kit::TestAppContext,
) {
    let fixture = ClientFixture::new(&UiStateV3::default());
    let mut resources = fixture.resources(4);
    let revision = resources
        .writer
        .schedule_preferences(Preferences {
            appearance: Default::default(),
            theme_preset: Default::default(),
            locale_override: Some("zh-CN".into()),
        })
        .unwrap();
    let mut native = NativeStartupResources::new(resources);
    let deadline = Instant::now() + Duration::from_secs(3);
    native.hold_close_admission_classified(deadline).unwrap();
    let result = native.retire_window_classified(cx.background_executor.clone(), deadline);
    receive(cx, &result).unwrap();
    assert!(matches!(
        result.try_recv(),
        Err(std::sync::mpsc::TryRecvError::Disconnected)
    ));
    assert_eq!(
        fixture.client_store().load().unwrap().locale_override,
        Some("zh-CN".into())
    );
    assert_eq!(revision, 1);
}
