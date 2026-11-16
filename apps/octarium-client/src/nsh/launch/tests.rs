use std::{ffi::OsString, path::PathBuf};

use super::{Launch, ScrollMemoryOptions, help, parse};

fn plan(arguments: &[&str], enabled: bool) -> Result<Launch, String> {
    parse(arguments.iter().map(OsString::from), enabled)
}

#[test]
fn normal_startup_and_attach_only_socket_plans() {
    for enabled in [false, true] {
        assert_eq!(plan(&[], enabled), Ok(Launch::Normal { socket: None }));
        assert_eq!(
            plan(&["--socket", "relative socket.sock"], enabled),
            Ok(Launch::Normal {
                socket: Some(PathBuf::from("relative socket.sock")),
            })
        );
        // A socket path is an opaque OS argument, even if it resembles a flag.
        assert_eq!(
            plan(&["--socket", "--help"], enabled),
            Ok(Launch::Normal {
                socket: Some(PathBuf::from("--help")),
            })
        );
        assert_eq!(
            plan(&["--socket"], enabled).unwrap_err(),
            "--socket requires a path"
        );
    }
}

#[cfg(unix)]
#[test]
fn socket_preserves_non_utf8_path() {
    use std::os::unix::ffi::OsStringExt;
    let path = OsString::from_vec(b"/tmp/socket-\xff".to_vec());
    assert_eq!(
        parse([OsString::from("--socket"), path.clone()], true),
        Ok(Launch::Normal {
            socket: Some(PathBuf::from(path)),
        })
    );
}

#[test]
fn daemon_registration_plans_never_fall_back_to_managed_startup() {
    assert!(matches!(
        plan(&["daemons", "list"], false),
        Ok(Launch::Daemons(_))
    ));
    assert_eq!(
        plan(&["--daemon", "local"], false),
        Ok(Launch::Registered(
            crate::daemon_profiles::ProfileId::parse("local").unwrap()
        ))
    );
    for arguments in [
        vec!["--daemon"],
        vec!["--daemon", "../bad"],
        vec!["--daemon", "a", "--socket", "/tmp/a.sock"],
        vec!["--scroll-memory", "--daemon", "a"],
        vec!["--daemon", "a", "--daemon", "b"],
        vec!["daemons", "check"],
    ] {
        assert!(plan(&arguments, true).is_err());
    }
}

#[test]
fn diagnostic_defaults_and_inclusive_bounds() {
    assert_eq!(
        plan(&["--scroll-memory"], true),
        Ok(Launch::ScrollMemory(ScrollMemoryOptions {
            messages: 1000,
            cycles: 30,
        }))
    );
    for (messages, cycles) in [(1, 1), (5000, 30)] {
        assert_eq!(
            plan(
                &[
                    "--messages",
                    &messages.to_string(),
                    "--scroll-memory",
                    "--cycles",
                    &cycles.to_string(),
                ],
                true,
            ),
            Ok(Launch::ScrollMemory(ScrollMemoryOptions {
                messages,
                cycles,
            }))
        );
    }
}

#[test]
fn feature_disabled_rejects_diagnostic_instead_of_normal_startup() {
    for arguments in [
        vec!["--scroll-memory"],
        vec!["--scroll-memory", "--messages", "1"],
        vec!["--socket", "unused.sock", "--scroll-memory"],
    ] {
        assert_eq!(
            plan(&arguments, false).unwrap_err(),
            "--scroll-memory requires a build with --features scroll-memory"
        );
    }
    assert_eq!(
        plan(&["--scroll-memory"], cfg!(feature = "scroll-memory")).is_ok(),
        cfg!(feature = "scroll-memory")
    );
}

#[test]
fn diagnostic_socket_conflict_is_order_independent() {
    for arguments in [
        vec!["--scroll-memory", "--socket", "unused.sock"],
        vec!["--socket", "unused.sock", "--scroll-memory"],
    ] {
        assert_eq!(
            plan(&arguments, true).unwrap_err(),
            "--scroll-memory cannot be combined with --socket"
        );
    }
}

#[test]
fn diagnostic_counts_require_explicit_mode() {
    for enabled in [false, true] {
        for arguments in [
            vec!["--messages", "1"],
            vec!["--cycles", "1"],
            vec!["--socket", "unused.sock", "--messages", "1"],
        ] {
            assert_eq!(
                plan(&arguments, enabled).unwrap_err(),
                "--messages and --cycles require --scroll-memory"
            );
        }
    }
}

#[test]
fn duplicates_unknown_flags_and_positional_arguments_are_rejected() {
    for (arguments, flag) in [
        (
            vec!["--scroll-memory", "--scroll-memory"],
            "--scroll-memory",
        ),
        (vec!["--socket", "a", "--socket", "b"], "--socket"),
        (
            vec!["--scroll-memory", "--messages", "1", "--messages", "2"],
            "--messages",
        ),
        (
            vec!["--scroll-memory", "--cycles", "1", "--cycles", "2"],
            "--cycles",
        ),
    ] {
        assert_eq!(
            plan(&arguments, true).unwrap_err(),
            format!("Duplicate argument: {flag}")
        );
    }
    for argument in ["--unknown", "--messages=1", "--cycles=1", "1"] {
        assert!(
            plan(&["--scroll-memory", argument], true)
                .unwrap_err()
                .starts_with("Unknown argument:")
        );
    }
}

#[test]
fn counts_reject_missing_zero_oversized_overflow_and_malformed_values() {
    for (flag, maximum) in [("--messages", 5000), ("--cycles", 30)] {
        let expected = format!("{flag} requires an integer in 1..={maximum}");
        assert_eq!(
            plan(&["--scroll-memory", flag], true).unwrap_err(),
            expected
        );
        for value in [
            "0",
            &((maximum + 1).to_string()),
            "999999999999999999999999999999999999999999",
            "-1",
            "+1",
            "1.0",
            " 1",
            "",
            "--help",
        ] {
            assert_eq!(
                plan(&["--scroll-memory", flag, value], true).unwrap_err(),
                expected,
                "{flag} {value:?}"
            );
        }
    }
}

#[test]
fn help_is_safe_in_default_and_diagnostic_builds() {
    for enabled in [false, true] {
        for arguments in [
            vec!["--help"],
            vec!["-h"],
            vec!["--help", "--scroll-memory"],
        ] {
            assert_eq!(plan(&arguments, enabled), Ok(Launch::Help));
        }
        assert!(help(enabled).contains("--socket PATH"));
        assert!(help(enabled).contains("--scroll-memory"));
    }
    assert!(help(false).contains("--features scroll-memory"));
    assert!(help(true).contains("messages default: 1000; cycles default: 30"));
}

#[test]
fn gpui_diagnostic_dispatch_precedes_profile_and_native_components() {
    let source = include_str!("../gpui.rs");
    let run = source.split("pub(super) fn run() ->").nth(1).unwrap();
    assert!(run.contains(r#"cfg!(feature = "scroll-memory")"#));
    let parse = run.find("super::launch::parse(").unwrap();
    let diagnostic = run
        .find("return super::scroll_memory::run(options, super::scroll_memory::Host::Gpui)")
        .unwrap();
    let profile = run
        .find("crate::managed_profile_from_environment()")
        .unwrap();
    let components = run.find("components: components()").unwrap();
    assert!(parse < diagnostic && diagnostic < profile && profile < components);
    assert!(run.find("Launch::Help").unwrap() < profile);
    assert!(run.find("Err(error)").unwrap() < profile);
}

#[test]
fn diagnostic_dispatch_precedes_production_profile_and_native_registration() {
    // Source wiring guard, without touching the environment or the global PROFILE.
    let source = include_str!("../../nsh.rs");
    let run = source.split("pub fn run() ->").nth(1).unwrap();
    let parse = run.find("launch::parse(").unwrap();
    let diagnostic = run
        .find("return scroll_memory::run(options, scroll_memory::Host::AppKit)")
        .unwrap();
    let profile = run
        .find("crate::managed_profile_from_environment()")
        .unwrap();
    let publish_profile = run.find("PROFILE.set(profile)").unwrap();
    let native = run
        .find("platform::set_components(register_components)")
        .unwrap();
    assert!(parse < diagnostic && diagnostic < profile);
    assert!(profile < publish_profile && publish_profile < native);
    assert!(run.find("Launch::Help").unwrap() < profile);
    assert!(run.find("Err(error)").unwrap() < profile);
}
