//! Owner-only loopback TLS settings and local certificate enrollment.
use serde::{Deserialize, Serialize};

use crate::ids::WireServiceId;

pub const OPERATION_LOCAL_TLS_SETTINGS: &str = "host.local_tls_settings";
pub const OPERATION_LOCAL_TLS_ENROLL: &str = "host.local_tls_enroll";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WireLocalTlsSettings {
    pub schema: u32,
    pub service: WireServiceId,
    /// None reads the live setting; Some requests a state change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WireLocalTlsStatus {
    pub schema: u32,
    pub enabled: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WireLocalTlsEnroll {
    pub schema: u32,
    pub service: WireServiceId,
    pub csr: Vec<u8>,
}

/// Only public certificate material crosses the already authenticated Unix lane.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WireLocalTlsEnrollment {
    pub schema: u32,
    pub port: u16,
    pub server_cert: Vec<u8>,
    pub client_cert: Vec<u8>,
}
