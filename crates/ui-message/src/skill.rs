//! User display projection, shared by settled, live and direct row rendering.
use super::presentation::{ProseBlock, prose_blocks};
use crate::domain::session::message::ContentBlock;

pub(crate) fn user_prose_blocks(blocks: &[ContentBlock], command: Option<&str>) -> Vec<ProseBlock> {
    let mut projected = prose_blocks(blocks);
    for block in &mut projected {
        if block.image.is_none()
            && let Some(text) = &mut block.text
        {
            *text = octarium_domain::display::user_text(text).into_owned().into();
            block.literal_json = serde_json::from_str::<serde_json::Value>(text).is_ok();
        }
    }
    if let Some(command) = command {
        // The client-recorded command is ordinary message text, in front of the
        // expansion Pi persisted. It never becomes Markdown structure.
        match projected
            .iter_mut()
            .find(|block| block.image.is_none() && block.text.is_some())
        {
            Some(block) => {
                let body = block.text.as_deref().unwrap_or_default();
                block.literal_json = false;
                block.text = Some(
                    if body.trim().is_empty() {
                        command.to_owned()
                    } else {
                        format!("{command}\n\n{body}")
                    }
                    .into(),
                );
            }
            None => projected.insert(
                0,
                ProseBlock {
                    markdown_context: None,
                    document: Default::default(),
                    literal_json: false,
                    text: Some(command.into()),
                    image: None,
                },
            ),
        }
    }
    projected
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(blocks: &[ContentBlock], command: Option<&str>) -> Vec<String> {
        user_prose_blocks(blocks, command)
            .into_iter()
            .filter_map(|block| block.text.map(|text| text.to_string()))
            .collect()
    }

    #[test]
    fn submitted_command_is_ordinary_text_before_the_persisted_expansion() {
        let body = ContentBlock::Text("# Start Session\n\nInitialize the session.".into());
        assert_eq!(
            texts(std::slice::from_ref(&body), Some("/trellis-start")),
            vec!["/trellis-start\n\n# Start Session\n\nInitialize the session."]
        );
        // A command that expanded to nothing still renders its own row text.
        assert_eq!(
            texts(&[ContentBlock::Text(String::new())], Some("/compact")),
            vec!["/compact"]
        );
        // Ordinary prompts and skills keep their existing projection.
        assert_eq!(
            texts(std::slice::from_ref(&body), None),
            vec!["# Start Session\n\nInitialize the session."]
        );
    }

    #[test]
    fn command_prefix_keeps_literal_json_off_and_survives_image_only_rows() {
        let projected = user_prose_blocks(
            &[ContentBlock::Text("{\"pattern\":\"literal\"}".into())],
            Some("/trellis-start"),
        );
        assert!(!projected[0].literal_json);
        assert_eq!(
            projected[0].text.as_deref(),
            Some("/trellis-start\n\n{\"pattern\":\"literal\"}")
        );

        let projected = user_prose_blocks(
            &[ContentBlock::Image {
                mime_type: Some("image/png".into()),
                data: None,
            }],
            Some("/compact"),
        );
        assert!(
            projected[0]
                .text
                .as_deref()
                .is_some_and(|text| text.starts_with("/compact")),
            "an image row still shows the command text: {:?}",
            projected[0].text
        );
    }
}
