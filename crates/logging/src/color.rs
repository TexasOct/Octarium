//! Stderr presentation only. Safe fields are rendered before any ANSI styling.
use std::io::IsTerminal as _;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColorChoice {
    #[default]
    Auto,
    Always,
    Never,
}

impl ColorChoice {
    pub(crate) fn capture(self) -> bool {
        self.resolve(
            std::io::stderr().is_terminal(),
            std::env::var_os("NO_COLOR").is_some_and(|value| !value.is_empty()),
            std::env::var_os("TERM").is_some_and(|value| value == "dumb"),
        )
    }
    pub(crate) fn resolve(self, tty: bool, no_color: bool, dumb: bool) -> bool {
        tty && !no_color
            && !dumb
            && match self {
                Self::Auto => tty,
                Self::Always => true,
                Self::Never => false,
            }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tty_environment_and_explicit_policy() {
        assert!(ColorChoice::Auto.resolve(true, false, false));
        assert!(!ColorChoice::Auto.resolve(false, false, false));
        assert!(!ColorChoice::Auto.resolve(true, true, false));
        assert!(!ColorChoice::Auto.resolve(true, false, true));
        assert!(!ColorChoice::Always.resolve(true, true, false));
        assert!(!ColorChoice::Always.resolve(false, false, false));
        assert!(!ColorChoice::Never.resolve(true, false, false));
    }
}
