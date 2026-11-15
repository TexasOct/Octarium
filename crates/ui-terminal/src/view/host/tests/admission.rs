use super::*;

#[test]
fn queued_wheel_burst_coalesces_without_overtaking_text_or_changing_route() {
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
    let wheel = |sequence, shift| Event {
        mount: 41,
        generation: 7,
        sequence,
        stroke_revision: 0,
        command: Command::Wheel {
            column: 2,
            row: 3,
            dx: 0.0,
            dy: 0.25,
            shift,
            alt: false,
            control: false,
        },
    };
    for sequence in 1..=256 {
        host.submit(wheel(sequence, false))
            .expect("wheel burst stays bounded");
    }
    assert_eq!(host.meta.lock_or_recover().queued, 4);
    host.submit(Event {
        command: Command::Text("barrier".into()),
        ..wheel(257, false)
    })
    .unwrap();
    host.submit(wheel(258, false)).unwrap();
    host.submit(wheel(259, true)).unwrap();
    assert_eq!(host.meta.lock_or_recover().queued, 7);
    host.output.lock_or_recover().mode = TermMode::ALT_SCREEN.bits();
    host.submit(wheel(260, true)).unwrap();
    assert_eq!(
        host.meta.lock_or_recover().queued,
        8,
        "mode change fences merging"
    );
    let queued: Vec<_> = receiver
        .try_iter()
        .map(|a| a.event.lock_or_recover().clone())
        .collect();
    assert_eq!(queued.len(), 8);
    let total: f64 = queued[..4]
        .iter()
        .map(|e| match e.command {
            Command::Wheel { dy, .. } => dy,
            _ => panic!("wheel tail changed kind"),
        })
        .sum();
    assert_eq!(total, 64.0, "fractional deltas are not lost");
    assert_eq!(queued[4].command, Command::Text("barrier".into()));
    assert!(matches!(
        queued[6].command,
        Command::Wheel { shift: true, .. }
    ));
}

#[test]
fn wheel_merge_preserves_direction_route_source_and_per_turn_bound() {
    let base = Event {
        mount: 41,
        generation: 7,
        sequence: 1,
        stroke_revision: 0,
        command: Command::Wheel {
            column: 2,
            row: 3,
            dx: 0.25,
            dy: 0.25,
            shift: false,
            alt: false,
            control: false,
        },
    };
    let mut alternatives = Vec::new();
    for field in 0..3 {
        let mut next = base.clone();
        match field {
            0 => next.mount += 1,
            1 => next.generation += 1,
            _ => next.stroke_revision += 1,
        }
        alternatives.push(next);
    }
    for field in 0..9 {
        let mut next = base.clone();
        let Command::Wheel {
            column,
            row,
            dx,
            dy,
            shift,
            alt,
            control,
        } = &mut next.command
        else {
            unreachable!()
        };
        match field {
            0 => *column += 1,
            1 => *row += 1,
            2 => *dx = -0.25,
            3 => *dy = -0.25,
            4 => *shift = true,
            5 => *alt = true,
            6 => *control = true,
            7 => *dx = 20.0,
            _ => *dy = 20.0,
        }
        alternatives.push(next);
    }
    for next in alternatives {
        let mut tail = base.clone();
        assert!(!merge_wheel(&mut tail, &next), "must not merge {next:?}");
        assert_eq!(tail, base, "refusal leaves original input unchanged");
    }
}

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
    assert_eq!(queued.last().unwrap().event.lock_or_recover().sequence, 65);
    assert_eq!(queued.last().unwrap().epoch, COMMAND_QUEUE as u64);
    assert!(
        queued[..63]
            .iter()
            .all(|admitted| admitted.event.lock_or_recover().command
                == Command::Text("queued".into()))
    );
}
