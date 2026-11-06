use std::{path::PathBuf, sync::Arc};

use gpui_kit::{
    TestAppContext, VisualContext as _,
    component::dock::{DockArea, DockPlacement, DockSkin, PanelHandle, PanelId},
};
use octarium_domain::workspace::{WorkspacePanelPayload, WorkspaceTabKey};
use octarium_ui_workspace::dock::WorkspaceDockHandle;

use super::*;
use crate::{runtime::TerminalFactory, test_support::Fixture};

fn started_panel(
    cx: &mut gpui_kit::VisualTestContext,
    id: WorkspaceTerminalId,
    runtime: Arc<Fixture>,
) -> Entity<TerminalPanel<Fixture>> {
    cx.new_window_entity(move |window, cx| {
        TerminalPanel::new(id, PathBuf::from("/"), Factory(runtime), window, cx)
    })
}

struct Factory(Arc<Fixture>);
impl TerminalFactory for Factory {
    type Runtime = Fixture;
    fn spawn(self, _: &std::path::Path) -> Result<Arc<Fixture>, String> {
        Ok(self.0)
    }
}

#[gpui_kit::test]
fn terminal_panel_registry_survives_dock_replacement_and_reuses_saved_slot(
    cx: &mut TestAppContext,
) {
    let cx = cx.add_empty_window();
    let id = WorkspaceTerminalId::new();
    let workspace = WorkspaceId::new();
    let key = WorkspaceTabKey::terminal(id.clone());
    // Construct the retained panel without touching the operator's shell configuration.
    let panel = cx.new_window_entity(|_, cx| {
        crate::TerminalPanel::<crate::runtime::NoTerminalRuntime>::unstarted(id.clone(), cx)
    });
    let area = cx.new_window_entity(|window, cx| {
        DockArea::new("terminal-registry", Some(1), window, cx).with_renderer(DockSkin::new(cx))
    });
    let mut dock = WorkspaceDockHandle::from_area(area);
    let saved = cx.update(|window, cx| {
        assert!(
            dock.insert(
                key.clone(),
                Arc::new(PanelHandle::new(panel.clone())),
                None,
                window,
                cx
            )
            .unwrap()
        );
        dock.capture(cx)
    });
    assert_eq!(
        cx.update(|_, cx| dock.terminal_slots(cx)).get(&id),
        Some(&true)
    );
    let replacement_area = cx.new_window_entity(|window, cx| {
        DockArea::new("terminal-registry-replacement", Some(1), window, cx)
            .with_renderer(DockSkin::new(cx))
    });
    let mut replacement = WorkspaceDockHandle::from_area(replacement_area.clone());
    let mut registry = TerminalRegistry::default();
    let retained = cx.update(|window, cx| {
        replacement.restore(&saved, window, cx).unwrap();
        assert_eq!(replacement.terminal_slots(cx).get(&id), Some(&true));
        assert!(replacement.contains_slot(&key, cx));
        let retained = registry.get_or_insert_with(workspace.clone(), id.clone(), || panel.clone());
        assert_eq!(retained.entity_id(), panel.entity_id());
        assert!(
            replacement
                .register(
                    key.clone(),
                    Arc::new(PanelHandle::new(retained.clone())),
                    window,
                    cx
                )
                .unwrap()
        );
        assert!(replacement.contains_slot(&key, cx));
        retained
    });
    let live: PanelId = panel.entity_id().into();
    let mounted_live = cx.cx.update(|cx| {
        replacement_area
            .read(cx)
            .layout(DockPlacement::Center)
            .unwrap()
            .panels()
            .any(|panel_id| panel_id == live)
    });
    assert!(mounted_live);
    assert!(retained.read_with(cx, |panel, _| panel.runtime().is_none()));
    let restored = cx.update(|_, cx| replacement.capture(cx));
    assert_eq!(saved.center.children, restored.center.children);
    assert_eq!(saved.version, restored.version);
    assert_eq!(saved.center.panel_name, restored.center.panel_name);
    assert!(matches!(
        restored.center.info,
        gpui_kit::component::dock::PanelInfo::Stack { axis: 0, .. }
    ));
    assert_eq!(
        panel.read_with(cx, gpui_kit::component::dock::BasePanel::dump),
        octarium_ui_framework::encode_panel_state(&WorkspacePanelPayload::Terminal(id))
    );
}

#[gpui_kit::test]
fn explicit_close_retires_panel_until_cleanup_finished(cx: &mut TestAppContext) {
    let cx = cx.add_empty_window();
    let workspace = WorkspaceId::new();
    let id = WorkspaceTerminalId::new();
    let runtime = Arc::new(Fixture::new());
    let panel = started_panel(cx, id.clone(), runtime.clone());
    cx.run_until_parked();
    assert!(panel.read_with(cx, |panel, _| panel.runtime().is_some()));
    let mut registry = TerminalRegistry::default();
    registry.get_or_insert_with(workspace.clone(), id.clone(), || panel.clone());
    cx.cx.update(|cx| registry.close(&workspace, &id, cx));
    assert!(runtime.closing());
    assert_eq!(runtime.requests(), 1);
    // Retention lasts until the runtime reports actual cleanup.
    assert_eq!(cx.cx.update(|cx| registry.runtimes(cx)).len(), 1);
    cx.cx.update(|cx| registry.poll(&workspace, cx));
    assert_eq!(cx.cx.update(|cx| registry.runtimes(cx)).len(), 1);
    runtime.reap();
    cx.cx.update(|cx| registry.poll(&workspace, cx));
    assert!(cx.cx.update(|cx| registry.runtimes(cx)).is_empty());
    // The closed slot is vacant again, so an explicit launch is admitted.
    let replacement = started_panel(cx, id.clone(), Arc::new(Fixture::new()));
    let admitted =
        registry.get_or_insert_with(workspace.clone(), id.clone(), || replacement.clone());
    assert_eq!(admitted.entity_id(), replacement.entity_id());
}

#[gpui_kit::test]
fn poll_reconciles_closed_workspaces_and_detached_dock_slots(cx: &mut TestAppContext) {
    let cx = cx.add_empty_window();
    let active = WorkspaceId::new();
    let hidden = WorkspaceId::new();
    let mounted_id = WorkspaceTerminalId::new();
    let detached_id = WorkspaceTerminalId::new();
    let hidden_id = WorkspaceTerminalId::new();
    let mounted_runtime = Arc::new(Fixture::new());
    let detached_runtime = Arc::new(Fixture::new());
    let hidden_runtime = Arc::new(Fixture::new());
    let mounted = started_panel(cx, mounted_id.clone(), mounted_runtime.clone());
    let detached = started_panel(cx, detached_id.clone(), detached_runtime.clone());
    let hidden_panel = started_panel(cx, hidden_id.clone(), hidden_runtime.clone());
    cx.run_until_parked();
    let mut registry = TerminalRegistry::default();
    registry.get_or_insert_with(active.clone(), mounted_id.clone(), || mounted.clone());
    registry.get_or_insert_with(active.clone(), detached_id.clone(), || detached.clone());
    registry.get_or_insert_with(hidden.clone(), hidden_id.clone(), || hidden_panel.clone());
    // An unavailable dock detaches nothing.
    let outcome = cx
        .cx
        .update(|cx| registry.reconcile(&active, |_| true, None, cx));
    assert_eq!(outcome, Reconciliation::default());
    let slots = HashMap::from([(mounted_id.clone(), true)]);
    let outcome = cx
        .cx
        .update(|cx| registry.reconcile(&active, |_| true, Some(&slots), cx));
    assert!(!outcome.changed);
    assert_eq!(outcome.detached, vec![detached_id.clone()]);
    assert!(detached_runtime.closing());
    assert_eq!(detached_runtime.requests(), 1);
    // The detached terminal stays retained until its runtime reports cleanup.
    assert_eq!(cx.cx.update(|cx| registry.runtimes(cx)).len(), 3);
    mounted_runtime.mark_changed();
    hidden_runtime.mark_changed();
    let outcome = cx
        .cx
        .update(|cx| registry.reconcile(&active, |_| true, Some(&slots), cx));
    assert!(outcome.changed);
    assert!(outcome.detached.is_empty());
    assert!(!mounted_runtime.take_changed());
    // Hidden workspaces are retained but not polled for changes.
    assert!(hidden_runtime.take_changed());
    let outcome = cx.cx.update(|cx| {
        registry.reconcile(&active, |workspace| workspace == &active, Some(&slots), cx)
    });
    // A closed workspace is retired without being a detached dock slot.
    assert!(outcome.detached.is_empty());
    assert!(hidden_runtime.closing());
    assert_eq!(cx.cx.update(|cx| registry.runtimes(cx)).len(), 3);
    for runtime in [&mounted_runtime, &detached_runtime, &hidden_runtime] {
        runtime.reap();
    }
    let outcome = cx.cx.update(|cx| {
        registry.reconcile(&active, |workspace| workspace == &active, Some(&slots), cx)
    });
    assert!(outcome.detached.is_empty());
    // Only the live slot of the active workspace remains after cleanup finished.
    let remaining = cx.cx.update(|cx| registry.runtimes(cx));
    assert_eq!(remaining.len(), 1);
    assert!(Arc::ptr_eq(&remaining[0], &mounted_runtime));
}

#[gpui_kit::test]
fn deferred_close_uses_one_shared_deadline_for_every_runtime(cx: &mut TestAppContext) {
    let cx = cx.add_empty_window();
    let workspace = WorkspaceId::new();
    let first_id = WorkspaceTerminalId::new();
    let second_id = WorkspaceTerminalId::new();
    let first_runtime = Arc::new(Fixture::new());
    let second_runtime = Arc::new(Fixture::new());
    let first = started_panel(cx, first_id.clone(), first_runtime.clone());
    let second = started_panel(cx, second_id.clone(), second_runtime.clone());
    cx.run_until_parked();
    let mut registry = TerminalRegistry::default();
    registry.get_or_insert_with(workspace.clone(), first_id.clone(), || first.clone());
    registry.get_or_insert_with(workspace.clone(), second_id.clone(), || second.clone());
    first_runtime.reap();
    second_runtime.reap();
    let deadline = Instant::now() + SHUTDOWN_DEADLINE;
    let starts = match cx.cx.update(|cx| registry.begin_deferred_close(cx)) {
        DeferredClose::Started { starts } => starts,
        _ => panic!("a retained registry must begin a deferred close"),
    };
    assert_eq!(starts.len(), 2);
    assert!(first_runtime.closing());
    assert!(second_runtime.closing());
    let result = cx.cx.update(|cx| registry.shutdown_all(cx, deadline));
    assert_eq!(result, Ok(()));
    assert_eq!(first_runtime.shutdown_deadlines(), vec![deadline]);
    assert_eq!(second_runtime.shutdown_deadlines(), vec![deadline]);
    assert_eq!(
        cx.cx.update(|_| registry.finish_deferred_close(Ok(()))),
        Ok(())
    );
    assert!(registry.shutdown_started);
    assert!(registry.shutdown_ready);
    // A completed close is not restarted.
    assert!(matches!(
        cx.cx.update(|cx| registry.begin_deferred_close(cx)),
        DeferredClose::NotNeeded
    ));
}

#[gpui_kit::test]
fn deferred_close_aggregates_failures_under_one_deadline(cx: &mut TestAppContext) {
    let cx = cx.add_empty_window();
    let workspace = WorkspaceId::new();
    let first_id = WorkspaceTerminalId::new();
    let second_id = WorkspaceTerminalId::new();
    let first_runtime = Arc::new(Fixture::new());
    let second_runtime = Arc::new(Fixture::new());
    first_runtime.fail_shutdown("alpha failure");
    second_runtime.fail_shutdown("beta failure");
    let first = started_panel(cx, first_id.clone(), first_runtime.clone());
    let second = started_panel(cx, second_id.clone(), second_runtime.clone());
    cx.run_until_parked();
    let mut registry = TerminalRegistry::default();
    registry.get_or_insert_with(workspace.clone(), first_id.clone(), || first.clone());
    registry.get_or_insert_with(workspace.clone(), second_id.clone(), || second.clone());
    let deadline = Instant::now() + SHUTDOWN_DEADLINE;
    assert!(matches!(
        cx.cx.update(|cx| registry.begin_deferred_close(cx)),
        DeferredClose::Started { .. }
    ));
    let error = cx
        .cx
        .update(|cx| registry.shutdown_all(cx, deadline))
        .unwrap_err();
    let mut reasons: Vec<_> = error.split("; ").collect();
    reasons.sort_unstable();
    assert_eq!(reasons, vec!["alpha failure", "beta failure"]);
    assert_eq!(first_runtime.shutdown_deadlines(), vec![deadline]);
    assert_eq!(second_runtime.shutdown_deadlines(), vec![deadline]);
    let finished = cx.cx.update(|_| registry.finish_deferred_close(Err(error)));
    let finished = finished.unwrap_err();
    let mut finished_reasons: Vec<_> = finished.split("; ").collect();
    finished_reasons.sort_unstable();
    assert_eq!(finished_reasons, vec!["alpha failure", "beta failure"]);
    assert!(registry.shutdown_started);
    assert!(!registry.shutdown_ready);
    // A failed close stays in flight instead of reporting readiness.
    assert!(matches!(
        cx.cx.update(|cx| registry.begin_deferred_close(cx)),
        DeferredClose::InProgress
    ));
}

#[gpui_kit::test]
fn deferred_close_awaits_pending_starts_before_collecting_runtimes(cx: &mut TestAppContext) {
    use std::{cell::RefCell, rc::Rc, time::Instant};
    let cx = cx.add_empty_window();
    let workspace = WorkspaceId::new();
    let started_id = WorkspaceTerminalId::new();
    let pending_id = WorkspaceTerminalId::new();
    let started_runtime = Arc::new(Fixture::new());
    let pending_runtime = Arc::new(Fixture::new());
    let started = started_panel(cx, started_id.clone(), started_runtime.clone());
    cx.run_until_parked();
    // Created without pumping, so its physical launch is still pending when the
    // deferred close begins.
    let pending = started_panel(cx, pending_id.clone(), pending_runtime.clone());
    let registry = Rc::new(RefCell::new(TerminalRegistry::default()));
    {
        let mut registry = registry.borrow_mut();
        registry.get_or_insert_with(workspace.clone(), started_id.clone(), || started.clone());
        registry.get_or_insert_with(workspace.clone(), pending_id.clone(), || pending.clone());
    }
    started_runtime.reap();
    pending_runtime.reap();
    let began = Instant::now();
    let starts = match cx
        .cx
        .update(|cx| registry.borrow_mut().begin_deferred_close(cx))
    {
        DeferredClose::Started { starts } => starts,
        _ => panic!("a retained registry must begin a deferred close"),
    };
    assert_eq!(starts.len(), 2);
    // A pending launch owns no runtime yet, so collection must wait for its start.
    cx.cx.update(|cx| {
        let runtimes = registry.borrow().runtimes(cx);
        assert_eq!(runtimes.len(), 1);
        assert!(Arc::ptr_eq(&runtimes[0], &started_runtime));
    });
    let executor = cx.background_executor.clone();
    let collected = Rc::new(RefCell::new(None));
    let result_slot = collected.clone();
    let registry_task = registry.clone();
    cx.cx
        .spawn(move |async_app| async move {
            let result = deferred_shutdown(starts, executor, || {
                async_app.update(|cx| registry_task.borrow().runtimes(cx))
            })
            .await;
            *result_slot.borrow_mut() = Some(result);
        })
        .detach();
    cx.run_until_parked();
    assert_eq!(collected.borrow_mut().take(), Some(Ok(())));
    // The shell composed only after the close request, so its settlement stops
    // it instead of the closing panel adopting the runtime.
    assert!(pending_runtime.closing());
    assert_eq!(pending_runtime.requests(), 1);
    assert!(pending_runtime.shutdown_deadlines().is_empty());
    assert!(pending.read_with(cx, |panel, _| panel.runtime().is_none()));
    // The shared deadline is computed only after the last start completed.
    let deadlines = started_runtime.shutdown_deadlines();
    assert_eq!(deadlines.len(), 1);
    assert!(deadlines[0] >= began + SHUTDOWN_DEADLINE);
    assert!(deadlines[0] <= Instant::now() + SHUTDOWN_DEADLINE);
    let mut registry = registry.borrow_mut();
    assert!(registry.shutdown_started);
    assert_eq!(registry.finish_deferred_close(Ok(())), Ok(()));
    assert!(registry.shutdown_ready);
}

#[gpui_kit::test]
fn launch_admission_refuses_closing_shutdown_and_switching(cx: &mut TestAppContext) {
    let cx = cx.add_empty_window();
    let workspace = WorkspaceId::new();
    let id = WorkspaceTerminalId::new();
    let runtime = Arc::new(Fixture::new());
    let panel = started_panel(cx, id.clone(), runtime.clone());
    cx.run_until_parked();
    runtime.reap();
    let mut registry = TerminalRegistry::default();
    assert!(registry.admits_launch(false, false));
    assert!(!registry.admits_launch(true, false));
    assert!(!registry.admits_launch(false, true));
    registry.get_or_insert_with(workspace.clone(), id.clone(), || panel.clone());
    assert!(registry.admits_launch(false, false));
    assert!(matches!(
        cx.cx.update(|cx| registry.begin_deferred_close(cx)),
        DeferredClose::Started { .. }
    ));
    // An in-flight deferred close refuses launches.
    assert!(!registry.admits_launch(false, false));
    assert_eq!(
        cx.cx.update(|_| registry.finish_deferred_close(Ok(()))),
        Ok(())
    );
    assert!(!registry.admits_launch(false, false));
}

#[gpui_kit::test]
fn observed_shell_exit_claims_one_automatic_close_per_active_terminal(cx: &mut TestAppContext) {
    let cx = cx.add_empty_window();
    let workspace = WorkspaceId::new();
    let other = WorkspaceId::new();
    let id = WorkspaceTerminalId::new();
    let hidden_id = WorkspaceTerminalId::new();
    let runtime = Arc::new(Fixture::new());
    let hidden = Arc::new(Fixture::new());
    let panel = started_panel(cx, id.clone(), runtime.clone());
    let hidden_panel = started_panel(cx, hidden_id.clone(), hidden.clone());
    cx.run_until_parked();
    let mut registry = TerminalRegistry::default();
    registry.get_or_insert_with(workspace.clone(), id.clone(), || panel.clone());
    registry.get_or_insert_with(other.clone(), hidden_id.clone(), || hidden_panel.clone());
    // A live shell never claims a close, and a hidden workspace is not swept.
    assert!(
        cx.cx
            .update(|cx| registry.exited(&workspace, cx))
            .is_empty()
    );
    hidden.mark_exited();
    assert!(
        cx.cx
            .update(|cx| registry.exited(&workspace, cx))
            .is_empty(),
        "only the active workspace settles its exited terminals"
    );
    runtime.mark_exited();
    assert_eq!(
        cx.cx.update(|cx| registry.exited(&workspace, cx)),
        vec![id.clone()]
    );
    assert!(
        cx.cx
            .update(|cx| registry.exited(&workspace, cx))
            .is_empty(),
        "the same exit owes one close request, not one per poll"
    );
    assert_eq!(
        cx.cx.update(|cx| registry.exited(&other, cx)),
        vec![hidden_id]
    );
}

#[gpui_kit::test]
fn managed_agent_tab_is_retained_after_exit(cx: &mut TestAppContext) {
    use octarium_api::{
        WorkspaceKey,
        terminal_agents::{TerminalAgentKind, TerminalAgentRunId, TerminalAgentSnapshot},
    };

    let cx = cx.add_empty_window();
    let id = WorkspaceTerminalId::new();
    let runtime = Arc::new(Fixture::new());
    let service = octarium_api::ServiceId {
        backend: octarium_api::BackendId::parse("test").unwrap(),
        epoch: 1,
    };
    runtime.set_agent_snapshot(TerminalAgentSnapshot::starting(
        TerminalAgentRunId::new(service, id.clone(), 0),
        WorkspaceKey {
            backend: octarium_api::BackendId::parse("test").unwrap(),
            workspace: WorkspaceId::new(),
        },
        TerminalAgentKind::OpenCode,
    ));
    let panel = started_panel(cx, id, runtime.clone());
    cx.run_until_parked();
    runtime.mark_exited();
    runtime.reap();
    let retained = panel.update(cx, |panel, _| panel.claim_exit_close());
    assert!(!retained);
    assert!(panel.read_with(cx, |panel, _| panel.exited()));
}
