//! Adapter-supplied content admission, shared by imports and prompt submission.
//! Framing costs are a budget metric, not a wire schema. Each adapter must test
//! this metric against its actual serializer and retain final wire validation.
use super::PromptImage;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PromptContentBudget {
    pub max_bytes: usize,
    pub text_overhead: usize,
    pub image_overhead: usize,
}

impl PromptContentBudget {
    /// Overheads include sequence framing and separators. String contents use
    /// compact JSON escaping, without their enclosing quotes.
    pub const fn new(max_bytes: usize, text_overhead: usize, image_overhead: usize) -> Self {
        Self {
            max_bytes,
            text_overhead,
            image_overhead,
        }
    }

    pub fn content_bytes(&self, text: &str, images: &[PromptImage]) -> usize {
        images.iter().fold(
            self.text_overhead
                .saturating_add(escaped_bytes(text.trim())),
            |bytes, image| {
                bytes
                    .saturating_add(self.image_overhead)
                    .saturating_add(escaped_bytes(&image.mime_type))
                    .saturating_add(escaped_bytes(&image.data))
            },
        )
    }
}

fn escaped_bytes(value: &str) -> usize {
    value.bytes().fold(0usize, |size, byte| {
        size.saturating_add(match byte {
            b'"' | b'\\' | b'\x08' | b'\x0c' | b'\n' | b'\r' | b'\t' => 2,
            0..=0x1f => 6,
            _ => 1,
        })
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PromptInputPolicy {
    pub images: bool,
    pub budget: Option<PromptContentBudget>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PromptInputError {
    ImagesUnsupported,
    ContentTooLarge,
    DiscoveryRequired,
    CommandTargetInvalid,
    CommandTargetUnsupported,
    CommandUnavailable,
}

impl PromptInputPolicy {
    pub const fn new(images: bool, budget: Option<PromptContentBudget>) -> Self {
        Self { images, budget }
    }

    pub fn validate(&self, text: &str, images: &[PromptImage]) -> Result<(), PromptInputError> {
        if !images.is_empty() && !self.images {
            return Err(PromptInputError::ImagesUnsupported);
        }
        if self
            .budget
            .is_some_and(|budget| budget.content_bytes(text, images) > budget.max_bytes)
        {
            return Err(PromptInputError::ContentTooLarge);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accounting_uses_utf8_json_escaping_and_every_image_occurrence() {
        let image = PromptImage {
            mime_type: "image/png".into(),
            data: "YQ==".into(),
            display_name: Some("not sent".into()),
        };
        let budget = PromptContentBudget::new(1000, 27, 41);
        assert_eq!(
            budget.content_bytes(" \n你\"\\\t\0 \n", &[]),
            27 + 3 + 2 + 2 + 2 + 6
        );
        assert_eq!(
            budget.content_bytes("", &[image.clone(), image]),
            27 + 2 * (41 + 9 + 4)
        );
    }

    #[test]
    fn boundaries_and_unsupported_content_are_exact() {
        let policy = PromptInputPolicy::new(true, Some(PromptContentBudget::new(30, 27, 41)));
        assert_eq!(policy.validate("ab", &[]), Ok(()));
        assert_eq!(policy.validate("abc", &[]), Ok(()));
        assert_eq!(
            policy.validate("abcd", &[]),
            Err(PromptInputError::ContentTooLarge)
        );
        let image = PromptImage {
            mime_type: "image/png".into(),
            data: "".into(),
            display_name: None,
        };
        assert_eq!(
            PromptInputPolicy::new(false, None).validate("", &[image]),
            Err(PromptInputError::ImagesUnsupported)
        );
    }
}
