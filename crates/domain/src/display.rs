//! Display-only extraction of Pi's generated leading skill invocation.
use std::borrow::Cow;

/// Preserve ordinary prose verbatim; only recognize the producer's complete wrapper.
/// The original prompt remains authoritative for provider delivery and source Copy.
pub fn user_text(text: &str) -> Cow<'_, str> {
    match skill_invocation(text) {
        Some((name, suffix)) if suffix.trim().is_empty() => Cow::Owned(format!("/skill:{name}")),
        Some((_, suffix)) => Cow::Borrowed(suffix),
        None => Cow::Borrowed(text),
    }
}

fn skill_invocation(text: &str) -> Option<(&str, &str)> {
    // Pi 1.4.0 expands one command only, with literal attributes and a baseDir
    // preamble. Never scan prose/fences or recursively interpret skill examples.
    let rest = text.strip_prefix("<skill name=\"")?;
    let (name, rest) = rest.split_once("\" location=\"")?;
    if name.is_empty()
        || !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
    {
        return None;
    }
    let (location, rest) = rest.split_once("\">\n")?;
    if !location.ends_with(".md") {
        return None;
    }
    // Pi also loads direct root .md files; baseDir is dirname(filePath),
    // including "/" for a skill file directly beneath the filesystem root.
    let (parent, _) = location.rsplit_once('/')?;
    let base = if parent.is_empty() { "/" } else { parent };
    if !location.starts_with('/') || location.contains(['<', '>', '"', '\n', '\r']) {
        return None;
    }
    let body = rest.strip_prefix(&format!("References are relative to {base}.\n\n"))?;
    let (body, tail) = body.split_once("\n</skill>")?;
    if body.contains("<skill") || body.contains("</skill>") {
        return None;
    }
    let suffix = if tail.is_empty() {
        ""
    } else {
        tail.strip_prefix("\n\n")?
    };
    Some((name, suffix))
}

#[cfg(test)]
mod tests {
    use super::*;
    const WRAPPER: &str = "<skill name=\"design\" location=\"/tmp/skills/design.md\">\nReferences are relative to /tmp/skills.\n\n# Design\nExact **bytes** 🦀\n</skill>";

    #[test]
    fn generated_skill_empty_body_hides_wrapper_in_display_and_titles() {
        use crate::session::message::{ContentBlock, MessageRole, NormalizedMessage};
        let wrapper = "<skill name=\"empty\" location=\"/tmp/skills/empty.md\">\nReferences are relative to /tmp/skills.\n\n\n</skill>";
        for (raw, expected) in [
            (wrapper.to_owned(), "/skill:empty"),
            (format!("{wrapper}\n\nActual request"), "Actual request"),
        ] {
            assert_eq!(user_text(&raw), expected);
            assert_eq!(crate::session::catalog::display_title(&raw), expected);
            let message = NormalizedMessage::new(
                MessageRole::User,
                vec![ContentBlock::Text(raw.clone())],
                serde_json::json!({"text": raw, "content": raw}),
            );
            assert_eq!(
                crate::session::catalog::first_user_display_title(&message).as_deref(),
                Some(expected)
            );
            assert_eq!(message.raw["text"], raw);
        }
    }

    #[test]
    fn generated_skill_display_hides_payload_and_preserves_suffix() {
        assert_eq!(user_text(WRAPPER), "/skill:design");
        let raw = format!("{WRAPPER}\n\nPlease design this.\n");
        assert_eq!(user_text(&raw), "Please design this.\n");
        assert_eq!(
            crate::session::catalog::display_title(&raw),
            "Please design this."
        );
        let root = WRAPPER
            .replace("/tmp/skills/design.md", "/design.md")
            .replace("relative to /tmp/skills.", "relative to /.");
        assert_eq!(user_text(&root), "/skill:design");
        let large = WRAPPER.replace("# Design", &"injected body\n".repeat(10_000));
        assert_eq!(user_text(&large), "/skill:design");
        assert_eq!(
            crate::session::catalog::display_title(&large),
            "/skill:design"
        );
    }

    #[test]
    fn generated_skill_examples_and_malformed_wrappers_remain_prose() {
        for input in [
            format!("Example:\n{WRAPPER}"),
            format!("```xml\n{WRAPPER}\n```"),
            WRAPPER.replace("<skill", "&lt;skill"),
            WRAPPER.replace("</skill>", ""),
            WRAPPER.replace("# Design", "<skill name=\"nested\">"),
            WRAPPER.replace("References are relative to", "References:"),
            format!("{WRAPPER}trailing"),
            WRAPPER.replace("design.md", "example.xml"),
        ] {
            assert_eq!(user_text(&input), input);
        }
    }

    #[test]
    fn generated_skill_mixed_blocks_sanitize_once_without_reinterpreting_suffix() {
        use crate::session::message::{ContentBlock, MessageRole, NormalizedMessage};
        let suffix_example = format!("{WRAPPER}\n\n{WRAPPER}");
        let message = NormalizedMessage::new(
            MessageRole::User,
            vec![
                ContentBlock::Text(suffix_example),
                ContentBlock::Text("additional request".into()),
            ],
            serde_json::json!({"content":[]}),
        );
        let expected = format!("{WRAPPER} additional request").replace('\n', " ");
        assert_eq!(
            crate::session::catalog::first_user_display_title(&message).unwrap(),
            expected
        );
    }

    #[test]
    fn generated_skill_title_projection_preserves_normalized_and_provider_source() {
        use crate::session::message::{ContentBlock, MessageRole, NormalizedMessage};
        let input = format!("{WRAPPER}\n\nActual request");
        let raw = serde_json::json!({"role":"user","content":[{"type":"text","text":input}]});
        let before = serde_json::to_vec(&raw).unwrap();
        let message = NormalizedMessage::new(
            MessageRole::User,
            vec![ContentBlock::Text(input.clone())],
            raw,
        );
        assert_eq!(
            crate::session::catalog::first_user_display_title(&message).as_deref(),
            Some("Actual request")
        );
        assert_eq!(message.blocks, vec![ContentBlock::Text(input)]);
        assert_eq!(serde_json::to_vec(&message.raw).unwrap(), before);
    }
}
