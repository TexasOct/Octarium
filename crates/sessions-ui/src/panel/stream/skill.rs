//! User display projection, shared by settled, live and direct row rendering.
use super::presentation::{ProseBlock, prose_blocks};
use crate::domain::session::message::ContentBlock;

pub(in crate::panel) fn user_prose_blocks(blocks: &[ContentBlock]) -> Vec<ProseBlock> {
    let mut projected = prose_blocks(blocks);
    for block in &mut projected {
        if block.image.is_none()
            && let Some(text) = &mut block.text
        {
            *text = minipi_domain::display::user_text(text).into_owned().into();
            block.literal_json = serde_json::from_str::<serde_json::Value>(text).is_ok();
        }
    }
    projected
}
