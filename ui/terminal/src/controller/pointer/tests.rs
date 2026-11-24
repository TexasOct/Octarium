use super::*;

fn id(mount: u64, sequence: u64) -> OperationId {
    OperationId {
        mount,
        generation: 3,
        epoch: 1,
        sequence,
    }
}
fn lease(custody: &Arc<Mutex<Custody>>, mount: u64) -> PointerLease {
    PointerLease {
        custody: custody.clone(),
        generation: 3,
        mount,
    }
}

#[test]
fn claim_diagnostics_distinguish_generation_owner_and_pending_operation() {
    let mut custody = Custody::default();
    assert!(matches!(
        custody.claim(0, 1),
        Err(PointerClaimError::GenerationChanged)
    ));
    custody.begin(3);
    custody.claim(3, 1).unwrap();
    assert!(matches!(
        custody.claim(3, 2),
        Err(PointerClaimError::OwnedByOtherMount)
    ));
    custody.admit(id(1, 1), PointerEffect::Motion).unwrap();
    assert!(matches!(
        custody.claim(3, 2),
        Err(PointerClaimError::PendingOperation)
    ));
    custody.settle(id(1, 1), &Ok(()));
    assert!(matches!(
        custody.claim(3, 2),
        Err(PointerClaimError::OwnedByOtherMount)
    ));
}

#[test]
fn released_remount_is_healthy_and_old_generation_lease_cannot_release_new_owner() {
    let custody = Arc::new(Mutex::new(Custody::default()));
    custody.lock().unwrap().begin(3);
    assert_eq!(
        custody.lock().unwrap().claim(3, 1).unwrap().remote,
        RemotePointer::Released
    );
    drop(lease(&custody, 1));
    assert_eq!(
        custody.lock().unwrap().claim(3, 2).unwrap().remote,
        RemotePointer::Released
    );
    let old = lease(&custody, 2);
    custody.lock().unwrap().begin(4);
    custody.lock().unwrap().claim(4, 3).unwrap();
    let current = PointerLease {
        custody: custody.clone(),
        generation: 4,
        mount: 3,
    };
    assert_eq!(old.view().remote, RemotePointer::Unknown);
    drop(old);
    assert_eq!(current.view().remote, RemotePointer::Released);
    let operation = OperationId {
        generation: 4,
        ..id(3, 1)
    };
    custody
        .lock()
        .unwrap()
        .admit(operation, PointerEffect::Motion)
        .unwrap();
}

#[test]
fn pressed_and_unknown_survive_remount_and_single_button_is_enforced() {
    let custody = Arc::new(Mutex::new(Custody::default()));
    custody.lock().unwrap().begin(3);
    custody.lock().unwrap().claim(3, 1).unwrap();
    let owner = lease(&custody, 1);
    custody
        .lock()
        .unwrap()
        .admit(id(1, 1), PointerEffect::Press(Button::Left))
        .unwrap();
    Settlement {
        custody: custody.clone(),
        id: id(1, 1),
    }
    .finish(&Ok(()));
    assert_eq!(owner.view().remote, RemotePointer::Pressed);
    assert!(
        custody
            .lock()
            .unwrap()
            .admit(id(1, 2), PointerEffect::Press(Button::Right))
            .is_err()
    );
    drop(owner);
    assert_eq!(
        custody.lock().unwrap().claim(3, 2).unwrap().remote,
        RemotePointer::Pressed
    );
    assert!(
        custody
            .lock()
            .unwrap()
            .admit(id(2, 2), PointerEffect::Motion)
            .is_err()
    );
    drop(lease(&custody, 2));
    custody.lock().unwrap().begin(3);
    custody.lock().unwrap().claim(3, 3).unwrap();
    custody
        .lock()
        .unwrap()
        .admit(id(3, 3), PointerEffect::Press(Button::Left))
        .unwrap();
    let (completion, mut result) = super::super::operation::Completion::channel(id(3, 3));
    drop(completion.with_pointer(Settlement {
        custody: custody.clone(),
        id: id(3, 3),
    }));
    assert!(result.try_recv().unwrap().result.is_err());
    assert_eq!(lease(&custody, 3).view().remote, RemotePointer::Unknown);
    assert_eq!(
        custody.lock().unwrap().claim(3, 4).unwrap().remote,
        RemotePointer::Unknown
    );
    assert!(
        custody
            .lock()
            .unwrap()
            .admit(id(4, 4), PointerEffect::Motion)
            .is_err()
    );
}
