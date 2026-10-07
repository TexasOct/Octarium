mod decode;
mod event;
mod rpc;
mod settings;
use crate::domain::session::event::SessionEvent;
pub use crate::domain::session::message::{
    ContentBlock, ExtensionMethod, ExtensionNotificationLevel, ExtensionRequest, MessageDelta,
    MessageRole, MessageVisibility, NormalizedMessage,
};
pub use crate::pi::activity::{adapt_custom_message, adapt_tool_result};
pub use decode::{decode_record, normalize_message};
pub use event::PiEvent;
pub use rpc::{DecodedRecord, FrameResult, JsonlDecoder, MAX_RPC_RECORD_BYTES, RpcResponse};
pub use settings::{
    AvailableModel, ModelIdentity, SelectionSnapshot, ThinkingLevel, decode_levels, decode_model,
    decode_models, decode_selection,
};

impl From<PiEvent> for SessionEvent {
    fn from(event: PiEvent) -> Self {
        event::into_session_event(event)
    }
}

#[cfg(test)]
mod tests;
