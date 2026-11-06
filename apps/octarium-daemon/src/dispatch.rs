//! Named operation dispatch.
//!
//! The daemon answers the operations it serves and refuses the rest by name, so
//! a client learns what is missing instead of waiting for a frame that never
//! arrives. Operation payloads stay schema-owned: this module only routes.
use octarium_protocol::{
    BackendInfo, ErrorBody, OPERATION_BACKEND_INFO, OperationRequest, OperationResult, Outcome,
};

/// Answer one request against the backend this process owns.
pub fn answer(backend: &BackendInfo, request: &OperationRequest) -> OperationResult {
    match request.name.as_str() {
        OPERATION_BACKEND_INFO => match serde_json::to_value(backend) {
            Ok(body) => OperationResult::new(request.id.clone(), Outcome::completed(body)),
            Err(error) => OperationResult::new(
                request.id.clone(),
                Outcome::failed(ErrorBody::new("encode_failed", error.to_string())),
            ),
        },
        name => OperationResult::new(
            request.id.clone(),
            Outcome::failed(ErrorBody::new(
                "unsupported_operation",
                format!("this backend does not serve {name}"),
            )),
        ),
    }
}
