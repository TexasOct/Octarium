use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use anyhow::Result;

use super::{CHANNEL_CAPACITY, RuntimeEventKind, RuntimeSupervisor};
use crate::{domain::SessionId, pi::protocol::DecodedRecord};

impl RuntimeSupervisor {
    pub(crate) fn confirm_native_start(
        &mut self,
        id: &SessionId,
        generation: u64,
        resume: Option<&Path>,
    ) -> Result<octarium_agent_protocol::NativeSessionIdentity> {
        if let Some(native) = self.native_sessions.get(&(id.clone(), generation)) {
            return Ok(native.clone());
        }
        let request = self.send_command(id, serde_json::json!({"type":"get_state"}))?;
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                anyhow::bail!("Pi native identity handshake timed out");
            }
            let event = self
                .event_rx
                .recv_timeout(remaining)
                .map_err(|error| anyhow::anyhow!("Pi identity handshake: {error}"))?;
            if event.session_id == *id
                && event.generation == generation
                && let RuntimeEventKind::Record(DecodedRecord::Response(response)) = &event.kind
                && response.id.as_deref() == Some(request.as_str())
                && response
                    .command
                    .as_deref()
                    .is_none_or(|command| command == "get_state")
            {
                self.pending.remove(&(id.clone(), request));
                if !response.success {
                    anyhow::bail!("Pi rejected native identity handshake");
                }
                let data = response
                    .data
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("Pi get_state omitted identity"))?;
                let native_id = data["sessionId"]
                    .as_str()
                    .filter(|value| {
                        !value.is_empty()
                            && value.len() <= 512
                            && !value.chars().any(char::is_control)
                    })
                    .ok_or_else(|| anyhow::anyhow!("Pi get_state returned invalid sessionId"))?;
                let path = data["sessionFile"]
                    .as_str()
                    .map(PathBuf::from)
                    .filter(|path| path.is_absolute())
                    .ok_or_else(|| anyhow::anyhow!("Pi get_state returned invalid sessionFile"))?;
                if let Some(resume) = resume {
                    let expected = crate::pi::history::index::session_file_identity(resume)?;
                    if expected.as_ref().map(|id| id.0.as_str()) != Some(native_id)
                        || std::fs::canonicalize(resume)? != std::fs::canonicalize(&path)?
                    {
                        anyhow::bail!("Pi resumed a different native session");
                    }
                }
                let native = octarium_agent_protocol::NativeSessionIdentity::new(
                    SessionId(native_id.into()),
                    octarium_agent_protocol::NativeSessionRef::file(path),
                );
                self.native_sessions.retain(|(session, _), _| session != id);
                self.native_sessions
                    .insert((id.clone(), generation), native.clone());
                return Ok(native);
            }
            let exited = event.session_id == *id
                && event.generation == generation
                && matches!(event.kind, RuntimeEventKind::Exited { .. });
            self.deferred_events.push_back(event);
            if exited {
                anyhow::bail!("Pi exited before native identity confirmation");
            }
            if self.deferred_events.len() >= CHANNEL_CAPACITY {
                anyhow::bail!("Pi native identity handshake event capacity exceeded");
            }
        }
    }
}
