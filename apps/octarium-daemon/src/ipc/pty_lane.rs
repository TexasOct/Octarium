//! Dedicated PTY binary output lane: one-shot Bind admission and credit-based streaming pump.
use std::sync::Arc;

use anyhow::Result;
use octarium_transport::FrameLane;

use crate::backend::state::DaemonState;

mod admission;
mod pump;

/// Authenticate a dedicated PTY output lane from its opening `OutputBind` frame
/// and pump output/input frames until closed or revoked.
pub(crate) fn serve(
    mut lane: FrameLane,
    first_frame: &[u8],
    expected_token: &str,
    state: Arc<DaemonState>,
) -> Result<()> {
    let Some(lease) = admission::accept(&mut lane, first_frame, expected_token, &state.outputs)?
    else {
        return Ok(());
    };
    pump::serve(lane, lease, state)
}
