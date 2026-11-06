use std::time::{Duration, Instant};

use crate::{
    EventSpec, IdentityKind, Level, LogContext, advisory::Advisories, identity::Identities,
};

static WARN: EventSpec = EventSpec::new(
    "octarium::runtime",
    Level::Warn,
    "runtime.input.invalid",
    "Invalid input ignored",
    &[],
)
.with_advisory_limit();

#[test]
fn windows_use_clock_and_overflow_stays_bounded() {
    let mut limiter = Advisories::default();
    let now = Instant::now();
    let context = LogContext::new();
    assert!(limiter.admit(&WARN, &context, now));
    assert!(!limiter.admit(&WARN, &context, now + Duration::from_secs(1)));
    assert!(
        limiter
            .drain(now + Duration::from_secs(9), false)
            .is_empty()
    );
    let summaries = limiter.drain(now + Duration::from_secs(10), false);
    assert_eq!(summaries.len(), 1);
    assert_eq!(summaries[0].suppressed, 1);
    assert!(limiter.admit(&WARN, &context, now + Duration::from_secs(11)));
    let ids = Identities::new([7; 32]);
    for index in 0..256 {
        let reference = ids
            .reference(IdentityKind::Session, None, &index.to_string())
            .unwrap();
        limiter.admit(
            &WARN,
            &LogContext::new().with_reference(IdentityKind::Session, reference),
            now,
        );
    }
    assert_eq!(limiter.overflow, 1);
}
