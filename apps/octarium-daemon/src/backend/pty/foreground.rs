//! Bounded, read-only foreground identity. Process presence is not work evidence.
//! No terminal text, prompts, environment, native session files or global hooks.
use std::{
    path::Path,
    time::{Duration, Instant},
};

use octarium_api::terminal_agents::{TerminalAgentKind, TerminalAgentObservation as Observation};
use octarium_domain::workspace::WorkspaceTerminalId;
use octarium_service::TerminalAgentAdmission;
use octarium_sync::PoisonExt;

use super::Terminal;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;

const INTERVAL: Duration = Duration::from_millis(750);
const MAX_PROCESSES: usize = 256;
const MAX_ARGUMENT_BYTES: usize = 256 << 10;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Target {
    pid: u32,
    group: i32,
    started: (u64, u64),
    executable: String,
    kind: TerminalAgentKind,
}

struct Process {
    pid: u32,
    parent: u32,
    group: i32,
    started: (u64, u64),
    executable: String,
    arguments: Vec<String>,
}

/// A failed/incomplete query must not be interpreted as a confirmed departure.
enum Sample {
    Known(Option<Target>),
    Unavailable,
}

pub(super) struct Observer {
    admission: TerminalAgentAdmission,
    terminal: WorkspaceTerminalId,
    current: Option<Target>,
    next: Instant,
}

impl Observer {
    pub(super) fn new(admission: TerminalAgentAdmission, terminal: WorkspaceTerminalId) -> Self {
        Self {
            admission,
            terminal,
            current: None,
            next: Instant::now(),
        }
    }

    pub(super) fn poll(&mut self, terminal: &Terminal, shell: u32, group: Option<i32>) {
        if Instant::now() < self.next {
            return;
        }
        self.next = Instant::now() + INTERVAL;
        let Sample::Known(target) = sample(shell, group) else {
            return;
        };
        if self.current != target {
            if let Some(old) = terminal.agent.lock_or_recover().take() {
                old.observe(Observation::Exited { code: None });
            }
            self.current = target;
        }
        let Some(target) = &self.current else { return };
        let mut slot = terminal.agent.lock_or_recover();
        if slot.is_none() {
            // Retry admission on a later bounded sample if backend ingress is busy.
            if let Ok(reporter) = self.admission.admit(self.terminal.clone(), target.kind) {
                reporter.observe(Observation::Started);
                // Work/turn remain Unknown and coverage Disconnected. A foreground
                // process cannot prove readiness, approval, completion or success.
                *slot = Some(reporter);
            }
        }
    }
}

fn sample(shell: u32, group: Option<i32>) -> Sample {
    let Some(group) = group.filter(|group| *group > 0) else {
        return Sample::Unavailable;
    };
    // Never inspect a foreign process group, including a recycled PGID.
    if unsafe { libc::getsid(group) } != shell as i32 {
        return Sample::Unavailable;
    }
    #[cfg(target_os = "macos")]
    let processes = macos::processes(group);
    #[cfg(target_os = "linux")]
    let processes = linux::processes(group);
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    let processes: Option<Vec<Process>> = None;
    match processes {
        Some(processes) => select(group, processes),
        None => Sample::Unavailable,
    }
}

fn select(group: i32, processes: Vec<Process>) -> Sample {
    if processes.iter().any(|process| process.group != group) {
        return Sample::Unavailable;
    }
    let recognized: Vec<_> = processes
        .iter()
        .filter_map(|process| {
            identify(&process.executable, &process.arguments).map(|kind| (process, kind))
        })
        .collect();
    // A JS launcher and its native child (Codex) describe one job, not two
    // agents. Prefer the outer recognized process. Independent roots or a
    // different nested product are ambiguous rather than a guessed selection.
    let roots: Vec<_> = recognized
        .iter()
        .filter(|(process, kind)| {
            let mut parent = process.parent;
            for _ in 0..MAX_PROCESSES {
                if recognized
                    .iter()
                    .any(|(other, other_kind)| other.pid == parent && other_kind == kind)
                {
                    return false;
                }
                let Some(ancestor) = processes.iter().find(|other| other.pid == parent) else {
                    break;
                };
                parent = ancestor.parent;
            }
            true
        })
        .collect();
    match roots.as_slice() {
        [] => Sample::Known(None),
        [(process, kind)] => Sample::Known(Some(Target {
            pid: process.pid,
            group,
            started: process.started,
            executable: process.executable.clone(),
            kind: *kind,
        })),
        _ => Sample::Unavailable,
    }
}

fn binary(path: &str) -> &str {
    Path::new(path)
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("")
}

fn identify(executable: &str, arguments: &[String]) -> Option<TerminalAgentKind> {
    use TerminalAgentKind as Kind;
    match binary(executable) {
        "claude" => Some(Kind::ClaudeCode),
        "codex" => Some(Kind::Codex),
        "opencode" => Some(Kind::OpenCode),
        "pi" => Some(Kind::Pi),
        "node" | "nodejs" | "bun" => {
            // Only the script entry is inspected. Never search user arguments
            // (a prompt can contain any product name or path).
            let entry = arguments.get(1)?;
            if entry.starts_with('-') {
                return None;
            }
            // Recognize npm's explicit .bin entry without touching the filesystem:
            // resolving a process-controlled path could block this PTY worker on
            // an automount/network filesystem. Identity is not authenticity.
            let script = entry.as_str();
            if Path::new(script)
                .parent()
                .is_some_and(|parent| parent.ends_with("node_modules/.bin"))
            {
                return match binary(script) {
                    "claude" => Some(Kind::ClaudeCode),
                    "codex" => Some(Kind::Codex),
                    "opencode" => Some(Kind::OpenCode),
                    "pi" => Some(Kind::Pi),
                    _ => None,
                };
            }
            if script.ends_with("/@anthropic-ai/claude-code/cli.js") {
                Some(Kind::ClaudeCode)
            } else if script.ends_with("/@openai/codex/bin/codex.js") {
                Some(Kind::Codex)
            } else if (script.contains("/@earendil-works/pi-coding-agent/")
                || script.contains("/@mariozechner/pi-coding-agent/"))
                && (script.ends_with("/dist/bundle/cli.js") || script.ends_with("/dist/cli.js"))
            {
                Some(Kind::Pi)
            } else {
                None
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests;
