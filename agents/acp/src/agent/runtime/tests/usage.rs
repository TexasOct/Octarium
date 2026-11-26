use std::time::{Duration, Instant};

use octarium_agent_protocol::*;
use octarium_domain::{SessionId, session::event::SessionEvent};

use super::super::SessionHost;

fn until(
    host: &mut SessionHost,
    mut done: impl FnMut(&[AgentEnvelope]) -> bool,
) -> Vec<AgentEnvelope> {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut events = Vec::new();
    loop {
        events.extend(host.poll());
        if done(&events) {
            return events;
        }
        assert!(Instant::now() < deadline, "usage fixture did not settle");
        std::thread::sleep(Duration::from_millis(2));
    }
}
fn observations(events: &[AgentEnvelope]) -> Vec<&octarium_domain::session::usage::UsageSnapshot> {
    events
        .iter()
        .filter_map(|event| match &event.kind {
            AgentEvent::Session(SessionEvent::UsageUpdated(usage)) => Some(usage),
            _ => None,
        })
        .collect()
}

#[test]
fn actual_settings_change_retires_context_until_fresh_usage_without_guessing_identity() {
    let directory = tempfile::tempdir().unwrap();
    let config = crate::protocol::AcpAgentConfig::new("python3").args([
        format!("{}/tests/support/agent.py", env!("CARGO_MANIFEST_DIR")),
        "usage-settings".into(),
    ]);
    let mut host = SessionHost::new(crate::agent::TEST_PRODUCT, config);
    let session = SessionId::new("usage-runtime");
    host.start(AgentLaunchRequest::new(session.clone(), directory.path()))
        .unwrap();
    let startup = until(&mut host, |events| {
        observations(events)
            .iter()
            .any(|usage| usage.context_tokens == Some(42))
    });
    let original = observations(&startup)
        .into_iter()
        .find(|usage| usage.context_tokens == Some(42))
        .unwrap()
        .clone();
    let same = host
        .send(
            &session,
            SessionIntent::SetModel {
                model: ModelIdentity::new(crate::agent::KEY, "model-b"),
            },
        )
        .unwrap();
    let same = until(&mut host, |events| {
        events.iter().any(|event| matches!(&event.kind, AgentEvent::Response(response) if response.id.as_deref() == Some(&same.0)))
    });
    assert!(
        observations(&same).is_empty(),
        "identical effective snapshots preserve occupancy"
    );
    let change = host
        .send(
            &session,
            SessionIntent::SetModel {
                model: ModelIdentity::new(crate::agent::KEY, "model-a"),
            },
        )
        .unwrap();
    let changed = until(&mut host, |events| {
        events.iter().any(|event| matches!(&event.kind, AgentEvent::Response(response) if response.id.as_deref() == Some(&change.0)))
    });
    let retired = observations(&changed);
    assert_eq!(retired.len(), 1);
    assert_eq!(retired[0].context_tokens, None);
    assert_eq!(retired[0].context_window, None);
    assert_eq!(retired[0].counters_available, Some(false));
    assert!(retired[0].provider.is_none() && retired[0].model.is_none());
    assert_eq!(
        retired[0].observation.as_ref().unwrap().source,
        original.observation.as_ref().unwrap().source
    );
    assert!(
        retired[0].observation.as_ref().unwrap().sequence
            > original.observation.as_ref().unwrap().sequence
    );
    host.send(
        &session,
        SessionIntent::Prompt {
            text: "fresh context".into(),
            images: vec![],
            delivery: PromptDelivery::Now,
        },
    )
    .unwrap();
    let fresh = until(&mut host, |events| {
        observations(events)
            .iter()
            .any(|usage| usage.context_tokens == Some(7))
    });
    let fresh = observations(&fresh)
        .into_iter()
        .find(|usage| usage.context_tokens == Some(7))
        .unwrap();
    assert_eq!(fresh.context_window, Some(2000));
    assert!(
        fresh.observation.as_ref().unwrap().sequence
            > retired[0].observation.as_ref().unwrap().sequence
    );
    assert!(fresh.provider.is_none() && fresh.model.is_none());
    host.stop(&session, Duration::from_secs(3));
}
