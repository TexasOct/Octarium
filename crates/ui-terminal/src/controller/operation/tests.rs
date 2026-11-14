use super::*;

fn id() -> OperationId {
    OperationId {
        mount: 9,
        generation: 2,
        epoch: 7,
        sequence: 13,
    }
}

#[test]
fn finish_delivers_exact_original_id_once() {
    let (completion, result) = Completion::channel(id());
    completion.finish(Ok(()));
    let receipt = result.recv().unwrap();
    assert_eq!(receipt.id, id());
    assert_eq!(receipt.result, Ok(()));
    assert!(result.recv().is_err());
}

#[test]
fn dropped_completion_is_unknown_not_replayable_success() {
    let (completion, result) = Completion::channel(id());
    drop(completion);
    let receipt = result.recv().unwrap();
    assert_eq!(receipt.id, id());
    assert_eq!(
        receipt.result,
        Err(
            "Terminal operation outcome is unknown: worker exited before completion; do not replay"
                .into()
        )
    );
    assert!(result.recv().is_err());
}
