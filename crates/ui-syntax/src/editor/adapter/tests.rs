use super::*;
#[test]
fn real_reply_cancels_stale_closed_and_replacement_owners_and_disconnects_on_drop() {
    let registry = ResourceRegistry::bundled().unwrap();
    let owner = PathBuf::from("/delivery.rs");
    let old = EditorSyntax::new(
        registry.clone(),
        owner.clone(),
        "source.rust".into(),
        Default::default(),
    );
    let replacement = EditorSyntax::new(
        registry.clone(),
        owner.clone(),
        "source.rust".into(),
        Default::default(),
    );
    let parsed = parse(
        Rope::from("fn main() {}"),
        "source.rust".into(),
        registry.snapshot(),
        None,
        || true,
    )
    .unwrap()
    .unwrap()
    .display
    .clone();
    assert!(!parsed.runs(&(0..12)).is_empty());
    let make = || {
        let (sender, receiver) = mpsc::channel();
        let state = old.state.lock().unwrap();
        (
            SyntaxReply {
                owner: owner.clone(),
                revision: state.revision,
                incarnation: state.incarnation,
                state: old.state.clone(),
                sender,
                result: Ok(Some(parsed.clone())),
            },
            receiver,
        )
    };
    let (stale, receiver) = make();
    old.state.lock().unwrap().revision += 1;
    stale.complete();
    assert!(receiver.recv().unwrap().unwrap().is_none());
    let (closed, receiver) = make();
    old.close();
    closed.complete();
    assert!(receiver.recv().unwrap().unwrap().is_none());
    assert!(replacement.alive());
    assert!(replacement.cache().is_none());
    let (dropped, receiver) = make();
    drop(dropped);
    assert!(receiver.recv().is_err());
    replacement.close();
}
