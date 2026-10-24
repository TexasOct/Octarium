//! Retained request identity for immutable document payloads.
use super::*;

#[test]
fn retained_request_clones_share_identity_but_new_requests_do_not() {
    let source: SharedString = "source with trailing  \n".into();
    let request = TextDocument::new("payload-1-0", source.clone());
    let retained = request.clone();
    assert!(request.same_document(&retained));
    assert_eq!(retained.key(), "payload-1-0");
    assert_eq!(retained.source(), &source);
    assert!(!request.same_document(&TextDocument::new("payload-1-0", source)));
}
