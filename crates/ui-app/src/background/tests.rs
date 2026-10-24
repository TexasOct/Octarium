use super::session_frame_channel;
#[test]
fn channel_tokens_collapse_even_without_a_waiting_view() {
    let (wake, receiver) = session_frame_channel();
    for _ in 0..128 {
        wake.send();
    }
    assert_eq!(receiver.receiver.try_recv(), Ok(()));
    assert_eq!(
        receiver.receiver.try_recv(),
        Err(std::sync::mpsc::TryRecvError::Empty)
    );
}
