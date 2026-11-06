use octarium_domain::session::subagents::SessionLiveness;
use serde::Deserialize;
use serde_json::Value;

use super::PiEvent;

pub(super) const STATUS_KEY: &str = "octarium-session-liveness";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LivenessWire {
    kind: String,
    version: u32,
    session_id: String,
    active: bool,
    subagents_registered: bool,
}

pub(super) fn decode_status(text: Option<&str>, raw: Value) -> PiEvent {
    let parsed = text.filter(|text| text.len() <= 4096).and_then(|text| {
        serde_json::from_str::<LivenessWire>(text)
            .ok()
            .filter(|wire| {
                wire.kind == "octarium.session-liveness"
                    && wire.version == 1
                    && !wire.session_id.is_empty()
                    && wire.session_id.len() <= 512
                    && !wire.session_id.chars().any(char::is_control)
            })
    });
    let Some(wire) = parsed else {
        return PiEvent::Unknown(raw);
    };
    PiEvent::SessionLiveness {
        session_id: wire.session_id,
        value: SessionLiveness {
            active: wire.active,
            subagents_registered: wire.subagents_registered,
        },
        raw,
    }
}

#[cfg(test)]
mod tests;
