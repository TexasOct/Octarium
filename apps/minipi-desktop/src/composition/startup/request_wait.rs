//! Background-only bounded admission and observation of original receipts.
use std::time::{Duration, Instant};

use minipi_api::{BackendError, ErrorCode, RequestHandle, RequestPoll};

pub(super) fn admit<T>(
    mut submit: impl FnMut() -> Result<T, BackendError>,
    deadline: Instant,
    timeout: &str,
) -> Result<T, String> {
    loop {
        if Instant::now() >= deadline {
            return Err(timeout.into());
        }
        match submit() {
            Err(error) if error.code == ErrorCode::Busy => {
                std::thread::sleep(Duration::from_millis(2));
            }
            result => return result.map_err(|error| error.to_string()),
        }
    }
}

pub(super) fn wait<T: Clone>(
    request: RequestHandle<T>,
    deadline: Instant,
    timeout: &str,
) -> Result<T, String> {
    observe(|| request.try_poll(), deadline, timeout)
}

fn observe<T>(
    mut poll: impl FnMut() -> Result<RequestPoll<T>, BackendError>,
    deadline: Instant,
    timeout: &str,
) -> Result<T, String> {
    loop {
        match poll() {
            Ok(RequestPoll::Ready(result)) => return result.map_err(|error| error.to_string()),
            Err(error) if error.code != ErrorCode::Busy => return Err(error.to_string()),
            _ if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(2)),
            _ => return Err(timeout.into()),
        }
    }
}

#[cfg(test)]
#[path = "request_wait/tests.rs"]
mod tests;
