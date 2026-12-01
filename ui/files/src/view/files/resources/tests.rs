use std::cell::RefCell;

use super::{super::tests::model, *};

#[test]
fn captured_directory_expands_never_collapses_and_lexical_symlink_paths_copy() {
    let mut model = model();
    model.files.workspace_root = Some("/observed/root".into());
    let scope = model.files.scope.clone().unwrap();
    let row = &mut model.files.tree.as_mut().unwrap().children[0];
    row.expanded = true;
    row.is_symlink = true;
    let target = ResourceTarget::new(scope.clone(), row);
    let effects = Rc::new(RefCell::new(Vec::new()));
    let intents = effects.clone();
    let submit: Submit = Rc::new(move |intent| {
        intents.borrow_mut().push(intent);
        Ok(())
    });
    let open: Open = Rc::new(|_, _| panic!("directory must not open an editor"));
    let copied = RefCell::new(Vec::new());
    let clipboard = |text| copied.borrow_mut().push(text);
    for action in [Action::Open, Action::Absolute, Action::Relative] {
        invoke(Some(&target), action, &model, &submit, &open, &clipboard).unwrap();
    }
    assert_eq!(*copied.borrow(), ["/observed/root/src", "src"]);
    assert!(matches!(effects.borrow()[0].action, FilesAction::Expand));
    assert_eq!(effects.borrow()[0].key, target.key);
    model.files.tree.as_mut().unwrap().children[0].is_symlink = false;
    assert_eq!(
        reason(Some(&target), Action::Open, &model, false),
        Some(MessageId::FileResourceStale)
    );
}

#[test]
fn exact_target_fences_connection_request_workspace_scope_visibility_and_ime() {
    let model = model();
    let scope = model.files.scope.clone().unwrap();
    let target = ResourceTarget::new(scope, &model.files.tree.as_ref().unwrap().children[0]);
    assert!(target.present(&model));
    type Mutation = Box<dyn Fn(&mut super::super::tests::Model)>;
    let mutations: Vec<Mutation> = vec![
        Box::new(|m| m.connected = false),
        Box::new(|m| m.composing = true),
        Box::new(|m| m.request += 1),
        Box::new(|m| m.selected = None),
        Box::new(|m| m.files.scope.as_mut().unwrap().incarnation += 1),
        Box::new(|m| m.files.tree.as_mut().unwrap().children.clear()),
        Box::new(|m| m.files.tree.as_mut().unwrap().children[0].kind = TreeProjectionKind::File),
        Box::new(|m| m.files.tree.as_mut().unwrap().children[0].path = crate::FilesTreePath::Root),
    ];
    for mutate in mutations {
        let mut stale = model.clone();
        mutate(&mut stale);
        for action in [Action::Open, Action::Absolute, Action::Relative] {
            assert_eq!(
                reason(Some(&target), action, &stale, false),
                Some(MessageId::FileResourceStale)
            );
            let submit: Submit = Rc::new(|_| panic!("stale intent"));
            let open: Open = Rc::new(|_, _| panic!("stale open"));
            assert!(
                invoke(Some(&target), action, &stale, &submit, &open, &|_| panic!(
                    "stale copy"
                ))
                .is_err()
            );
        }
    }
}

#[test]
fn root_relative_dot_and_absolute_requires_typed_root_not_display_name() {
    let mut model = model();
    let target = ResourceTarget::new(
        model.files.scope.clone().unwrap(),
        model.files.tree.as_ref().unwrap(),
    );
    assert_eq!(path_text(&target, Action::Relative, &model).unwrap(), ".");
    model.files.tree.as_mut().unwrap().name = "/misleading/display".into();
    assert_eq!(
        reason(Some(&target), Action::Absolute, &model, false),
        Some(MessageId::FileResourceRootUnavailable)
    );
    model.files.workspace_root = Some("/typed/root".into());
    assert_eq!(
        path_text(&target, Action::Absolute, &model).unwrap(),
        "/typed/root/"
    );
}

#[cfg(unix)]
#[test]
fn non_utf8_absolute_root_refuses_without_replacement_encoding() {
    use std::os::unix::ffi::OsStringExt;
    let mut model = model();
    model.files.workspace_root = Some(std::ffi::OsString::from_vec(b"/bad/\xff".to_vec()).into());
    let target = ResourceTarget::new(
        model.files.scope.clone().unwrap(),
        &model.files.tree.as_ref().unwrap().children[0],
    );
    assert_eq!(
        reason(Some(&target), Action::Absolute, &model, false),
        Some(MessageId::FileResourcePathEncoding)
    );
    assert_eq!(path_text(&target, Action::Relative, &model).unwrap(), "src");
}

#[test]
fn inactive_file_open_uses_captured_lexical_file_not_editor_or_parent() {
    let mut model = model();
    let scope = model.files.scope.clone().unwrap();
    let row = &mut model.files.tree.as_mut().unwrap().children[0];
    row.kind = TreeProjectionKind::File;
    row.path = crate::FilesTreePath::entry("link/file.rs").unwrap();
    row.key = crate::TreeProjectionKey::Node(row.path.clone());
    row.is_symlink = true;
    let target = ResourceTarget::new(scope.clone(), row);
    model.active_file =
        Some(octarium_domain::workspace::WorkspaceFileId::new("different.rs").unwrap());
    let opened = Rc::new(RefCell::new(Vec::new()));
    let sink = opened.clone();
    let open: Open = Rc::new(move |scope, file| {
        sink.borrow_mut().push((scope, file));
        Ok(())
    });
    let submit: Submit = Rc::new(|_| panic!("file must not submit tree intent"));
    invoke(Some(&target), Action::Open, &model, &submit, &open, &|_| {
        panic!("open must not copy")
    })
    .unwrap();
    assert_eq!(opened.borrow()[0].0, scope);
    assert_eq!(
        opened.borrow()[0].1.as_path(),
        std::path::Path::new("link/file.rs")
    );
    assert_eq!(
        target.create_target().parent_relative().as_deref(),
        Some("link")
    );
}

#[test]
fn inventory_labels_and_precise_unsupported_reasons_exist_in_every_locale() {
    use octarium_domain::settings::locale::SupportedLocale;
    let model = model();
    for locale in [SupportedLocale::EnUs, SupportedLocale::ZhCn] {
        let mut copy = octarium_i18n::I18n::new(locale);
        for action in Action::ALL {
            assert!(!copy.tr(action.label(), &[]).is_empty());
        }
        for action in [Action::Rename, Action::Delete, Action::Copy, Action::Paste] {
            let id = reason(None, action, &model, false).unwrap();
            let text = copy.tr(id, &[]);
            assert!(!text.is_empty() && text != id.key());
        }
    }
}

#[test]
fn rename_and_delete_require_mutators_and_non_root_targets() {
    let model = model();
    let scope = model.files.scope.clone().unwrap();
    let root = model.files.tree.as_ref().unwrap();
    let root_target = ResourceTarget::new(scope.clone(), root);
    let child_target = ResourceTarget::new(scope, &root.children[0]);
    for action in [Action::Rename, Action::Delete] {
        assert_eq!(
            reason(Some(&root_target), action, &model, true),
            Some(MessageId::FileResourceStale)
        );
        assert_eq!(reason(Some(&child_target), action, &model, true), None);
    }
}
