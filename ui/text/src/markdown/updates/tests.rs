//! Toolkit-free semantic assertions retained from the original renderer tests.
use std::sync::Arc;

use ::markdown::mdast::Node;

use super::*;

#[test]
fn stable_and_equal_buffers_skip_definition_work() {
    let source = SharedString::from("[中文][r]\r\n\r\n[r]: https://one.example\r\n");
    let mut updates = DocumentUpdates::new(source.clone());
    let identity = updates.definitions.clone();
    for _ in 0..8 {
        let update = updates.update(source.clone());
        assert!(!update.compared && !update.changed);
    }
    let equal = SharedString::from(source.to_string());
    assert_ne!(source.as_ptr(), equal.as_ptr());
    let update = updates.update(equal.clone());
    assert!(update.compared && !update.changed);
    assert!(!updates.update(equal.clone()).compared);
    assert_eq!(updates.source.as_ptr(), equal.as_ptr());
    assert_eq!(updates.definition_parses, 1);
    assert_eq!(updates.source_updates, 0);
    assert_eq!(updates.definition_revision, 0);
    assert!(Arc::ptr_eq(&identity, &updates.definitions));
}

#[test]
fn cumulative_definitions_complete_change_and_retire_exactly() {
    let initial = "[中文][r]\r\n\r\n[r]: <https://one.example";
    let mut updates = DocumentUpdates::new(initial.into());
    let identity = updates.definitions.clone();
    assert_eq!(updates.definitions.lock().unwrap().values().count(), 0);
    let complete = format!("{initial}>\r\n");
    assert!(updates.update(complete.clone().into()).changed);
    let first = updates.definitions.lock().unwrap().clone();
    assert_eq!(first.values().next().unwrap(), "[r]: <https://one.example>");
    assert_eq!(updates.definition_revision, 1);
    let appended = format!("{complete}\r\nnew [中文][r]");
    updates.update(appended.clone().into());
    assert_eq!(*updates.definitions.lock().unwrap(), first);
    assert_eq!(updates.definition_revision, 1);
    let changed = appended.replace("one.example", "two.example");
    updates.update(changed.clone().into());
    assert_eq!(updates.definition_revision, 2);
    assert!(
        updates
            .definitions
            .lock()
            .unwrap()
            .values()
            .next()
            .unwrap()
            .contains("two.example")
    );
    updates.update("[中文][r]".into());
    assert_eq!(updates.definitions.lock().unwrap().values().count(), 0);
    assert_eq!(updates.definition_revision, 3);
    assert_eq!(updates.definition_parses, 5);
    assert!(Arc::ptr_eq(&identity, &updates.definitions));
}

#[test]
fn complete_source_parser_sees_new_reference_nodes() {
    fn references(node: &Node) -> usize {
        usize::from(matches!(node, Node::LinkReference(_)))
            + node
                .children()
                .map_or(0, |children| children.iter().map(references).sum())
    }
    let initial = "[old][r]\n\n[r]: https://target.example\n\ncommitted paragraph";
    let mut updates = DocumentUpdates::new(initial.into());
    let append = "\n\nnew [中文][r]";
    let complete = format!("{initial}{append}");
    updates.update(complete.clone().into());
    assert_eq!(updates.source.as_ref(), complete);
    assert_eq!(
        references(
            &::markdown::to_mdast(&updates.source, &::markdown::ParseOptions::gfm()).unwrap()
        ),
        2
    );
    assert_eq!(
        references(&::markdown::to_mdast(append, &::markdown::ParseOptions::gfm()).unwrap()),
        0
    );
}
