use std::{
    io::{Read, Write},
    os::unix::net::{UnixListener, UnixStream},
    path::Path,
    time::Duration,
};

use octarium_api::terminal_agents::{TerminalAgentKind, TerminalAgentObservation};
use serde::{Deserialize, Serialize};

use crate::codec::Codec;

const FRAME_LIMIT: u64 = 8192;

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Frame {
    pub token: String,
    pub event: String,
    #[serde(default)]
    pub session: String,
    #[serde(default)]
    pub request: String,
    #[serde(default)]
    pub seq: Option<u64>,
    /// Producer lifetime, so an extension reload cannot revive delayed frames.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub stream: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<CurrentState>,
    /// Only the adapter reads this path; never forwarded to the Backend or UI.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transcript: Option<std::path::PathBuf>,
    /// Native display metadata only; absent and explicitly unnamed differ.
    #[serde(
        default,
        deserialize_with = "present_name",
        skip_serializing_if = "Option::is_none"
    )]
    pub name: Option<Option<String>>,
}

/// Full native activity, not inferred from output or transport health.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CurrentState {
    pub working: bool,
    pub input: Vec<String>,
    pub permission: Vec<String>,
    #[serde(default)]
    pub last_turn: ObservedTurn,
    /// Missing on older observers; null means the selected session is unnamed.
    #[serde(
        default,
        deserialize_with = "present_name",
        skip_serializing_if = "Option::is_none"
    )]
    pub session_name: Option<Option<String>>,
}

fn present_name<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Option<String>>, D::Error> {
    Option::<String>::deserialize(deserializer).map(Some)
}

#[derive(Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ObservedTurn {
    #[default]
    Unknown,
    InProgress,
    Ended,
    Failed,
    Interrupted,
}

impl From<ObservedTurn> for octarium_api::terminal_agents::TerminalAgentTurn {
    fn from(turn: ObservedTurn) -> Self {
        use octarium_api::terminal_agents::TerminalAgentTurn as T;
        match turn {
            ObservedTurn::Unknown => T::Unknown,
            ObservedTurn::InProgress => T::InProgress,
            ObservedTurn::Ended => T::Ended,
            ObservedTurn::Failed => T::Failed,
            ObservedTurn::Interrupted => T::Interrupted,
        }
    }
}

pub(crate) struct Receiver {
    listener: UnixListener,
    token: String,
    codec: Codec,
}

impl Receiver {
    pub fn bind(path: &Path, token: String, kind: TerminalAgentKind) -> Result<Self, String> {
        let listener = UnixListener::bind(path).map_err(|e| e.to_string())?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        Ok(Self {
            listener,
            token,
            codec: Codec::new(kind),
        })
    }
    pub(crate) fn enable_resume(&mut self) {
        self.codec.enable_resume();
    }
    pub(crate) fn expect_resume(&mut self, session: String) {
        self.codec.expect_resume(session);
    }
    pub(crate) fn watch_resume_name(&mut self, transcript: Option<&Path>) {
        self.codec.watch_resume_name(transcript);
    }
    pub fn drain(&mut self) -> Vec<TerminalAgentObservation> {
        let mut result = Vec::new();
        for _ in 0..16 {
            let (stream, _) = match self.listener.accept() {
                Ok(connection) => connection,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(_) => {
                    result.push(TerminalAgentObservation::Lost);
                    break;
                }
            };
            let _ = stream.set_read_timeout(Some(Duration::from_millis(25)));
            let mut bytes = Vec::new();
            if stream
                .take(FRAME_LIMIT + 1)
                .read_to_end(&mut bytes)
                .is_err()
                || bytes.len() > FRAME_LIMIT as usize
            {
                result.push(TerminalAgentObservation::Lost);
                continue;
            }
            match serde_json::from_slice::<Frame>(&bytes) {
                Ok(frame) if frame.token == self.token => result.extend(self.codec.decode(frame)),
                _ => result.push(TerminalAgentObservation::Lost),
            }
        }
        result.extend(self.codec.poll_name());
        result
    }
}

/// Hook payloads do not all expose the same request id. Prefer a turn-scoped
/// tool identity so a PermissionRequest can be resolved by the matching
/// PostToolUse; fall back to the native id or tool name. Parallel calls of the
/// same tool in one turn intentionally share an identity.
fn request_identity(value: &serde_json::Value) -> String {
    let text = |key| {
        value
            .get(key)
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty() && s.len() <= 256)
            .unwrap_or("")
    };
    let turn = text("turn_id");
    let tool = text("tool_name");
    if !turn.is_empty() && !tool.is_empty() && turn.len() + tool.len() < 256 {
        format!("{turn}:{tool}")
    } else if !tool.is_empty() {
        tool.to_string()
    } else {
        text("tool_use_id").to_string()
    }
}

fn hook_event(value: &serde_json::Value) -> String {
    let event = value
        .get("hook_event_name")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    match event {
        "SessionStart"
            if matches!(
                value.get("source").and_then(|v| v.as_str()),
                Some("startup" | "resume" | "clear")
            ) =>
        {
            "SessionReady".into()
        }
        "Notification"
            if value.get("notification_type").and_then(|v| v.as_str()) == Some("idle_prompt") =>
        {
            "NotificationIdle".into()
        }
        event if event.len() <= 256 => event.into(),
        _ => String::new(),
    }
}

/// Hook subprocess entrypoint. Fail open, emit no stdout, and forward no prompt/tool content.
/// Returns true only when the invocation belongs to this helper protocol.
pub fn run_hook_helper() -> bool {
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() != Some(std::ffi::OsStr::new("--octarium-terminal-hook")) {
        return false;
    }
    let (Some(socket), Some(token)) = (args.next(), args.next()) else {
        return true;
    };
    let mut input = Vec::new();
    let read = std::io::stdin()
        .take(512 * 1024 + 1)
        .read_to_end(&mut input);
    let frame = if read.is_ok() && input.len() <= 512 * 1024 {
        serde_json::from_slice::<serde_json::Value>(&input)
            .ok()
            .map(|value| frame_from_hook(&value, token.to_string_lossy().into_owned()))
    } else {
        None
    };
    let frame = frame.unwrap_or(Frame {
        token: token.to_string_lossy().into_owned(),
        event: "observer.lost".into(),
        ..Default::default()
    });
    if let Ok(mut stream) = UnixStream::connect(socket) {
        let _ = stream.set_write_timeout(Some(Duration::from_millis(100)));
        if let Ok(bytes) = serde_json::to_vec(&frame) {
            let _ = stream.write_all(&bytes);
        }
    }
    true
}

pub(crate) fn frame_from_hook(value: &serde_json::Value, token: String) -> Frame {
    let text = |key| {
        value
            .get(key)
            .and_then(|v| v.as_str())
            .filter(|s| s.len() <= 256)
            .unwrap_or("")
            .to_string()
    };
    Frame {
        name: value.get("session_title").and_then(|title| match title {
            serde_json::Value::String(title) => Some(crate::names::clean(title)),
            serde_json::Value::Null => Some(None),
            _ => None,
        }),
        token,
        event: hook_event(value),
        session: text("session_id"),
        request: request_identity(value),
        seq: None,
        stream: String::new(),
        state: None,
        transcript: value
            .get("transcript_path")
            .and_then(|v| v.as_str())
            .filter(|path| path.len() <= 4096 && Path::new(path).is_absolute())
            .map(std::path::PathBuf::from),
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::net::UnixStream;

    use super::*;

    fn send(path: &Path, bytes: &[u8]) {
        let mut stream = UnixStream::connect(path).unwrap();
        stream.write_all(bytes).unwrap();
    }

    #[test]
    fn accepts_only_authenticated_bounded_frames() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("events");
        let mut receiver =
            Receiver::bind(&path, "secret".into(), TerminalAgentKind::OpenCode).unwrap();
        let frame = Frame {
            token: "secret".into(),
            event: "observer.connected".into(),
            session: String::new(),
            request: String::new(),
            seq: Some(0),
            stream: String::new(),
            state: None,
            transcript: None,
            name: None,
        };
        send(&path, serde_json::to_vec(&frame).unwrap().as_slice());
        assert_eq!(
            receiver.drain(),
            vec![TerminalAgentObservation::Connected { complete: true }]
        );

        let frame = Frame {
            token: "wrong".into(),
            event: "observer.connected".into(),
            session: String::new(),
            request: String::new(),
            seq: Some(1),
            stream: String::new(),
            state: None,
            transcript: None,
            name: None,
        };
        send(&path, serde_json::to_vec(&frame).unwrap().as_slice());
        assert_eq!(receiver.drain(), vec![TerminalAgentObservation::Lost]);
    }

    #[test]
    fn hook_display_name_is_bounded_whitelisted_and_distinguishes_missing_from_clear() {
        for (value, expected) in [
            (serde_json::json!({}), None),
            (serde_json::json!({"session_title":null}), Some(None)),
            (serde_json::json!({"session_title":" \n "}), Some(None)),
            (serde_json::json!({"session_title":42}), None),
            (
                serde_json::json!({"session_title":" Native\n title "}),
                Some(Some("Native title".into())),
            ),
        ] {
            let frame = frame_from_hook(&value, "secret".into());
            let round_trip: Frame =
                serde_json::from_slice(&serde_json::to_vec(&frame).unwrap()).unwrap();
            assert_eq!(round_trip.name, expected);
        }
        let frame = frame_from_hook(
            &serde_json::json!({
                "session_title":"界".repeat(300),"prompt":"private prompt", "tool_input":"private input"
            }),
            "secret".into(),
        );
        assert_eq!(
            frame
                .name
                .as_ref()
                .unwrap()
                .as_ref()
                .unwrap()
                .chars()
                .count(),
            256
        );
        let wire = serde_json::to_string(&frame).unwrap();
        assert!(!wire.contains("private"));
    }

    #[test]
    fn request_identity_prefers_turn_scoped_tool_and_falls_back() {
        let value = serde_json::json!({
            "turn_id": "t1",
            "tool_name": "Bash",
            "tool_use_id": "call-1"
        });
        assert_eq!(request_identity(&value), "t1:Bash");
        let value = serde_json::json!({"tool_name": "Bash", "tool_use_id": "call-1"});
        assert_eq!(request_identity(&value), "Bash");
        let value = serde_json::json!({"tool_use_id": "call-1"});
        assert_eq!(request_identity(&value), "call-1");
        assert_eq!(request_identity(&serde_json::json!({})), "");
    }

    #[test]
    fn hook_idle_evidence_excludes_mid_turn_compaction_and_forks() {
        for source in ["startup", "resume", "clear"] {
            assert_eq!(
                hook_event(&serde_json::json!({"hook_event_name":"SessionStart", "source":source})),
                "SessionReady"
            );
        }
        for source in ["compact", "fork", "unknown"] {
            assert_eq!(
                hook_event(&serde_json::json!({"hook_event_name":"SessionStart", "source":source})),
                "SessionStart"
            );
        }
        assert_eq!(
            hook_event(
                &serde_json::json!({"hook_event_name":"Notification", "notification_type":"idle_prompt"})
            ),
            "NotificationIdle"
        );
    }

    #[test]
    fn oversized_frames_are_lost() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("events");
        let mut receiver =
            Receiver::bind(&path, "secret".into(), TerminalAgentKind::ClaudeCode).unwrap();
        let mut stream = UnixStream::connect(&path).unwrap();
        let writer = std::thread::spawn(move || {
            let _ = stream.write_all(&vec![b'x'; 8193]);
        });
        let result = receiver.drain();
        writer.join().unwrap();
        assert_eq!(result, vec![TerminalAgentObservation::Lost]);
    }
}
