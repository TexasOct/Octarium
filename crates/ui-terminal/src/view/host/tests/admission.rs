use super::*;

#[test]
fn saturated_input_reserves_release_capacity_without_bypassing_source_or_failure_fences() {
    // Deliberately no consumer: deterministic admission-only saturation.
    let (sender, receiver) = mpsc::sync_channel(COMMAND_QUEUE);
    let host = Host {
        sender,
        output: Arc::new(Mutex::new(Output::default())),
        meta: Arc::new(Mutex::new(Meta {
            custody_ready: true,
            source: (41, 7),
            ..Meta::default()
        })),
        stopped: Arc::new(AtomicBool::new(false)),
        mailbox: Mailbox::new(41),
        controller: TerminalController::start().unwrap(),
        display_active: Arc::new(AtomicBool::new(true)),
        refresh_display: Arc::new(AtomicBool::new(false)),
        mount: 41,
        generation: Cell::new(7),
        sequence: Cell::new(0),
    };
    let event = |sequence, command| Event {
        mount: 41,
        generation: 7,
        sequence,
        stroke_revision: 0,
        command,
    };
    for sequence in 1..COMMAND_QUEUE as u64 {
        host.submit(event(sequence, Command::Text("queued".into())))
            .unwrap();
    }
    assert_eq!(
        host.submit(event(64, Command::Text("refused, never replayed".into()))),
        Err("Terminal input queue is full. Input was not sent.".into())
    );
    let release = event(
        65,
        Command::Mouse {
            column: 0,
            row: 0,
            kind: protocol::MouseKind::Release,
            button: Some(Button::Left),
            shift: false,
            alt: false,
            control: false,
        },
    );
    let mut wrong_mount = release.clone();
    wrong_mount.mount += 1;
    assert!(host.submit(wrong_mount).is_err());
    let mut stale_generation = release.clone();
    stale_generation.generation -= 1;
    assert!(host.submit(stale_generation).is_ok());
    let mut old_stroke = release.clone();
    old_stroke.stroke_revision = 1;
    assert!(host.submit(old_stroke).is_err());
    assert_eq!(host.meta.lock_or_recover().queued, 63);
    host.submit(release.clone()).unwrap();
    host.submit(release.clone()).unwrap(); // Duplicate cannot consume a slot.
    assert_eq!(host.meta.lock_or_recover().queued, COMMAND_QUEUE);
    assert!(host.output.lock_or_recover().failure.is_none());

    // A second distinct release cannot expand the bound or escape failure
    // reconciliation merely because it is a release.
    let mut extra_release = release;
    extra_release.sequence += 1;
    assert!(host.submit(extra_release).is_err());
    let meta = host.meta.lock_or_recover();
    assert_eq!(meta.queued, COMMAND_QUEUE);
    assert_eq!(meta.next_epoch, COMMAND_QUEUE as u64);
    assert_eq!(meta.cancel_through, meta.next_epoch);
    assert!(meta.paused.is_some());
    assert!(!meta.stroke.as_ref().unwrap().input_ready);
    drop(meta);
    assert_eq!(
        host.output
            .lock_or_recover()
            .failure
            .as_ref()
            .unwrap()
            .message,
        "Pointer release was not admitted; local stroke reset required"
    );
    let queued: Vec<_> = receiver.try_iter().collect();
    assert_eq!(queued.len(), COMMAND_QUEUE);
    assert_eq!(queued.last().unwrap().event.sequence, 65);
    assert_eq!(queued.last().unwrap().epoch, COMMAND_QUEUE as u64);
    assert!(
        queued[..63]
            .iter()
            .all(|admitted| admitted.event.command == Command::Text("queued".into()))
    );
}
