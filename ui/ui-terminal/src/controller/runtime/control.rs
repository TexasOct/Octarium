//! Bounded input queue into the daemon PTY.
//!
//! Only the control worker performs blocking control RPCs. User input, resize
//! and formatted replies share one bounded FIFO, and a saturated queue rejects
//! input instead of blocking the caller.

use super::*;

pub(super) enum Input {
    Write(Vec<u8>, Option<Completion>),
    Resize(TerminalSize, Option<Completion>),
    Replies(Vec<u8>),
    Barrier,
}

fn fail_input(input: Input, message: &str) {
    if let Input::Write(_, Some(completion)) | Input::Resize(_, Some(completion)) = input {
        completion.finish(Err(message.into()));
    }
}

/// Only this worker performs blocking control RPCs. Parser and parsed credit
/// remain live even while a child cannot accept input. Admission order is the
/// one bounded FIFO shared by user input, resize and formatted replies.
pub(super) fn control_worker(
    remote: Box<dyn Pty>,
    receive: mpsc::Receiver<Input>,
    state: Arc<State>,
    term: Arc<Mutex<Term<TerminalEvents>>>,
    detached: Arc<AtomicBool>,
    wake: wait::Wake,
) {
    loop {
        if detached.load(Ordering::Acquire) {
            break;
        }
        if state.closing.load(Ordering::Acquire) {
            let receipt = remote.close();
            if let Err(error) = &receipt {
                *state.error.lock_or_recover() = Some(error.clone());
            }
            *state.close_receipt.lock_or_recover() = Some(receipt);
            state.dirty.store(true, Ordering::Release);
            let _ = wake.notify();
            break;
        }
        let input = match receive.recv_timeout(TURN) {
            Ok(input) => input,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        if let Some(error) = state.control_error.lock_or_recover().clone() {
            fail_input(input, &error);
            continue;
        }
        let result = match input {
            Input::Write(bytes, completion) => {
                let result = remote.write(&bytes);
                if let Some(completion) = completion {
                    completion.finish(result.clone());
                }
                result
            }
            Input::Resize(size, completion) => {
                let result = remote.resize(size);
                if result.is_ok() {
                    *state.size.lock_or_recover() = size;
                    term.lock_or_recover().resize(size);
                    state.dirty.store(true, Ordering::Release);
                }
                if let Some(completion) = completion {
                    completion.finish(result.clone());
                }
                result
            }
            Input::Replies(bytes) => bytes
                .chunks(WRITE_LIMIT)
                .try_for_each(|bytes| remote.write(bytes)),
            Input::Barrier => {
                state.replies_drained.store(true, Ordering::Release);
                Ok(())
            }
        };
        let _ = wake.notify();
        if let Err(error) = result {
            *state.control_error.lock_or_recover() = Some(error);
            let _ = wake.notify();
        }
    }
    while let Ok(input) = receive.try_recv() {
        fail_input(
            input,
            "Terminal control worker stopped; input was not replayed",
        );
    }
}

#[derive(Clone)]
pub(super) struct InputSender {
    pub(super) queue: SyncSender<Input>,
    pub(super) wake: wait::Wake,
}

impl InputSender {
    pub(super) fn try_send(&self, input: Input) -> Result<(), String> {
        self.queue.try_send(input).map_err(|error| {
            let (input, message) = match error {
                TrySendError::Full(input) => (input, "Terminal input queue is full"),
                TrySendError::Disconnected(input) => (input, "Terminal input queue is closed"),
            };
            fail_input(input, message);
            message.to_owned()
        })?;
        self.wake.notify()
    }
}
