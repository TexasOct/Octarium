//! Experimental GPUI Fast host for the existing NSH app, not a second UI.
//! AppKit input components keep their native responder/IME paths. Their native
//! surfaces sit above the NSH scene; overlapping NSH popovers need visual QA.
use std::{process::ExitCode, rc::Rc, time::Instant};

use nsh_platform_gpui::{AppOptions, AppSource, Components, Root};

mod native;
use self::native::FocusGate;
#[cfg(test)]
mod placement_tests;
pub(super) mod presentation;
#[cfg(test)]
mod presentation_tests;

struct PresentedApp;

impl nsh_core::element::Component for PresentedApp {
    type Props = FocusGate;
    type Event = nsh_core::element::NoEvent;

    fn view(
        focus_gate: Self::Props,
        _: nsh_core::element::Scope<Self::Event>,
    ) -> impl nsh_core::element::IntoElement {
        presentation::install(focus_gate);
        crate::nsh::app::app()
    }
}

fn components(focus_gate: native::FocusGate) -> Components {
    let components = Components::default();
    let composer_gate = focus_gate.clone();
    components.register(
        octarium_ui_sessions::composer::macos::NAME,
        Rc::new(move |context| {
            let events = context.clone();
            let host = octarium_ui_sessions::composer::macos::native_host(move |name, value| {
                events.emit(name, value);
            });
            Box::new(
                native::Host::new(host)
                    .with_context(context)
                    .with_focus_gate(composer_gate.clone()),
            )
        }),
    );
    components.register(
        octarium_ui_terminal::view::COMPONENT,
        Rc::new(move |context| {
            let events = context.clone();
            let host = octarium_ui_terminal::view::native_host(move |name, value| {
                events.emit(name, value);
            });
            Box::new(
                native::Host::new(host)
                    .with_context(context)
                    .with_focus_gate(focus_gate.clone()),
            )
        }),
    );
    components
}

pub(super) fn run() -> ExitCode {
    let (socket, registered) =
        match super::launch::parse(std::env::args_os().skip(1), cfg!(feature = "scroll-memory")) {
            Ok(super::launch::Launch::Help) => {
                println!(
                    "Octarium — experimental NSH / GPUI Fast host (macOS)\n\n\
                 Usage: octarium-ui-gpui [--socket PATH]\n\n\
                 --socket PATH  Attach to an existing daemon (does not spawn one)\n\
                 --help         Show this help\n\n\
                 Without --socket, uses the same managed profile as octarium-ui.\n\
                 AppKit composer and terminal are native composition surfaces.\n\
                 The isolated --scroll-memory diagnostic uses this GPUI host."
                );
                println!(
                    "\n{}",
                    super::launch::help(cfg!(feature = "scroll-memory"))
                        .replace("octarium-ui", "octarium-ui-gpui")
                );
                println!("{}", super::launch::DAEMON_HELP);
                return ExitCode::SUCCESS;
            }
            Ok(super::launch::Launch::Daemons(command)) => {
                return super::launch::daemons::run(command);
            }
            Ok(super::launch::Launch::Registered(id)) => {
                match super::launch::registered_profile(&id) {
                    Ok(profile) => (None, Some(profile)),
                    Err(error) => {
                        eprintln!("{error}");
                        return ExitCode::FAILURE;
                    }
                }
            }
            Ok(super::launch::Launch::Normal { socket }) => (socket, None),
            Ok(super::launch::Launch::ScrollMemory(options)) => {
                #[cfg(feature = "scroll-memory")]
                return super::diagnostics::scroll_memory::run(
                    options,
                    super::diagnostics::scroll_memory::Host::Gpui,
                );
                #[cfg(not(feature = "scroll-memory"))]
                {
                    let _ = options;
                    unreachable!("parser rejects diagnostics without the scroll-memory feature");
                }
            }
            Err(error) => {
                eprintln!("{error}");
                return ExitCode::FAILURE;
            }
        };
    let logging = crate::logging::begin(
        if socket.is_some() || registered.is_some() {
            crate::logging::LaunchMode::Attach
        } else {
            crate::logging::LaunchMode::Managed
        },
        crate::logging::Host::Gpui,
    );
    let profile = registered.unwrap_or_else(|| match socket {
        Some(path) => octarium_daemon_manager::LocalProfile::attach(path),
        None => crate::managed_profile_from_environment(),
    });
    assert!(
        super::PROFILE.set(profile).is_ok(),
        "startup profile initialized once"
    );
    let _ = super::presentation_store();
    let started = Instant::now();
    let focus_gate = native::FocusGate::default();
    let components = components(focus_gate.clone());
    let root = Root::new::<PresentedApp>(move || focus_gate.clone());
    let code = nsh_platform_gpui::run_app(
        AppSource::Rust(root.tokens(octarium_ui_theme::style::tokens())),
        AppOptions {
            title: "Octarium · GPUI Fast (experimental)".into(),
            size: (1180, 780),
            components,
            ..Default::default()
        },
    );
    native::lifecycle::report();
    super::finish_preferences();
    crate::logging::finish(logging, started.elapsed(), code)
}
