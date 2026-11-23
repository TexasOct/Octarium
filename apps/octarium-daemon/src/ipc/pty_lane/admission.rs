//! Local-token admission for a dedicated PTY output lane.
//! The driver receives only the redeemed lease, never credentials or Bind bytes.
use std::sync::Arc;

use anyhow::{Result, anyhow};
use octarium_protocol::{OutputErrorCode, OutputMessage};
use octarium_transport::FRAME_WRITE_TIMEOUT;

use crate::{
    backend::state::pty_output::{OutputLease, OutputRegistry},
    ipc::unix::UnixHalf,
};

#[cfg(test)]
mod tests;

/// Authenticate before redeeming the one-shot grant. The caller owns socket
/// cancellation, including when a refusal cannot be written.
pub(super) async fn accept(
    writer: &mut UnixHalf,
    first: &[u8],
    expected: &str,
    outputs: &OutputRegistry,
) -> Result<Option<Arc<OutputLease>>> {
    let code = match authorize(first, expected, outputs) {
        Ok(lease) => return Ok(Some(lease)),
        Err(code) => code,
    };
    crate::logging::output_refused(code);
    let frame = OutputMessage::Error(code)
        .encode()
        .map_err(|_| anyhow!("invalid PTY output refusal"))?;
    writer.send(&frame, FRAME_WRITE_TIMEOUT).await?;
    Ok(None)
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
