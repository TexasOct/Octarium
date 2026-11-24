use std::{ffi::OsString, path::PathBuf};

pub(super) mod daemons;

#[derive(Debug, PartialEq, Eq)]
pub(super) struct ScrollMemoryOptions {
    pub(super) messages: usize,
    pub(super) cycles: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Launch {
    Help,
    Normal { socket: Option<PathBuf> },
    Registered(crate::daemon::ProfileId),
    Daemons(daemons::Command),
    ScrollMemory(ScrollMemoryOptions),
}

pub(super) fn help(scroll_memory_enabled: bool) -> &'static str {
    if scroll_memory_enabled {
        "octarium-ui [--socket PATH]\noctarium-ui --scroll-memory [--messages 1..5000] [--cycles 1..30]\n\nStart the Octarium NSH client. Default startup manages the local daemon through its adjacent daemon and supervisor companions. An explicit --socket is attach-only; failed business operations are never replayed.\n\n--scroll-memory runs the isolated synthetic reader diagnostic (messages default: 1000; cycles default: 30). It cannot be combined with --socket."
    } else {
        "octarium-ui [--socket PATH]\n\nStart the Octarium NSH client. Default startup manages the local daemon through its adjacent daemon and supervisor companions. An explicit --socket is attach-only; failed business operations are never replayed.\n\nThe --scroll-memory diagnostic requires a build with --features scroll-memory."
    }
}

pub(super) const DAEMON_HELP: &str = "\nDaemon registrations (offline; no remote daemon required):\n  daemons list\n  daemons add-local ID LABEL /absolute/daemon.sock\n  daemons edit-local ID LABEL /absolute/daemon.sock\n  daemons add-url ID LABEL tcp://HOST:PORT\n  daemons edit-url ID LABEL tcp://HOST:PORT\n  daemons add-remote ID LABEL HOST PORT [SPKI_SHA256]\n  daemons edit-remote ID LABEL HOST PORT [SPKI_SHA256]\n  daemons remove ID\n  daemons check ID        Verify daemon identity, then disconnect\n  --daemon ID             Open a previously verified local registration\n\nURL profiles (tcp:// or octarium://) connect over TCP without auth for now; pinned QUIC profiles remain unavailable until QUIC pairing lands. Local registrations are attach-only. Removal never stops a daemon or deletes its data.";

pub(super) fn registered_profile(
    id: &crate::daemon::ProfileId,
) -> Result<octarium_daemon_manager::LocalProfile, String> {
    crate::daemon::ProfileStore::new(crate::preferences::client_directory())
        .and_then(|store| store.local_profile(id))
        .map_err(|e| e.to_string())
}

// Parsing only returns a launch plan: no profile, environment policy or native setup.
pub(super) fn parse(
    arguments: impl IntoIterator<Item = OsString>,
    scroll_memory_enabled: bool,
) -> Result<Launch, String> {
    let mut arguments = arguments.into_iter().peekable();
    if arguments
        .peek()
        .is_some_and(|argument| argument == "daemons")
    {
        arguments.next();
        return daemons::parse(arguments).map(Launch::Daemons);
    }
    let mut socket = None;
    let mut registered = None;
    let mut scroll_memory = false;
    let mut messages = None;
    let mut cycles = None;
    while let Some(argument) = arguments.next() {
        if argument == "--help" || argument == "-h" {
            return Ok(Launch::Help);
        } else if argument == "--daemon" {
            if registered.is_some() {
                return Err("Duplicate argument: --daemon".into());
            }
            let value = arguments
                .next()
                .ok_or("--daemon requires a profile ID")?
                .into_string()
                .map_err(|_| "profile ID must be UTF-8")?;
            registered = Some(crate::daemon::ProfileId::parse(value).map_err(|e| e.to_string())?);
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
    if let Some(id) = registered {
        if socket.is_some() || scroll_memory || messages.is_some() || cycles.is_some() {
            return Err(
                "--daemon cannot be combined with --socket or --scroll-memory options".into(),
            );
        }
        return Ok(Launch::Registered(id));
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
