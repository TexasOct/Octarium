//! Typed business vocabulary shared by a Octarium client and the local daemon.
//!
//! This crate is the versioned boundary between the process that owns the
//! backend and the process that presents it. It depends on `octarium-api` only to
//! convert: nothing here re-exports a backend trait, a handle, a GPUI type or a
//! transport object.
//!
//! Rules:
//! - Every request, result and event is a tagged enum with owned data. Unknown tags fail
//!   deserialization instead of being ignored.
//! - No `Arc`, `Instant`, `SystemTime`, `PathBuf` or owner token crosses the boundary. Paths are
//!   [`crate::ids::WirePath`], tied to UTF-8 user-visible strings.
//! - Conversions into the API validate. Conversions out of the API are total.
//! - The payload schema travels on every request and on the bootstrap. A peer refuses a schema
//!   outside `MIN_WIRE_SCHEMA_VERSION..=WIRE_SCHEMA_VERSION` instead of guessing; `Hello`/`Ready`
//!   negotiate the highest common schema.
//!
//! The catalog is intentionally a closed list. Adding a variant to
//! `octarium_api::Query`/`Command` does not add it here; the daemon refuses it as
//! unsupported until this crate and its conversions learn it.
//!
//! Every business domain is addressable by its own module
//! (`catalog`, `conversation`, `subagents`, `lifecycle`, `session`, `files`,
//! `git`, `pty`, `registry`, `workspace_provisioning`, `clock`, `error`, `ids`). Only the schema
//! entry points live at the crate root; consumers name the owning module so a flat
//! vocabulary cannot silently grow back.

pub mod catalog;
pub mod clock;
pub mod conversation;
pub mod error;
pub mod file_create;
pub mod files;
pub mod git;
pub mod ids;
pub mod lifecycle;
mod numeric_map;
pub mod pty;
pub mod registry;
pub mod session;
pub mod subagents;
pub mod workspace_naming;
pub mod workspace_provisioning;

use error::{WireBackendError, WireErrorCode};

/// Lowest payload schema this build can decode.
///
/// Schema 20 additionally requires captured service/opening session rename fences,
/// exact workspace naming and file-create receipt contracts. Schema 19 carries service-persisted
/// read state and mark-read commands; schema 18 carries typed canonical entry classification with
/// history metadata; schema 17 added field-level conversation patches with an exact
/// timeline tail anchor. Earlier peers are refused rather than receiving
/// unnamed fields. Keep the paired client/daemon upgrade explicit.
pub const MIN_WIRE_SCHEMA_VERSION: u32 = 21;

/// Highest payload schema this build can decode.
///
/// Version 21 streams count-bounded history pages without an object byte cap.
/// Version 20 adds the fenced pre-runtime session Agent switch.
/// Integrated schema 21 also carries the fenced workspace naming and Files operations.
/// Version 19 adds typed service-persisted session read state and its command.
/// Version 18 preserves typed canonical entry classification in entry metadata.
/// Version 17 patches conversation fields independently and lets the timeline
/// extend only the exactly delivered tail.
/// Version 15 adds explicit windowed subscriptions and history coverage.
/// Version 14 adds bounded read-only history page queries/results.
/// Version 13 separates settings, slash inventory and history event payloads.
pub const WIRE_SCHEMA_VERSION: u32 = 21;

/// Whether this build accepts `schema` as a payload schema.
pub const fn schema_is_supported(schema: u32) -> bool {
    schema >= MIN_WIRE_SCHEMA_VERSION && schema <= WIRE_SCHEMA_VERSION
}

/// Refuse a schema outside this build's window before decoding the payload.
pub fn check_schema(schema: u32) -> Result<(), WireBackendError> {
    if schema_is_supported(schema) {
        Ok(())
    } else {
        Err(WireBackendError::new(
            WireErrorCode::Unsupported,
            format!(
                "wire schema {schema} is not supported; this build speaks \
                 {MIN_WIRE_SCHEMA_VERSION}..={WIRE_SCHEMA_VERSION}"
            ),
        ))
    }
}

/// A request whose schema a peer must recognize before interpreting it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WireEnvelope<T> {
    pub schema: u32,
    pub request: T,
}

impl<T> WireEnvelope<T> {
    pub fn new(request: T) -> Self {
        Self {
            schema: WIRE_SCHEMA_VERSION,
            request,
        }
    }

    /// Refuse a schema this build does not speak before decoding the payload.
    pub fn check_schema(&self) -> Result<(), WireBackendError> {
        check_schema(self.schema)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::WireCapabilities;

    #[test]
    fn schema_window_accepts_its_bounds_and_refuses_adjacent() {
        assert!(schema_is_supported(MIN_WIRE_SCHEMA_VERSION));
        assert!(schema_is_supported(WIRE_SCHEMA_VERSION));
        assert!(!schema_is_supported(MIN_WIRE_SCHEMA_VERSION - 1));
        assert!(!schema_is_supported(WIRE_SCHEMA_VERSION + 1));

        assert!(check_schema(MIN_WIRE_SCHEMA_VERSION).is_ok());
        assert!(check_schema(WIRE_SCHEMA_VERSION).is_ok());
        assert_eq!(
            check_schema(WIRE_SCHEMA_VERSION + 1)
                .expect_err("future schema")
                .code,
            WireErrorCode::Unsupported
        );
    }

    #[test]
    fn schema_window_refuses_older_peers() {
        assert_eq!((MIN_WIRE_SCHEMA_VERSION, WIRE_SCHEMA_VERSION), (21, 21));
        for previous in [14, 15, 16, 17, 18, 19, 20] {
            assert_eq!(
                check_schema(previous).unwrap_err().code,
                WireErrorCode::Unsupported
            );
        }
        assert!(check_schema(21).is_ok());
    }

    #[test]
    fn capabilities_round_trip_the_schema_window() {
        let capabilities = WireCapabilities::catalog();
        assert_eq!(capabilities.wire_schema_min, MIN_WIRE_SCHEMA_VERSION);
        assert_eq!(capabilities.wire_schema_max, WIRE_SCHEMA_VERSION);

        let value = serde_json::to_value(&capabilities).expect("serialize capabilities");
        let decoded: WireCapabilities =
            serde_json::from_value(value).expect("deserialize capabilities");
        assert_eq!(decoded, capabilities);
    }
}
