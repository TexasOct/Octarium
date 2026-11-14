//! Host selection only. The fixture, driver, transcript and metrics stay shared.
use std::process::ExitCode;

use octarium_ui_theme::style;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Host {
    AppKit,
    #[cfg(feature = "nsh-gpui")]
    Gpui,
}

impl Host {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::AppKit => "appkit",
            #[cfg(feature = "nsh-gpui")]
            Self::Gpui => "gpui",
        }
    }

    pub(super) fn run(self) -> ExitCode {
        match self {
            Self::AppKit => nsh_platform_macos::run_app(
                nsh_platform_macos::AppSource::Rust(
                    nsh_platform_macos::Root::of::<super::ScrollMemory>().tokens(style::tokens()),
                ),
                nsh_platform_macos::AppOptions {
                    title: "Octarium — isolated scroll-memory S1 · AppKit".into(),
                    size: (1180, 780),
                    keep_size: true,
                    ..Default::default()
                },
            ),
            #[cfg(feature = "nsh-gpui")]
            Self::Gpui => nsh_platform_gpui::run_app(
                nsh_platform_gpui::AppSource::Rust(
                    nsh_platform_gpui::Root::of::<super::ScrollMemory>().tokens(style::tokens()),
                ),
                nsh_platform_gpui::AppOptions {
                    title: "Octarium — isolated scroll-memory S1 · GPUI".into(),
                    size: (1180, 780),
                    ..Default::default()
                },
            ),
        }
    }

    /// Called on the independent safety thread, without a reactive owner.
    /// GPUI has no any-thread quit API: its component timer observes the abort
    /// flag and requests desktop::quit; a stalled engine gets the hard deadline.
    pub(super) fn request_abort(self) {
        match self {
            Self::AppKit => nsh_platform_macos::quit_app(),
            #[cfg(feature = "nsh-gpui")]
            Self::Gpui => {}
        }
    }
}
