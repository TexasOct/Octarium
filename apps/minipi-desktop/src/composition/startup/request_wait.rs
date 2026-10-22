//! Background-only bounded admission and observation of original receipts.
use minipi_api::{BackendError, ErrorCode, RequestHandle, RequestPoll};
use std::time::{Duration, Instant};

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
mod tests {
    use super::*;

    fn busy() -> BackendError {
        BackendError::new(ErrorCode::Busy, "held observation")
    }

    #[test]
    fn busy_admission_and_observation_keep_one_original_request() {
        let (queue, receiver) = minipi_api::requests::RequestQueue::<(), u32>::bounded(
            minipi_api::ServiceId {
                backend: minipi_api::BackendId::parse("background-wait").unwrap(),
                epoch: 1,
            },
            std::num::NonZeroUsize::new(1).unwrap(),
        );
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut attempts = 0;
        let request = admit(
            || {
                attempts += 1;
                if attempts == 1 {
                    Err(busy())
                } else {
                    queue.submit(())
                }
            },
            deadline,
            "admission expired",
        )
        .unwrap();
        let admitted = receiver.try_recv().unwrap();
        assert_eq!(request.id(), admitted.completion.id());
        assert!(admitted.completion.begin_execution().unwrap());
        admitted.completion.complete(Ok(41)).unwrap();
        let mut polls = 0;
        assert_eq!(
            observe(
                || {
                    polls += 1;
                    if polls == 1 {
                        Err(busy())
                    } else {
                        request.try_poll()
                    }
                },
                deadline,
                "observation expired"
            ),
            Ok(41)
        );
        assert_eq!((attempts, polls), (2, 2));
        assert!(matches!(
            receiver.try_recv(),
            Err(std::sync::mpsc::TryRecvError::Empty)
        ));
    }

    #[test]
    fn expired_admission_never_submits_and_busy_observation_keeps_original_deadline() {
        let deadline = Instant::now() - Duration::from_millis(1);
        let mut submitted = false;
        assert_eq!(
            admit(
                || {
                    submitted = true;
                    Ok(())
                },
                deadline,
                "expired"
            ),
            Err("expired".into())
        );
        assert!(!submitted);
        assert_eq!(
            observe::<()>(|| Err(busy()), deadline, "expired"),
            Err("expired".into())
        );
    }

    #[test]
    fn repeated_busy_cannot_renew_a_live_deadline() {
        let deadline = Instant::now() + Duration::from_millis(10);
        let mut polls = 0;
        let result = observe(
            || {
                polls += 1;
                // A regression which renews the deadline eventually returns this
                // sentinel instead of hanging the suite indefinitely.
                if polls == 30 {
                    Ok(RequestPoll::Ready(Ok(())))
                } else {
                    Err(busy())
                }
            },
            deadline,
            "original deadline expired",
        );
        assert_eq!(result, Err("original deadline expired".into()));
        assert!(Instant::now() >= deadline);
    }

    #[test]
    fn terminal_busy_outcome_and_other_errors_are_not_retried() {
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut polls = 0;
        let result = observe::<()>(
            || {
                polls += 1;
                Ok(RequestPoll::Ready(Err(busy())))
            },
            deadline,
            "expired",
        );
        assert!(result.unwrap_err().contains("held observation"));
        assert_eq!(polls, 1);
        assert!(
            admit::<()>(
                || Err(BackendError::new(ErrorCode::Closed, "closed")),
                deadline,
                "expired"
            )
            .unwrap_err()
            .contains("closed")
        );
    }
}
