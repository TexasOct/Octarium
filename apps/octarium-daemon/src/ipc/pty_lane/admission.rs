//! Local-token admission for a dedicated PTY output lane.
//! The driver receives only the redeemed lease, never credentials or Bind bytes.
use std::sync::Arc;

use anyhow::{Result, anyhow};
use octarium_protocol::{OutputErrorCode, OutputMessage};
use octarium_transport::{FrameLane, Transport};

use crate::backend::state::pty_output::{OutputLease, OutputRegistry};

#[cfg(test)]
mod tests;

/// Authenticate before redeeming the one-shot grant. A refusal is written and
/// the lane cancelled here, including when writing the refusal itself fails.
pub(super) fn accept(
    lane: &mut FrameLane,
    first: &[u8],
    expected: &str,
    outputs: &OutputRegistry,
) -> Result<Option<Arc<OutputLease>>> {
    let code = match authorize(first, expected, outputs) {
        Ok(lease) => return Ok(Some(lease)),
        Err(code) => code,
    };
    crate::logging::output_refused(code);
    let result = OutputMessage::Error(code)
        .encode()
        .map_err(|_| anyhow!("invalid PTY output refusal"))
        .and_then(|frame| lane.send(&frame).map_err(Into::into));
    let _ = lane.shutdown();
    result.map(|()| None)
}

fn authorize(
    first: &[u8],
    expected: &str,
    outputs: &OutputRegistry,
) -> Result<Arc<OutputLease>, OutputErrorCode> {
    let OutputMessage::Bind { grant, credential } =
        OutputMessage::decode(first).map_err(|_| OutputErrorCode::InvalidMessage)?
    else {
        return Err(OutputErrorCode::InvalidMessage);
    };
    let credential = std::str::from_utf8(&credential).map_err(|_| OutputErrorCode::Unauthorized)?;
    crate::ipc::auth::authorize(expected, Some(credential))
        .map_err(|_| OutputErrorCode::Unauthorized)?;
    outputs.redeem(&grant)
}
