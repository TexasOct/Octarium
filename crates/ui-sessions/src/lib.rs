//! Client-side session values that survive the renderer removal.
//!
//! Compiled surface:
//!
//! - [`controller::typed_client`]: exact `octarium_api` command/result pairs and receipt
//!   correlation for one session runtime.
//! - [`resource`]: retained session resource state (phase, model, drafts, transcript read, usage)
//!   with no renderer type.
//! - [`input_policy`]: does this draft slot/mode have a delivery path under the observed
//!   capabilities, and which error message applies.
//!
//! The retained views and the GPUI-bound `SessionController` are reference-only;
//! they are listed in `controller.rs` and under `reference/`.
use octarium_domain as domain;
use octarium_i18n as i18n;
#[cfg(test)]
use octarium_pi as pi;
#[cfg(test)]
pub(crate) use octarium_test_support as test_support;
pub(crate) use octarium_ui_message::transcript_input;

// The controller is the crate's neutral API, but its only consumer today is the
// reference-only Sessions view plus the step-5 test host, so several internals are
// unconstructed until the NSH sessions slice wires it. Remove this allow once the
// neutral tests (design §2.3 step 5) or the NSH panel consume it.
#[allow(
    dead_code,
    reason = "consumed by the reference-only Sessions view until NSH wires the session panel"
)]
pub mod controller;
pub use controller::ObservationRefreshReceipt;
pub mod host;
pub mod input_policy;
pub mod resource;

#[cfg(test)]
mod test_host;
