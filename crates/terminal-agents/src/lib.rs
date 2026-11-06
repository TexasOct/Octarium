//! Native CLI configuration is confined to this adapter crate.
use std::{
    ffi::OsString,
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use adapter::{LaunchContext, ProgramSpec, adapter};
use octarium_api::terminal_agents::{TerminalAgentKind, TerminalAgentObservation};
use tempfile::TempDir;

mod adapter;
mod codec;
mod hooks;
mod names;
#[cfg(test)]
mod node_tests;
mod restore;

pub use adapter::TerminalAgentResume;
pub use hooks::run_hook_helper;

/// Cold CLI launchers can need several seconds before answering `--version`.
const VERSION_PROBE_TIMEOUT: Duration = Duration::from_secs(15);

/// The only launch surface used by callers. Native program names, observation
/// injection, event vocabularies and resume flags stay behind this facade.
pub struct PreparedAgent {
    executable: PathBuf,
    arguments: Vec<OsString>,
    environment: Vec<(OsString, OsString)>,
    receiver: hooks::Receiver,
    _directory: TempDir,
    supported: bool,
    restore_context: Option<restore::Context>,
}

impl PreparedAgent {
    /// Runs off the foreground thread. Never modifies user or project configuration.
    pub fn prepare(kind: TerminalAgentKind, helper: &Path) -> Result<Self, String> {
        Self::prepare_with(kind, helper, None)
    }

    /// Prepare an observed launch that resumes a native session.
    ///
    /// `Last` delegates to the CLI's own most-recent rule. `Session` is an
    /// opaque native identity captured by this adapter or by the caller.
    pub fn prepare_resume(
        kind: TerminalAgentKind,
        helper: &Path,
        resume: TerminalAgentResume,
    ) -> Result<Self, String> {
        Self::prepare_with(kind, helper, Some(resume))
    }

    /// Workspace-bound fresh launch. Native identity updates become opaque durable locators.
    pub fn prepare_in(kind: TerminalAgentKind, helper: &Path, root: &Path) -> Result<Self, String> {
        let mut prepared = Self::prepare(kind, helper)?;
        prepared.restore_context = Some(restore::Context::capture(
            kind,
            prepared.executable(),
            root,
        )?);
        prepared.receiver.enable_resume();
        Ok(prepared)
    }

    /// Restore exactly the persisted session, or fail without launching a fresh CLI.
    pub fn restore(
        saved: &octarium_api::terminal_agents::TerminalAgentRestore,
        helper: &Path,
        root: &Path,
    ) -> Result<Self, String> {
        let kind = saved
            .kind()
            .ok_or("unsupported terminal agent restore kind or version")?;
        let (context, session) = restore::decode(saved, root)?;
        let executable = resolve(&adapter(kind).program())?;
        if fs::canonicalize(&executable).map_err(|e| e.to_string())? != context.executable() {
            return Err("terminal agent executable changed since the saved session".into());
        }
        context.validate_environment()?;
        let target = adapter(kind).resume_target(&session)?;
        let mut prepared = Self::prepare_program_with(kind, executable, helper, None)?;
        if !prepared.supported {
            return Err(
                "this agent version cannot safely restore an observed terminal session".into(),
            );
        }
        // Validate after the potentially slow version probe, as close to native
        // launch as possible. Native observers additionally check loaded identity.
        context.validate_environment()?;
        context.preflight(&session)?;
        adapter(kind).configure_restore(
            &target,
            &mut prepared.arguments,
            &mut prepared.environment,
        )?;
        prepared
            .environment
            .push(("OCTARIUM_RESUME_SESSION_ID".into(), session.id.clone().into()));
        prepared.environment.extend(context.environment());
        prepared.restore_context = Some(context);
        prepared.receiver.expect_resume(session.id);
        prepared.receiver.watch_resume_name(session.file.as_deref());
        Ok(prepared)
    }

    fn prepare_with(
        kind: TerminalAgentKind,
        helper: &Path,
        resume: Option<TerminalAgentResume>,
    ) -> Result<Self, String> {
        let executable = resolve(&adapter(kind).program())?;
        Self::prepare_program_with(kind, executable, helper, resume.as_ref())
    }

    #[cfg(test)]
    fn prepare_program(
        kind: TerminalAgentKind,
        executable: PathBuf,
        helper: &Path,
    ) -> Result<Self, String> {
        Self::prepare_program_with(kind, executable, helper, None)
    }

    fn prepare_program_with(
        kind: TerminalAgentKind,
        executable: PathBuf,
        helper: &Path,
        resume: Option<&TerminalAgentResume>,
    ) -> Result<Self, String> {
        let behavior = adapter(kind);
        let directory = tempfile::Builder::new()
            .prefix("octarium-agent-")
            .tempdir_in("/tmp")
            .map_err(|e| e.to_string())?;
        let socket = directory.path().join("events");
        let token = random_hex()?;
        let receiver = hooks::Receiver::bind(&socket, token.clone(), kind)?;
        let version = probe_version(&executable, directory.path())?;
        let supported = behavior.version_supported(&version);
        let mut arguments = Vec::new();
        let mut environment = Vec::new();
        if supported {
            let mut launch = LaunchContext::new(
                directory.path(),
                &socket,
                &token,
                helper,
                &mut arguments,
                &mut environment,
            );
            behavior.configure(&mut launch)?;
        }
        if let Some(resume) = resume {
            arguments.extend(behavior.resume_arguments(resume)?);
        }
        Ok(Self {
            executable,
            arguments,
            environment,
            receiver,
            _directory: directory,
            supported,
            restore_context: None,
        })
    }

    pub fn executable(&self) -> &Path {
        &self.executable
    }
    pub fn arguments(&self) -> &[OsString] {
        &self.arguments
    }
    pub fn environment(&self) -> &[(OsString, OsString)] {
        &self.environment
    }
    pub fn supported(&self) -> bool {
        self.supported
    }
    pub fn drain(&mut self) -> Vec<TerminalAgentObservation> {
        let mut events = self.receiver.drain();
        if let Some(context) = &self.restore_context {
            context.wrap(&mut events);
        }
        events
    }
}

#[cfg(test)]
fn version_supported(kind: TerminalAgentKind, version: &str) -> bool {
    adapter(kind).version_supported(version)
}

/// An API compatibility floor, not a release allowlist. Newer releases still
/// inject the observer; actual evidence determines coverage and working state.
fn version_at_least(version: &str, prefix: &str, minimum: [u64; 3]) -> bool {
    let Some(number) = version
        .trim()
        .strip_prefix(prefix)
        .and_then(|s| s.split_whitespace().next())
    else {
        return false;
    };
    let parts = number
        .split('.')
        .map(str::parse::<u64>)
        .collect::<Result<Vec<_>, _>>();
    parts.is_ok_and(|parts| parts.len() == 3 && parts.as_slice() >= minimum.as_slice())
}

fn random_hex() -> Result<String, String> {
    let mut bytes = [0u8; 24];
    getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

fn resolve(spec: &ProgramSpec) -> Result<PathBuf, String> {
    resolve_program(
        spec,
        std::env::var_os(spec.env_override).as_deref(),
        std::env::var_os("PATH").as_deref(),
    )
}

fn resolve_program(
    spec: &ProgramSpec,
    explicit: Option<&std::ffi::OsStr>,
    search_path: Option<&std::ffi::OsStr>,
) -> Result<PathBuf, String> {
    if let Some(path) = explicit {
        let path = PathBuf::from(path);
        return if path.is_absolute() && executable_file(&path) {
            Ok(path)
        } else {
            Err(format!(
                "{} must be an absolute executable path",
                spec.env_override
            ))
        };
    }
    let directories: Vec<PathBuf> = search_path
        .map(|p| {
            std::env::split_paths(p)
                .filter(|p| p.is_absolute())
                .collect()
        })
        .unwrap_or_default();
    directories
        .into_iter()
        .map(|p| p.join(spec.program))
        .find(|p| executable_file(p))
        .ok_or_else(|| {
            format!(
                "{} executable not found on the launch PATH; configure {} with an absolute executable path",
                spec.program, spec.env_override
            )
        })
}

fn executable_file(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    path.metadata()
        .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
}

fn probe_version(executable: &Path, directory: &Path) -> Result<String, String> {
    let path = directory.join("version");
    let output = fs::File::create(&path).map_err(|e| e.to_string())?;
    let mut child = Command::new(executable)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(output)
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    wait_for_version_probe(&mut child, VERSION_PROBE_TIMEOUT)?;
    let mut version = String::new();
    fs::File::open(path)
        .map_err(|e| e.to_string())?
        .take(4096)
        .read_to_string(&mut version)
        .map_err(|e| e.to_string())?;
    Ok(version)
}

fn wait_for_version_probe(
    child: &mut std::process::Child,
    timeout: Duration,
) -> Result<(), String> {
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return Ok(()),
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(10)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("agent version probe failed or timed out".into());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn executable_resolution_only_uses_explicit_override_or_launch_path() {
        use std::{ffi::OsStr, os::unix::fs::PermissionsExt as _};
        let spec = adapter(TerminalAgentKind::ClaudeCode).program();
        let directory = tempfile::tempdir().unwrap();
        let first = directory.path().join("custom-install");
        let second = directory.path().join("another-install");
        fs::create_dir(&first).unwrap();
        fs::create_dir(&second).unwrap();
        let first_program = first.join(spec.program);
        let second_program = second.join(spec.program);
        fs::copy(version_script(&first, "2.1.318"), &first_program).unwrap();
        fs::copy(version_script(&second, "2.1.318"), &second_program).unwrap();
        let search = std::env::join_paths([&first, &second]).unwrap();
        assert_eq!(
            resolve_program(&spec, None, Some(&search)).unwrap(),
            first_program
        );
        assert_eq!(
            resolve_program(&spec, Some(second_program.as_os_str()), Some(&search)).unwrap(),
            second_program,
        );
        // A broken explicit override must not silently run another installation.
        assert!(
            resolve_program(&spec, Some(OsStr::new("relative/claude")), Some(&search)).is_err()
        );
        assert!(resolve_program(&spec, Some(OsStr::new("")), Some(&search)).is_err());
        assert!(resolve_program(&spec, None, None).is_err());
        assert!(resolve_program(&spec, None, Some(OsStr::new(".:relative:"))).is_err());
        fs::set_permissions(&first_program, fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(
            resolve_program(&spec, None, Some(&search)).unwrap(),
            second_program
        );
        assert!(resolve_program(&spec, Some(first_program.as_os_str()), Some(&search)).is_err());
    }

    fn version_script(directory: &Path, version: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = directory.join("agent");
        fs::write(&path, format!("#!/bin/sh\nprintf '%s' '{version}'\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    #[test]
    fn slow_version_probe_can_finish_before_the_startup_budget() {
        let root = tempfile::tempdir().unwrap();
        let executable = version_script(root.path(), "1.5.0");
        fs::write(&executable, "#!/bin/sh\nsleep 4\nprintf '1.5.0'\n").unwrap();
        let prepared = PreparedAgent::prepare_program(
            TerminalAgentKind::Pi,
            executable,
            Path::new("/bin/true"),
        )
        .expect("a four-second cold version probe must not fail startup");
        assert!(prepared.supported());
    }

    #[test]
    fn expired_version_probe_is_killed_and_reaped() {
        let mut child = Command::new("/bin/sleep")
            .arg("30")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let pid = child.id() as libc::pid_t;
        let start = Instant::now();
        let error = wait_for_version_probe(&mut child, Duration::from_millis(50)).unwrap_err();
        assert_eq!(error, "agent version probe failed or timed out");
        assert!(start.elapsed() < Duration::from_secs(5));
        assert!(child.try_wait().unwrap().is_some(), "the child is reaped");
        // SAFETY: signal 0 only checks whether the child still exists.
        assert_eq!(unsafe { libc::kill(pid, 0) }, -1);
        assert_eq!(
            std::io::Error::last_os_error().raw_os_error(),
            Some(libc::ESRCH)
        );
    }

    #[test]
    fn prepares_verified_hook_and_plugin_configuration() {
        let helper = Path::new("/bin/true");
        let root = tempfile::tempdir().unwrap();

        let claude = PreparedAgent::prepare_program(
            TerminalAgentKind::ClaudeCode,
            version_script(root.path(), "2.1.316 (Claude Code)"),
            helper,
        )
        .unwrap();
        assert!(claude.supported());
        let settings = claude
            .arguments()
            .windows(2)
            .find(|pair| pair[0] == "--settings")
            .unwrap();
        let settings = fs::read_to_string(&settings[1]).unwrap();
        assert!(settings.contains("SessionStart"));
        assert!(settings.contains("PermissionDenied"));

        let codex = PreparedAgent::prepare_program(
            TerminalAgentKind::Codex,
            version_script(root.path(), "codex-cli 0.166.0"),
            helper,
        )
        .unwrap();
        assert!(codex.supported());
        assert!(
            codex
                .arguments()
                .iter()
                .any(|arg| arg.to_string_lossy().contains("hooks.PermissionRequest="))
        );

        let opencode = PreparedAgent::prepare_program(
            TerminalAgentKind::OpenCode,
            version_script(root.path(), "opencode v2.2.0"),
            helper,
        )
        .unwrap();
        assert!(opencode.supported());
        assert!(opencode.arguments().iter().any(|arg| arg == "--standalone"));
        let config = opencode
            .environment()
            .iter()
            .find(|(key, _)| key == "OPENCODE_CONFIG_CONTENT")
            .map(|(_, value)| value.to_string_lossy().into_owned())
            .unwrap();
        assert!(config.contains("\"plugins\""));
        assert!(
            opencode
                ._directory
                .path()
                .join("observer/server.js")
                .is_file()
        );

        let pi = PreparedAgent::prepare_program(
            TerminalAgentKind::Pi,
            version_script(root.path(), "1.4.0"),
            helper,
        )
        .unwrap();
        assert!(pi.supported());
        let extension = pi
            .arguments()
            .windows(2)
            .find(|pair| pair[0] == "--extension")
            .unwrap();
        assert!(
            extension[1]
                .as_os_str()
                .to_string_lossy()
                .ends_with("pi.js")
        );
        assert!(
            fs::read_to_string(&extension[1])
                .unwrap()
                .contains("agent_settled")
        );
        assert!(
            pi.environment()
                .iter()
                .any(|(key, _)| key == "OCTARIUM_PI_OBSERVER_SOCKET")
        );
        assert!(
            pi.environment()
                .iter()
                .any(|(key, _)| key == "OCTARIUM_PI_OBSERVER_TOKEN")
        );
    }

    #[test]
    fn resume_arguments_follow_observer_configuration() {
        let helper = Path::new("/bin/true");
        let root = tempfile::tempdir().unwrap();

        let codex = PreparedAgent::prepare_program_with(
            TerminalAgentKind::Codex,
            version_script(root.path(), "codex-cli 0.166.0"),
            helper,
            Some(&TerminalAgentResume::Session("thread-1".into())),
        )
        .unwrap();
        assert!(codex.arguments().iter().any(|arg| arg == "-c"));
        assert_eq!(
            codex
                .arguments()
                .iter()
                .rev()
                .take(2)
                .rev()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect::<Vec<_>>(),
            ["resume", "thread-1"]
        );

        let claude = PreparedAgent::prepare_program_with(
            TerminalAgentKind::ClaudeCode,
            version_script(root.path(), "2.1.316 (Claude Code)"),
            helper,
            Some(&TerminalAgentResume::Session("claude-1".into())),
        )
        .unwrap();
        assert_eq!(
            claude
                .arguments()
                .iter()
                .rev()
                .take(2)
                .rev()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect::<Vec<_>>(),
            ["--resume", "claude-1"]
        );

        let pi = PreparedAgent::prepare_program_with(
            TerminalAgentKind::Pi,
            version_script(root.path(), "1.4.0"),
            helper,
            Some(&TerminalAgentResume::Last),
        )
        .unwrap();
        assert_eq!(pi.arguments().last().unwrap(), "--continue");
    }

    #[test]
    fn versions_below_the_api_floor_can_still_resume_without_observation() {
        let helper = Path::new("/bin/true");
        let root = tempfile::tempdir().unwrap();
        let pi = PreparedAgent::prepare_program_with(
            TerminalAgentKind::Pi,
            version_script(root.path(), "0.84.3"),
            helper,
            Some(&TerminalAgentResume::Last),
        )
        .unwrap();
        assert!(!pi.supported());
        assert!(pi.environment().is_empty());
        assert_eq!(pi.arguments().last().unwrap(), "--continue");
    }

    #[test]
    fn observation_gates_only_require_the_used_public_api() {
        for (kind, below, minimum) in [
            (
                TerminalAgentKind::ClaudeCode,
                "2.1.88 (Claude Code)",
                "2.1.89 (Claude Code)",
            ),
            (
                TerminalAgentKind::Codex,
                "codex-cli 0.149.0",
                "codex-cli 0.150.0",
            ),
            (
                TerminalAgentKind::OpenCode,
                "opencode v1.99.0",
                "opencode v2.0.0",
            ),
            (TerminalAgentKind::Pi, "0.84.3", "0.84.4"),
        ] {
            assert!(!version_supported(kind, below), "{kind:?}: {below}");
            assert!(version_supported(kind, minimum), "{kind:?}: {minimum}");
        }
    }

    #[test]
    fn observation_api_floors_do_not_impose_version_ceilings() {
        assert!(version_supported(
            TerminalAgentKind::ClaudeCode,
            "2.1.316 (Claude Code)"
        ));
        assert!(version_supported(
            TerminalAgentKind::Codex,
            "codex-cli 0.166.0"
        ));
        assert!(version_supported(
            TerminalAgentKind::OpenCode,
            "opencode v2.2.0"
        ));
        assert!(version_supported(
            TerminalAgentKind::ClaudeCode,
            "2.2.0 (Claude Code)"
        ));
        assert!(version_supported(
            TerminalAgentKind::OpenCode,
            "opencode v2.3.0"
        ));
        assert!(!version_supported(
            TerminalAgentKind::ClaudeCode,
            "2.1.316-beta"
        ));
        assert!(version_supported(TerminalAgentKind::Pi, "1.4.0"));
        assert!(version_supported(TerminalAgentKind::Pi, "1.5.0"));
        assert!(version_supported(
            TerminalAgentKind::Codex,
            "codex-cli 0.167.0"
        ));
        assert!(!version_supported(
            TerminalAgentKind::OpenCode,
            "opencode v1.9.0"
        ));
    }
}
