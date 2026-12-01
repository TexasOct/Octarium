use std::{cell::RefCell, rc::Rc};

use nsh_core::element::reactive::Runtime;
use octarium_domain::settings::locale::SupportedLocale;
use octarium_i18n::I18n;

use super::*;

fn fixture(
    label: Option<FileTabLabel>,
    connected: bool,
    commit: Option<CommitRename>,
) -> FileTab<'static> {
    // Leaked on purpose: the tab borrows its label and signal, as it does in
    // the App; the guard still leaves the graph when this function returns.
    let runtime: &'static Runtime = Box::leak(Box::new(Runtime::default()));
    let _entered = runtime.enter();
    let copy = signal_with(
        Rc::new(RefCell::new(I18n::new(SupportedLocale::EnUs))),
        SignalEquals::Never,
    );
    let file = Box::leak(Box::new(WorkspaceFileId::new("src/main.rs").unwrap()));
    let label = Box::leak(Box::new(label.unwrap_or_else(|| FileTabLabel {
        name: "main.rs".into(),
        directory: "src".into(),
        dirty: false,
    })));
    FileTab {
        file,
        label: Some(&*label),
        connected,
        copy: Some(copy.read_only()),
        commit_rename: commit,
    }
}

#[test]
fn a_connected_file_asks_for_a_save_decision() {
    let tab = fixture(None, true, None);
    assert!(matches!(tab.close_kind(), CloseKind::Decide(_)));
    assert_eq!(tab.title(), "main.rs");
    assert_eq!(tab.close_title(), "main.rs");
    assert!(!tab.dirty());
}

#[test]
fn an_unsaved_buffer_of_a_disconnected_lane_asks_to_confirm() {
    let tab = fixture(
        Some(FileTabLabel {
            name: "main.rs".into(),
            directory: "src".into(),
            dirty: true,
        }),
        false,
        None,
    );
    let kind = tab.close_kind();
    assert!(matches!(kind, CloseKind::Confirm(_)));
    assert_eq!(kind.prompt().unwrap().icon, "file-text");
    assert!(tab.dirty());
}

#[test]
fn a_clean_file_closes_directly() {
    let tab = fixture(None, false, None);
    assert_eq!(tab.close_kind(), CloseKind::Direct);
}

#[test]
fn rename_validation_reuses_the_tree_rules_and_refuses_the_same_name() {
    let tab = fixture(None, false, None);
    assert_eq!(tab.validate(""), Err(RenameError::Empty));
    assert_eq!(tab.validate("main.rs"), Err(RenameError::Duplicate));
    assert_eq!(tab.validate("a/b.rs"), Err(RenameError::Invalid));
    let too_long = "x".repeat(256);
    assert_eq!(tab.validate(&too_long), Err(RenameError::TooLong));
    assert_eq!(tab.validate("lib.rs"), Ok(()));
}

#[test]
fn rename_commit_uses_the_injected_tree_mutation() {
    let called = Rc::new(RefCell::new(Vec::new()));
    let sink = called.clone();
    let commit: CommitRename = Rc::new(move |candidate| {
        sink.borrow_mut().push(candidate.to_owned());
        Ok(())
    });
    let tab = fixture(None, false, Some(commit));
    tab.commit("lib.rs").unwrap();
    assert_eq!(*called.borrow(), ["lib.rs"]);

    let tab = fixture(None, false, None);
    assert!(tab.commit("lib.rs").is_err());
}
