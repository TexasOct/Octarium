use std::sync::{
    Mutex,
    atomic::{AtomicUsize, Ordering},
};

use octarium_api::{BackendId, WorkspaceKey};
use octarium_domain::workspace::WorkspaceId;
use octarium_protocol::OutputGrant;
use octarium_test_support::backend::ControlledBackend;
use octarium_transport::TransportError;

use super::*;

#[derive(Default)]
struct Observed {
    frames: Mutex<Vec<Vec<u8>>>,
    cancellations: AtomicUsize,
}
struct Handle {
    observed: Arc<Observed>,
    fail_write: bool,
}
impl Transport for Handle {
    fn send(&mut self, frame: &[u8]) -> Result<(), TransportError> {
        self.observed.frames.lock().unwrap().push(frame.to_vec());
        if self.fail_write {
            return Err(
                std::io::Error::new(std::io::ErrorKind::BrokenPipe, "refusal write").into(),
            );
        }
        Ok(())
    }
    fn receive(&mut self) -> Result<Vec<u8>, TransportError> {
        panic!("admission must use the supplied first frame, never read again");
    }
    fn shutdown(&mut self) -> Result<(), TransportError> {
        self.observed.cancellations.fetch_add(1, Ordering::Relaxed);
        // A secondary cancellation error must not hide a refusal write error.
        Err(TransportError::Closed)
    }
}
fn lane(fail_write: bool) -> (FrameLane, Arc<Observed>) {
    let observed = Arc::new(Observed::default());
    let handle = |fail_write| {
        Box::new(Handle {
            observed: observed.clone(),
            fail_write,
        }) as Box<dyn Transport>
    };
    (
        FrameLane {
            reader: handle(false),
            writer: handle(fail_write),
            cancel: handle(false),
        },
        observed,
    )
}
fn grant(outputs: &OutputRegistry) -> OutputGrant {
    let key = WorkspaceKey {
        backend: BackendId::parse("output-admission-tests").unwrap(),
        workspace: WorkspaceId::new(),
    };
    outputs.register(1);
    let grant = outputs
        .issue(
            1,
            (1, 1),
            key.clone(),
            ControlledBackend::for_workspace(8, key).handle(),
            7,
            0,
        )
        .unwrap();
    OutputGrant(grant.grant)
}
fn bind(grant: &OutputGrant, credential: &[u8]) -> Vec<u8> {
    OutputMessage::Bind {
        grant: grant.clone(),
        credential: credential.to_vec(),
    }
    .encode()
    .unwrap()
}
fn refused(outputs: &OutputRegistry, frame: &[u8], expected: OutputErrorCode) {
    let (mut lane, observed) = lane(false);
    assert!(
        accept(&mut lane, frame, "owner-token", outputs)
            .unwrap()
            .is_none()
    );
    let frames = observed.frames.lock().unwrap();
    assert_eq!(frames.len(), 1);
    assert!(matches!(
        OutputMessage::decode(&frames[0]).unwrap(),
        OutputMessage::Error(code) if code == expected
    ));
    assert_eq!(observed.cancellations.load(Ordering::Relaxed), 1);
}

#[test]
fn malformed_or_non_bind_messages_are_refused_without_consuming_a_grant() {
    let outputs = OutputRegistry::default();
    let grant = grant(&outputs);
    let valid = bind(&grant, b"owner-token");
    refused(&outputs, &[0], OutputErrorCode::InvalidMessage);
    refused(
        &outputs,
        &valid[..valid.len() - 1],
        OutputErrorCode::InvalidMessage,
    );
    refused(
        &outputs,
        &OutputMessage::Consumed {
            generation: 1,
            next: 0,
        }
        .encode()
        .unwrap(),
        OutputErrorCode::InvalidMessage,
    );
    let (mut lane, observed) = lane(false);
    assert!(
        accept(&mut lane, &valid, "owner-token", &outputs)
            .unwrap()
            .is_some()
    );
    assert!(observed.frames.lock().unwrap().is_empty());
    assert_eq!(observed.cancellations.load(Ordering::Relaxed), 0);
}

#[test]
fn credentials_are_checked_before_one_shot_redemption() {
    let outputs = OutputRegistry::default();
    let grant = grant(&outputs);
    for credential in [b"wrong-token".as_slice(), &[0xff]] {
        refused(
            &outputs,
            &bind(&grant, credential),
            OutputErrorCode::Unauthorized,
        );
    }
    let valid = bind(&grant, b"owner-token");
    let (mut lane, observed) = lane(false);
    let lease = accept(&mut lane, &valid, "owner-token", &outputs)
        .unwrap()
        .unwrap();
    assert!(!lease.revoked());
    assert_eq!(lease.terminal, 7);
    assert!(observed.frames.lock().unwrap().is_empty());
    assert_eq!(observed.cancellations.load(Ordering::Relaxed), 0);
    refused(&outputs, &valid, OutputErrorCode::Unauthorized);
    outputs.release_origin(1);
    assert!(lease.revoked());
}

#[test]
fn authority_refusals_are_preserved() {
    let outputs = OutputRegistry::default();
    refused(
        &outputs,
        &bind(&OutputGrant([0; 32]), b"owner-token"),
        OutputErrorCode::Unauthorized,
    );
    let grant = grant(&outputs);
    outputs.shutdown();
    refused(
        &outputs,
        &bind(&grant, b"owner-token"),
        OutputErrorCode::Stopping,
    );
}

#[test]
fn failed_refusal_write_still_cancels_and_keeps_the_original_error() {
    let outputs = OutputRegistry::default();
    let (mut lane, observed) = lane(true);
    let error = accept(&mut lane, &[0], "owner-token", &outputs)
        .err()
        .unwrap();
    assert!(matches!(
        error.downcast_ref::<TransportError>(),
        Some(TransportError::Io(error)) if error.kind() == std::io::ErrorKind::BrokenPipe
    ));
    assert_eq!(observed.frames.lock().unwrap().len(), 1);
    assert_eq!(observed.cancellations.load(Ordering::Relaxed), 1);
}
