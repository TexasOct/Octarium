use super::*;

#[test]
fn parser_replies_do_not_consume_foreground_input_capacity() {
    let size = TerminalSize::default();
    let (queue, receive) = mpsc::sync_channel(8);
    let (wake, _readiness) = wait::channel().unwrap();
    let input = InputSender { queue, wake };
    let replies = Arc::new(Mutex::new(Vec::new()));
    let state = Arc::new(State {
        logger: None,
        log_context: Default::default(),
        #[cfg(feature = "legacy-test-support")]
        io_failure_logged: AtomicBool::new(false),
        cleanup_logged: AtomicBool::new(false),
        dirty: AtomicBool::new(false),
        closing: AtomicBool::new(false),
        title: Mutex::new(String::new()),
        error: Mutex::new(None),
        exited: AtomicBool::new(false),
        exit_code: Mutex::new(None),
        size: Mutex::new(size),
        colors: Mutex::new([Rgb { r: 0, g: 0, b: 0 }; 2]),
    });
    let mut term = Term::new(
        Config::default(),
        &size,
        TerminalEvents {
            state: state.clone(),
            replies: ReplySink::Buffered(replies.clone()),
        },
    );
    let mut parser: Processor = Processor::new();
    // A single output read can contain many DSR queries, with no keyboard input.
    parser.advance(&mut term, b"\x1b[6n".repeat(32).as_slice());
    assert_eq!(*state.error.lock().unwrap(), None);
    assert_eq!(*replies.lock().unwrap(), b"\x1b[1;1R".repeat(32));
    assert!(matches!(receive.try_recv(), Err(mpsc::TryRecvError::Empty)));
    input.try_send(Input::Write(b"keyboard".to_vec())).unwrap();
    assert!(matches!(receive.try_recv(), Ok(Input::Write(bytes)) if bytes == b"keyboard"));
}

#[test]
fn disconnected_input_is_not_reported_as_a_full_queue() {
    let (queue, receive) = mpsc::sync_channel(8);
    let (wake, _readiness) = wait::channel().unwrap();
    drop(receive);
    let input = InputSender { queue, wake };
    assert_eq!(
        input.try_send(Input::Write(vec![1])),
        Err("Terminal input queue is closed".into())
    );
}
