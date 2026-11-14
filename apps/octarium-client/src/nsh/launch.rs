use std::{ffi::OsString, path::PathBuf};

#[derive(Debug, PartialEq, Eq)]
pub(super) struct ScrollMemoryOptions {
    pub(super) messages: usize,
    pub(super) cycles: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Launch {
    Help,
    Normal { socket: Option<PathBuf> },
    ScrollMemory(ScrollMemoryOptions),
}

pub(super) fn help(scroll_memory_enabled: bool) -> &'static str {
    if scroll_memory_enabled {
        "octarium-ui [--socket PATH]\noctarium-ui --scroll-memory [--messages 1..5000] [--cycles 1..30]\n\nStart the Octarium NSH client. Default startup manages the local daemon through its adjacent daemon and supervisor companions. An explicit --socket is attach-only; failed business operations are never replayed.\n\n--scroll-memory runs the isolated synthetic reader diagnostic (messages default: 1000; cycles default: 30). It cannot be combined with --socket."
    } else {
        "octarium-ui [--socket PATH]\n\nStart the Octarium NSH client. Default startup manages the local daemon through its adjacent daemon and supervisor companions. An explicit --socket is attach-only; failed business operations are never replayed.\n\nThe --scroll-memory diagnostic requires a build with --features scroll-memory."
    }
}

// Parsing only returns a launch plan: no profile, environment policy or native setup.
pub(super) fn parse(
    arguments: impl IntoIterator<Item = OsString>,
    scroll_memory_enabled: bool,
) -> Result<Launch, String> {
    let mut arguments = arguments.into_iter();
    let mut socket = None;
    let mut scroll_memory = false;
    let mut messages = None;
    let mut cycles = None;
    while let Some(argument) = arguments.next() {
        if argument == "--help" || argument == "-h" {
            return Ok(Launch::Help);
        } else if argument == "--socket" {
            if socket.is_some() {
                return Err("Duplicate argument: --socket".into());
            }
            let path = arguments.next().ok_or("--socket requires a path")?;
            socket = Some(PathBuf::from(path));
        } else if argument == "--scroll-memory" {
            if !scroll_memory_enabled {
                return Err(
                    "--scroll-memory requires a build with --features scroll-memory".into(),
                );
            }
            if scroll_memory {
                return Err("Duplicate argument: --scroll-memory".into());
            }
            scroll_memory = true;
        } else if argument == "--messages" {
            if messages.is_some() {
                return Err("Duplicate argument: --messages".into());
            }
            messages = Some(parse_count(arguments.next(), "--messages", 5000)?);
        } else if argument == "--cycles" {
            if cycles.is_some() {
                return Err("Duplicate argument: --cycles".into());
            }
            cycles = Some(parse_count(arguments.next(), "--cycles", 30)?);
        } else {
            return Err(format!(
                "Unknown argument: {}. Use --help.",
                argument.to_string_lossy()
            ));
        }
    }
    if !scroll_memory && (messages.is_some() || cycles.is_some()) {
        return Err("--messages and --cycles require --scroll-memory".into());
    }
    if scroll_memory {
        if socket.is_some() {
            return Err("--scroll-memory cannot be combined with --socket".into());
        }
        Ok(Launch::ScrollMemory(ScrollMemoryOptions {
            messages: messages.unwrap_or(1000),
            cycles: cycles.unwrap_or(30),
        }))
    } else {
        Ok(Launch::Normal { socket })
    }
}

fn parse_count(value: Option<OsString>, flag: &str, maximum: usize) -> Result<usize, String> {
    let count = value
        .as_deref()
        .and_then(|value| value.to_str())
        .filter(|value| !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit()))
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|count| (1..=maximum).contains(count));
    count.ok_or_else(|| format!("{flag} requires an integer in 1..={maximum}"))
}

#[cfg(test)]
mod tests;
