use super::*;

#[test]
fn actual_file_activation_opens_workspace_editor_without_a_selected_session() {
    let mut ui = Mounted::new();
    ui.update(|model| {
        model.update(|model| {
            let item = &mut model.files.tree.as_mut().unwrap().children[0];
            item.name = "notes.rs".into();
            item.kind = TreeProjectionKind::File;
        })
    });
    let target = ui.target("Open file src");
    ui.press(target);
    OPENED.with(|opened| {
        let opened = opened.borrow();
        assert_eq!(opened.len(), 1);
        assert_eq!(opened[0].1.as_path(), std::path::Path::new("src"));
        assert_eq!(opened[0].0.request, 1);
    });
    // A stale node callback cannot retarget a file into a new workspace scope.
    ui.update(|model| model.update(|model| model.files.scope.as_mut().unwrap().incarnation += 1));
    let _ = ui
        .core
        .component_event(target, EventKind::Press, &EventPayload::None);
    OPENED.with(|opened| assert_eq!(opened.borrow().len(), 1));
}
