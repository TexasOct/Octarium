use super::{context_usage::compact_tokens, thinking_choice_available};

#[test]
fn opaque_thinking_requires_current_session_advertisement() {
    use octarium_api::{
        commands::ThinkingChoice,
        snapshots::{SessionSettingsAvailability, SettingsSnapshot},
    };
    let choice = ThinkingChoice("balanced".into());
    let mut settings = SettingsSnapshot {
        levels: vec![choice.clone()],
        ..Default::default()
    };
    assert!(!thinking_choice_available(&settings, &choice));
    settings.session_settings = Some(SessionSettingsAvailability::new(1, true, true));
    assert!(!thinking_choice_available(&settings, &choice));
    // Merely retaining advertised names without the confirmed lease is not authority.
    settings.levels.clear();
    assert!(!thinking_choice_available(&settings, &choice));
}

#[test]
fn token_counts_use_compact_units() {
    assert_eq!(compact_tokens(0), "0");
    assert_eq!(compact_tokens(999), "999");
    assert_eq!(compact_tokens(1_000), "1k");
    assert_eq!(compact_tokens(81_635), "81.6k");
    assert_eq!(compact_tokens(100_000), "100k");
    assert_eq!(compact_tokens(801_254), "801k");
    assert_eq!(compact_tokens(922_000), "922k");
    assert_eq!(compact_tokens(999_499), "999k");
    assert_eq!(compact_tokens(999_500), "1m");
    assert_eq!(compact_tokens(999_999), "1m");
    assert_eq!(compact_tokens(1_000_000), "1m");
    assert_eq!(compact_tokens(1_200_000), "1.2m");
    assert_eq!(compact_tokens(1_000_000_000), "1000m");
    assert_eq!(compact_tokens(u64::MAX), "18446744073710m");
}
