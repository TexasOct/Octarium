//! Original UI inventory assertions now exercise the canonical matcher.
use crate::sessions::AcceptedPrompt;
use minipi_domain::session::DraftMode;

// Adapt the original payload-return fixture to the production predicate. No
// second inventory validation algorithm lives in the test adapter.
fn returned_payloads(
    ledger: &[AcceptedPrompt],
    steering: &[String],
    follow: &[String],
) -> Option<Vec<AcceptedPrompt>> {
    let queued = ledger.iter().filter(|p| p.queued);
    super::inventory_matches_payloads(queued, steering, follow).then(|| {
        [DraftMode::Steer, DraftMode::FollowUp]
            .into_iter()
            .flat_map(|slot| ledger.iter().filter(move |p| p.queued && p.slot == slot))
            .cloned()
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::returned_payloads;
    use crate::sessions::AcceptedPrompt;
    use minipi_domain::session::{DraftMode, PromptImage};

    #[test]
    fn duplicate_captions_keep_request_and_image_identity() {
        let a = AcceptedPrompt {
            request_id: "a".into(),
            text: " same \n".into(),
            images: vec![PromptImage {
                mime_type: "image/png".into(),
                data: "YWJj".into(),
                display_name: None,
            }],
            slot: DraftMode::FollowUp,
            queued: true,
        };
        let b = AcceptedPrompt {
            request_id: "b".into(),
            images: vec![],
            ..a.clone()
        };
        let ps = returned_payloads(
            &[a.clone(), b.clone()],
            &[],
            &["same".into(), "same".into()],
        )
        .unwrap();
        assert_eq!(ps, vec![a, b.clone()]);
        let ps = returned_payloads(std::slice::from_ref(&b), &[], &["same".into()]).unwrap();
        assert_eq!(ps, vec![b]);
        assert!(!ps.iter().any(|p| p.request_id == "a"));
    }

    #[test]
    fn foreign_or_incomplete_return_cannot_authorize_item_mutation() {
        assert!(returned_payloads(&[], &["foreign".into()], &[]).is_none());
        let p = AcceptedPrompt {
            request_id: "a".into(),
            text: "exact".into(),
            images: vec![],
            slot: DraftMode::Steer,
            queued: true,
        };
        assert!(returned_payloads(std::slice::from_ref(&p), &[], &[]).is_none());
        assert!(returned_payloads(&[p], &["different".into()], &[]).is_none());
    }
}
