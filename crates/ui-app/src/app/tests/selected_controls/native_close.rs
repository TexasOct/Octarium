use super::*;

fn root_precommit_refusal(cx: &mut TestAppContext, active: bool) {
    let backend = ClosingBackend::new(active);
    let (root, host, spy, mut visual) = mounted_native_app(cx, backend.clone(), None);
    spy.lock().unwrap().fail_native_admission = true;
    let id = minipi_domain::SessionId::new("anchor");
    let sessions = root.read_with(&visual, |root, _| {
        root.selected.as_ref().unwrap().sessions.clone()
    });
    let original = sessions.read().resource(&id).unwrap();
    root.update(&mut visual, |_, cx| {
        sessions
            .set_draft(
                &id,
                minipi_domain::session::DraftMode::Prompt,
                "root original draft".into(),
                cx,
            )
            .unwrap()
    });
    assert!(!visual.simulate_close());
    assert!(host.is_closing());
    if active {
        visual.update(|window, cx| {
            window.render_frame(cx);
            window.click("window-close-confirm", cx);
        });
    }
    poll_native_root(&root, &mut visual);
    assert!(!host.is_closing());
    assert!(!root.read_with(&visual, |root, _| root.closing));
    let token = backend.prepare();
    poll_native_root(&root, &mut visual);
    let cancel = backend.next();
    assert!(
        matches!(cancel.payload,Command::CancelSessionClose{token:ref actual} if actual==&token)
    );
    cancel
        .completion
        .complete(Ok(CommandResult::Applied { revision: 2 }))
        .unwrap();
    poll_native_root(&root, &mut visual);
    assert_eq!(
        sessions.read().resource(&id).unwrap().entity_id(),
        original.entity_id()
    );
    original.read_with(&visual, |r, _| {
        assert_eq!(r.drafts().prompt, "root original draft")
    });
    assert_eq!(spy.lock().unwrap().native_retired, 0);
    assert_eq!(spy.lock().unwrap().native_cancelled, 1);
}
#[gpui_kit::test]
fn root_precommit_refusal_cases(cx: &mut TestAppContext) {
    for (label, active) in [
        ("idle close withdraws original preparation", false),
        ("active confirm withdraws original preparation", true),
    ] {
        eprintln!("root precommit refusal case: {label}");
        root_precommit_refusal(cx, active);
    }
}
#[gpui_kit::test]
fn rework_root_terminal_physically_settles_before_native_bundle_retirement(
    cx: &mut TestAppContext,
) {
    let runtime = terminal_runtime();
    let backend = ClosingBackend::new(false);
    let (root, host, spy, mut visual) = mounted_native_app(cx, backend, Some(runtime.clone()));
    mount_test_terminal(
        &root,
        &minipi_domain::workspace::WorkspaceTerminalId::new(),
        &mut visual,
    );
    // This root has no Session presentations; the terminal still has its admitted start guard.
    let retained = root.update(&mut visual, |root, _| root.selected.take());
    assert!(!visual.simulate_close());
    poll_native_root(&root, &mut visual);
    poll_native_root(&root, &mut visual);
    assert!(runtime.requests.load(std::sync::atomic::Ordering::SeqCst) > 0);
    assert_eq!(
        spy.lock().unwrap().native_retired,
        0,
        "Backend/writers must retain the original bundle while terminal cleanup is blocked"
    );
    assert!(host.is_closing());
    runtime
        .reaped
        .store(true, std::sync::atomic::Ordering::SeqCst);
    for _ in 0..100 {
        visual.run_until_parked();
        poll_native_root(&root, &mut visual);
        if spy.lock().unwrap().native_retired == 1 {
            break;
        }
        std::thread::yield_now();
    }
    assert_eq!(spy.lock().unwrap().native_retired, 1);
    drop(retained);
}
