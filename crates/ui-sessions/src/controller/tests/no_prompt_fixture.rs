//! Source-only until the complete owning UI target can compile and execute.
use octarium_api::{Backend as _, Command, CommandResult, Query, QueryResult, RequestPoll};

use super::*;

fn started_probe(cx: &mut TestAppContext) -> (Probe, &mut VisualTestContext) {
    started_probe_named(cx, "session-1")
}

pub(super) fn started_probe_named<'a>(
    cx: &'a mut TestAppContext,
    id: &str,
) -> (Probe, &'a mut VisualTestContext) {
    started_probe_catalog(cx, id, None)
}

pub(super) fn started_probe_catalog<'a>(
    cx: &'a mut TestAppContext,
    id: &str,
    catalog: Option<serde_json::Value>,
) -> (Probe, &'a mut VisualTestContext) {
    cx.update(gpui_kit::init);
    let session_root = tempfile::tempdir().expect("session root");
    let mut initial = summary(id);
    initial.workspace_root = session_root.path().to_path_buf();
    let owner = match catalog {
        Some(catalog) => {
            owner::FixtureOwner::with_start_catalog(session_root.path(), initial, catalog)
        }
        None => owner::FixtureOwner::with_start(session_root.path(), initial),
    };
    let controller = Rc::new(RefCell::new(TestController::with_owner(&owner)));
    let (root, cx) = cx.add_window_view(|_, _| Harness {
        panels: Vec::new(),
        renders: Cell::new(0),
    });
    (
        Probe {
            root,
            answered_startup: RefCell::new(std::collections::HashSet::new()),
            controller,
            owner,
            _session_root: session_root,
        },
        cx,
    )
}

#[gpui_kit::test]
fn registered_no_prompt_start_adopts_real_completion_without_replacing_view_or_draft(
    cx: &mut TestAppContext,
) {
    let (p, cx) = started_probe(cx);
    let id = SessionId::new("session-1");
    assert!(
        p.owner
            .backend
            .snapshot_subscribe(vec![], None)
            .unwrap()
            .snapshot
            .sessions
            .is_empty()
    );
    open(&p, cx, "session-1");
    let resource = resource_entity(&p, &id);
    resource.update(cx, |r, _| r.drafts_mut().prompt = "keep draft".into());
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        pump_backend(&p);
        p.controller.borrow_mut().drain(cx);
        if resource.read_with(cx, |r, _| r.has_runtime()) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "registered start completion and typed adoption"
        );
        std::thread::yield_now();
    }
    let query = p
        .owner
        .backend
        .query(Query::Session {
            session: octarium_api::SessionKey {
                workspace: p.owner.workspace.clone(),
                session: id.clone(),
            },
        })
        .unwrap();
    pump_backend(&p);
    let RequestPoll::Ready(Ok(QueryResult::Session(snapshot))) = query.try_poll().unwrap() else {
        panic!("actual public session query");
    };
    let started_generation = p
        .owner
        .runtime
        .lock()
        .unwrap()
        .running
        .get(&id)
        .copied()
        .expect("actual adapter start completed, beyond reservation");
    assert_eq!(snapshot.generation, Some(started_generation));
    assert_eq!(resource.entity_id(), resource_entity(&p, &id).entity_id());
    assert_eq!(
        resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
        "keep draft"
    );
    {
        let runtime = p.owner.runtime.lock().unwrap();
        assert_eq!(runtime.start_calls, 1);
        assert!(
            !runtime
                .command_types()
                .iter()
                .any(|kind| kind == "prompt" || kind == "set_session_name")
        );
    }
    // Release uses the observed lease and the original admitted API handle;
    // scheduling is never substituted for a physical stop/drain receipt.
    let lease = resource.read_with(cx, |r, _| {
        r.typed_observation().unwrap().lease.clone().unwrap()
    });
    let release = p
        .owner
        .backend
        .command(Command::ReleaseSession {
            lease: lease.clone(),
        })
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        pump_backend(&p);
        match release.try_poll().unwrap() {
            RequestPoll::Pending => {
                assert!(
                    Instant::now() < deadline,
                    "original physical release completion"
                );
                std::thread::yield_now();
            }
            RequestPoll::Ready(Ok(CommandResult::Released { lease: released })) => {
                assert_eq!(released, lease);
                break;
            }
            outcome => panic!("unexpected original release outcome: {outcome:?}"),
        }
    }
    let runtime = p.owner.runtime.lock().unwrap();
    assert_eq!(runtime.stop_calls, vec![(id.clone(), lease.generation)]);
    assert!(!runtime.running.contains_key(&id) && !runtime.reserved.contains_key(&id));
}
