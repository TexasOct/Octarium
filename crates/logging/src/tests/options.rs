use std::{collections::HashMap, ffi::OsString, time::Duration};

use crate::{
    DiagnosticOptions, DiagnosticScope, Level, LoggingOptions, Profile, Retention, options::Filter,
};

#[test]
fn profile_is_explicit_and_invalid_environment_is_not_echoed() {
    let env: HashMap<_, _> = [
        ("OCTARIUM_LOG_PROFILE", "development"),
        ("OCTARIUM_LOG", "SECRET=[raw]"),
        ("OCTARIUM_LOG_DIR", "relative/SECRET"),
        ("OCTARIUM_LOG_STDERR", "SECRET"),
    ]
    .into_iter()
    .collect();
    let options = LoggingOptions::from_lookup(|key| env.get(key).map(OsString::from));
    assert_eq!(options.profile, Profile::Development);
    assert_eq!(options.invalid_options, 3);
    assert_eq!(options.effective_filter_text(), "warn,octarium=debug");
    assert!(options.directory.is_none());
}

#[test]
fn filters_are_bounded_target_levels_not_field_or_regex_expressions() {
    let filter =
        Filter::parse("off,octarium=info,octarium::runtime=debug,octarium::runtime::wire=off")
            .unwrap();
    assert!(filter.enabled("octarium::runtime", Level::Debug));
    assert!(!filter.enabled("octarium::runtime::wire", Level::Error));
    assert!(!filter.enabled("third_party", Level::Error));
    for value in [
        "",
        "info,[span{key=value}]=trace",
        "octarium=verbose",
        "a==info",
        "octarium=trace",
    ] {
        assert!(Filter::parse(value).is_err());
    }
    assert!(Filter::parse(&"a".repeat(2049)).is_err());
}

#[test]
fn environment_trace_is_timed_and_scope_values_are_finite() {
    let env: HashMap<_, _> = [
        ("OCTARIUM_LOG_DIAGNOSTIC", "wire"),
        ("OCTARIUM_LOG_DIAGNOSTIC_LEVEL", "trace"),
        ("OCTARIUM_LOG_DIAGNOSTIC_SECONDS", "120"),
    ]
    .into_iter()
    .collect();
    let options = LoggingOptions::from_lookup(|key| env.get(key).map(OsString::from));
    let diagnostic = options.diagnostic.unwrap();
    assert_eq!(diagnostic.level, Level::Trace);
    assert_eq!(diagnostic.duration, Duration::from_secs(120));
    assert_eq!(options.invalid_options, 0);
}

#[test]
fn serde_enum_parsing_keeps_existing_json_and_environment_spellings() {
    let scopes = [
        ("startup", DiagnosticScope::Startup, "startup"),
        ("sessions", DiagnosticScope::Sessions, "sessions"),
        ("wire", DiagnosticScope::Wire, "wire"),
        ("workspace", DiagnosticScope::Workspace, "workspace"),
        (
            "files_terminal",
            DiagnosticScope::FilesAndTerminal,
            "files_and_terminal",
        ),
        (
            "ui_performance",
            DiagnosticScope::UiPerformance,
            "ui_performance",
        ),
    ];
    for (input, scope, json) in scopes {
        let options = LoggingOptions::from_lookup(|key| {
            (key == "OCTARIUM_LOG_DIAGNOSTIC").then(|| OsString::from(input))
        });
        assert_eq!(options.diagnostic.unwrap().scopes, vec![scope]);
        assert_eq!(serde_json::to_value(scope).unwrap(), json);
    }
    for (input, level) in [
        ("error", Level::Error),
        ("warn", Level::Warn),
        ("info", Level::Info),
        ("debug", Level::Debug),
        ("trace", Level::Trace),
    ] {
        assert_eq!(Level::parse(input), Some(Some(level)));
        assert_eq!(
            serde_json::to_value(level).unwrap(),
            input.to_ascii_uppercase()
        );
    }
    assert_eq!(Level::parse("off"), Some(None));
    assert_eq!(Level::parse("INFO"), None);
    for invalid in ["SECRET", "files_and_terminal", "wire\ntrace"] {
        let options = LoggingOptions::from_lookup(|key| {
            (key == "OCTARIUM_LOG_DIAGNOSTIC").then(|| OsString::from(invalid))
        });
        assert!(options.diagnostic.is_none());
        assert_eq!(options.invalid_options, 1);
    }
}

#[test]
fn diagnostic_and_retention_bounds_cannot_be_bypassed_by_builders() {
    assert!(DiagnosticOptions::new(&[]).is_err());
    let diagnostic = DiagnosticOptions::new(&[DiagnosticScope::Wire]).unwrap();
    assert!(diagnostic.clone().with_duration(Duration::ZERO).is_err());
    assert!(
        diagnostic
            .clone()
            .with_duration(Duration::from_secs(3601))
            .is_err()
    );
    assert!(diagnostic.with_level(Level::Info).is_err());
    assert!(Retention::new(1, 1, 1, Duration::ZERO).is_err());
    assert!(Retention::new(u64::MAX, u64::MAX, u64::MAX, Duration::ZERO).is_err());
}
