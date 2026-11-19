//! Window-facing handles for the first-send attempt and project-settings
//! discovery. The UI imports these instead of reaching into `runtime`.
pub(crate) use crate::runtime::{
    DraftSettingsReceipt, DraftSettingsResult,
    provisioning::{ProvisioningFailure, ProvisioningObserver, ProvisioningReport, provision},
};
