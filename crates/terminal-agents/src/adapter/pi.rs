//! Pi public extension adapter.

use std::{ffi::OsString, fs};

use minipi_api::terminal_agents::{TerminalAgentObservation as O, TerminalAgentTurn};

use super::{
    LaunchContext, ProgramSpec, TerminalAgentAdapter, TerminalAgentResume, ensure_resume_id,
};
use crate::version_at_least;

pub(super) struct Pi;

impl TerminalAgentAdapter for Pi {
    fn program(&self) -> ProgramSpec {
        ProgramSpec {
            program: "pi",
            env_override: "MINIPI_PI_BIN",
            home_dirs: &[".pi/agent/bin", ".local/bin"],
        }
    }

    fn version_supported(&self, version: &str) -> bool {
        // ui_prompt_start/end completed the required public API in 0.84.4.
        version_at_least(version, "", [0, 84, 4])
    }

    fn configure(&self, launch: &mut LaunchContext<'_>) -> Result<(), String> {
        let extension = launch.directory().join("pi.js");
        fs::write(&extension, include_str!("../../assets/pi/extension.mjs"))
            .map_err(|e| e.to_string())?;
        let socket = launch.socket().as_os_str().to_owned();
        let token = launch.token().to_owned();
        launch.environment().extend([
            ("MINIPI_PI_OBSERVER_SOCKET".into(), socket),
            ("MINIPI_PI_OBSERVER_TOKEN".into(), token.into()),
        ]);
        launch.arguments().push("--extension".into());
        launch.arguments().push(extension.into_os_string());
        Ok(())
    }

    fn resume_arguments(&self, target: &TerminalAgentResume) -> Result<Vec<OsString>, String> {
        match target {
            TerminalAgentResume::Last => Ok(vec!["--continue".into()]),
            TerminalAgentResume::Session(id) => {
                Ok(vec!["--session".into(), ensure_resume_id(id)?.into()])
            }
        }
    }

    fn validate_resume(
        &self,
        context: &crate::restore::Context,
        session: &crate::restore::NativeSession,
    ) -> Result<(), String> {
        context.transcript(session, |record| {
            (record.get("type")?.as_str()? == "session")
                .then(|| record.get("id")?.as_str())
                .flatten()
        })
    }
    fn resume_target(&self, session: &crate::restore::NativeSession) -> Result<String, String> {
        let file = session
            .file
            .as_ref()
            .and_then(|path| path.to_str())
            .ok_or("Pi resume requires a native session file")?;
        if file.len() > 4096
            || file.chars().any(char::is_control)
            || !std::path::Path::new(file).is_absolute()
        {
            return Err("Pi resume requires a valid absolute native session path".into());
        }
        Ok(file.into())
    }

    fn configure_restore(
        &self,
        target: &str,
        arguments: &mut Vec<OsString>,
        _environment: &mut Vec<(OsString, OsString)>,
    ) -> Result<(), String> {
        arguments.extend(["--session".into(), target.into()]);
        Ok(())
    }

    fn observation(&self, event: &str) -> Option<O> {
        match event {
            "PiIdle" => Some(O::Idle),
            "PiAgentStart" | "PiToolCall" => Some(O::Working),
            "PiPromptStart" => Some(O::WaitingForInput {
                request: String::new(),
            }),
            "PiPromptEnd" => Some(O::RequestResolved {
                request: String::new(),
            }),
            "PiSettled" => Some(O::Ready {
                turn: TerminalAgentTurn::Ended,
            }),
            "PiSettledAborted" => Some(O::Ready {
                turn: TerminalAgentTurn::Interrupted,
            }),
            "PiSessionEnd" => Some(O::SessionEnded),
            _ => None,
        }
    }

    fn adopts_session(&self, event: &str) -> bool {
        matches!(
            event,
            "PiAgentStart" | "PiSettled" | "PiSettledAborted" | "SessionStart"
        )
    }
}

#[cfg(test)]
mod tests {
    use minipi_api::terminal_agents::TerminalAgentKind;

    use super::*;
    use crate::adapter::{adapter, resume};

    #[test]
    fn resume_uses_continue_and_session_id() {
        assert_eq!(
            resume(TerminalAgentKind::Pi, &TerminalAgentResume::Last),
            ["--continue"]
        );
        assert_eq!(
            resume(
                TerminalAgentKind::Pi,
                &TerminalAgentResume::session("session-1")
            ),
            ["--session", "session-1"]
        );
    }

    #[test]
    fn rejects_invalid_session_ids() {
        let adapter = adapter(TerminalAgentKind::Pi);
        for id in ["", "bad\nid", "--continue"] {
            assert!(
                adapter
                    .resume_arguments(&TerminalAgentResume::Session(id.into()))
                    .is_err()
            );
        }
    }

    #[test]
    fn settles_on_agent_settled_not_agent_end() {
        let adapter = adapter(TerminalAgentKind::Pi);
        assert_eq!(adapter.observation("PiAgentStart"), Some(O::Working));
        assert_eq!(
            adapter.observation("PiPromptStart"),
            Some(O::WaitingForInput {
                request: String::new()
            })
        );
        assert_eq!(
            adapter.observation("PiPromptEnd"),
            Some(O::RequestResolved {
                request: String::new()
            })
        );
        assert_eq!(
            adapter.observation("PiSettled"),
            Some(O::Ready {
                turn: TerminalAgentTurn::Ended
            })
        );
        assert_eq!(
            adapter.observation("PiSettledAborted"),
            Some(O::Ready {
                turn: TerminalAgentTurn::Interrupted
            })
        );
        assert_eq!(adapter.observation("PiSessionEnd"), Some(O::SessionEnded));
        assert!(adapter.adopts_session("PiAgentStart"));
        assert!(!adapter.adopts_session("agent_end"));
    }
}
