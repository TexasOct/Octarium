//! Painted agent-first selection through the actual creation page.
use std::sync::{Arc, Mutex};

use gpui_kit::{component::Root, test::TestWindowExt as _};

use super::*;

#[derive(Default)]
struct Pending {
    result: Option<Result<SettingsSnapshot, String>>,
    waker: Option<std::task::Waker>,
}
fn agent_settings(agent: &str) -> SettingsSnapshot {
    let mut snapshot = settings(&format!("{agent}-model"), "high", &format!("{agent}-model"));
    snapshot.models[0].name = format!("{agent} model");
    snapshot
        .local
        .as_mut()
        .unwrap()
        .selected_model
        .as_mut()
        .unwrap()
        .name = format!("{agent} model");
    snapshot.agent = Some(agent.into());
    snapshot.project_agent = Some(agent.into());
    snapshot.agents = ["first", "second"]
        .into_iter()
        .map(|key| octarium_api::snapshots::AgentOption::new(key, key, true, None))
        .collect();
    snapshot
}

#[gpui_kit::test]
fn choosing_agent_clears_old_model_waits_for_catalog_and_submits_exact_agent(
    cx: &mut TestAppContext,
) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        octarium_ui_theme::register_themes(cx);
    });
    let calls = Arc::new(Mutex::new(Vec::new()));
    let captured_calls = calls.clone();
    let pending = Arc::new(Mutex::new(Pending::default()));
    let held = pending.clone();
    let reader: crate::client::ProjectAgentSettingsReader = Arc::new(move |_, agent| {
        captured_calls.lock().unwrap().push(agent.clone());
        if agent.is_none() {
            return Box::pin(async { Ok(agent_settings("first")) });
        }
        let held = held.clone();
        Box::pin(std::future::poll_fn(move |cx| {
            let mut pending = held.lock().unwrap();
            if let Some(result) = pending.result.take() {
                std::task::Poll::Ready(result)
            } else {
                pending.waker = Some(cx.waker().clone());
                std::task::Poll::Pending
            }
        }))
    });
    let selected = Arc::new(Mutex::new(Vec::new()));
    let selected_calls = selected.clone();
    let selector: crate::client::ProjectAgentSelection = Arc::new(move |project, agent| {
        let selected_calls = selected_calls.clone();
        Box::pin(async move {
            selected_calls.lock().unwrap().push((project, agent));
            Ok(())
        })
    });
    let submitted = Rc::new(std::cell::RefCell::new(None));
    let captured = submitted.clone();
    let mut page = None;
    let (_, visual) = cx.add_window_view(|window, cx| {
        let mut choices = projects(None);
        choices.reader = Some(reader);
        choices.select_agent = Some(selector);
        let view = NewWorkspacePage::new(
            choices,
            SupportedLocale::EnUs,
            Rc::new(move |_, _, payload| *captured.borrow_mut() = Some(payload)),
            Rc::new(|_, _| {}),
            window,
            cx,
        );
        page = Some(view.clone());
        Root::new(view, window, cx)
    });
    let page = page.unwrap();
    visual.run_until_parked();
    visual.update(|window, cx| {
        window.render_frame(cx);
        window.input("Retain my draft", cx);
        window.click("workspace-create-agent", cx);
    });
    visual.run_until_parked();
    visual.update(|window, cx| {
        window.render_frame(cx);
        window.click("workspace-create-agent-option-second", cx);
    });
    visual.run_until_parked();
    assert_eq!(*calls.lock().unwrap(), [None, Some("second".into())]);
    assert_eq!(selected.lock().unwrap().len(), 1);
    assert_eq!(selected.lock().unwrap()[0].1, "second");
    page.read_with(visual, |page, cx| {
        assert!(page.catalog_loading);
        assert!(page.model.is_none());
        assert!(page.thinking.is_none());
        assert_eq!(page.prompt(cx), "Retain my draft");
    });
    visual.update(|window, cx| window.press("enter", cx));
    assert!(
        submitted.borrow().is_none(),
        "loading cannot submit the former agent's model"
    );
    let waker = {
        let mut pending = pending.lock().unwrap();
        pending.result = Some(Ok(agent_settings("second")));
        pending.waker.take()
    };
    if let Some(waker) = waker {
        waker.wake();
    }
    visual.run_until_parked();
    visual.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("workspace-create-agent-value").label(),
            Some("second")
        );
        assert_eq!(
            window.find("workspace-create-model-value").label(),
            Some("second model")
        );
        let agent = window.find("workspace-create-agent").bounds();
        let model = window.find("workspace-create-model").bounds();
        assert!(
            agent.right() <= model.left(),
            "agent precedes its model in the toolbar"
        );
        window.press("enter", cx);
    });
    let payload = submitted
        .borrow_mut()
        .take()
        .expect("submitted after catalog completion");
    let initial = payload.initial.unwrap();
    assert_eq!(initial.agent.as_deref(), Some("second"));
    assert_eq!(initial.model.unwrap().identity.id, "second-model");
    assert_eq!(payload.prompt, "Retain my draft");
}
