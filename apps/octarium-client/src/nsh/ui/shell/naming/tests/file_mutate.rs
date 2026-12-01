use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use octarium_protocol::Outcome;
use octarium_ui_files::{
    FilesTreePath, TreeProjectionItem, TreeProjectionKey, TreeProjectionKind,
    view::files::ResourceTarget,
};
use octarium_wire::{
    WIRE_SCHEMA_VERSION,
    files::{
        OPERATION_FILE_ACCESS, WireFileAccess, WireFileFailure, WireFileOperation, WireFileReply,
        WireFileValue,
    },
    ids::WirePath,
};

use super::*;
use crate::runtime::files::create::tests::{
    Harness as FilesHarness, MountedHarness, peer as files_peer,
};

thread_local! {
    static CONFIG: RefCell<Option<(Connection, crate::nsh::window::model::Model)>> = const { RefCell::new(None) };
}

fn root_key() -> TreeProjectionKey {
    TreeProjectionKey::Node(FilesTreePath::Root)
}

#[component]
fn MutateFixture() -> impl IntoElement {
    let _occlusion = octarium_ui_theme::occlusion::Occlusion::install();
    let (connection, model) = CONFIG.with(|s| s.borrow_mut().take().unwrap());
    let state = ViewState::fixture(connection);
    state.model.set(model);
    STATE.with(|s| *s.borrow_mut() = Some(state.clone()));
    let copy = signal_with(
        Rc::new(RefCell::new(I18n::new(SupportedLocale::EnUs))),
        SignalEquals::Never,
    );
    let rename_trigger = element_ref();
    let delete_trigger = element_ref();
    let rename_state = state.clone();
    let delete_state = state.clone();
    let drive = state.clone();
    provide_context(state.files_mutate_callbacks());
    provide_context(inline_file_create(state.clone(), copy.read_only()));
    provide_context(inline_file_rename(state.clone(), copy.read_only()));
    view()
        .flex_col()
        .w_full()
        .h_full()
        .child(
            nsh_base::button()
                .accessibility_label("Drive naming")
                .on_press(move || ACTION.with(|s| s.borrow_mut().take().unwrap())(drive.clone())),
        )
        .child(
            nsh_base::button()
                .element_ref(&rename_trigger)
                .accessibility_label("Begin file rename")
                .on_press(move || {
                    let target = file_target(&rename_state);
                    rename_state
                        .begin_file_rename(target, rename_trigger)
                        .unwrap();
                }),
        )
        .child(
            nsh_base::button()
                .element_ref(&delete_trigger)
                .accessibility_label("Begin file delete")
                .on_press(move || {
                    let target = file_target(&delete_state);
                    delete_state
                        .begin_file_delete(target, delete_trigger)
                        .unwrap();
                }),
        )
        .child(octarium_ui_files::view::files::files_panel(
            state.model,
            Rc::new(|_| Ok(())),
            Rc::new(|_, _| Ok(())),
            state.files_create_callback(),
            computed(|| true),
            copy.read_only(),
        ))
        .child(file_mutation_dialogs(state, copy.read_only()))
}

fn mutate_ui(h: FilesHarness) -> (MenuHarness, MountedHarness) {
    let mut model = h.model();
    let child_path = FilesTreePath::entry("notes.txt").unwrap();
    let child = TreeProjectionItem {
        key: TreeProjectionKey::Node(child_path.clone()),
        path: child_path,
        name: "notes.txt".into(),
        kind: TreeProjectionKind::File,
        is_symlink: false,
        expanded: false,
        children: vec![],
    };
    model.files.tree = Some(TreeProjectionItem {
        key: root_key(),
        path: FilesTreePath::Root,
        name: "captured root".into(),
        kind: TreeProjectionKind::Directory,
        is_symlink: false,
        expanded: true,
        children: vec![child],
    });
    let (connection, h) = h.detach();
    CONFIG.with(|s| *s.borrow_mut() = Some((connection, model.into())));
    let mut ui = MenuHarness::new(&Root::new::<MutateFixture>(|| ()), 420.0, 700.0);
    ui.core
        .set_task_runtime(crate::async_runtime::runtime().clone());
    ui.settle();
    (ui, h)
}

fn pump_until(
    ui: &mut MenuHarness,
    h: &mut MountedHarness,
    predicate: impl Fn(&MenuHarness) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        h.pump();
        ui.core.run_component_tasks();
        ui.settle();
        run(ui, |state| state.poll_connection());
        if predicate(ui) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "mutation dialog did not settle: {:?}",
            ui.texts.values().collect::<Vec<_>>()
        );
        thread::yield_now();
    }
}

fn file_target(state: &ViewState) -> ResourceTarget {
    state.model.with_untracked(|m| {
        let scope = m.files.scope.clone().unwrap();
        let child = m.files.tree.as_ref().unwrap().children[0].clone();
        ResourceTarget {
            scope,
            key: child.key,
            path: child.path,
            kind: child.kind,
            is_symlink: child.is_symlink,
        }
    })
}

#[test]
fn file_rename_and_delete_dialogs_execute_wire_operations_and_surface_errors() {
    let renames = Arc::new(AtomicUsize::new(0));
    let deletes = Arc::new(AtomicUsize::new(0));
    let rename_count = renames.clone();
    let delete_count = deletes.clone();
    let peer = files_peer(Arc::default(), move |request| {
        if request.name.as_str() != OPERATION_FILE_ACCESS {
            return None;
        }
        let access: WireFileAccess = serde_json::from_value(request.arguments.clone()).unwrap();
        let outcome = match access.operation {
            WireFileOperation::Rename { path, new_name } => {
                assert_eq!(path.to_path_buf(), Path::new("notes.txt"));
                assert_eq!(new_name, "renamed.txt");
                rename_count.fetch_add(1, Ordering::SeqCst);
                Ok(WireFileValue::Renamed {
                    path: WirePath::new("renamed.txt").unwrap(),
                })
            }
            WireFileOperation::Delete { path } => {
                assert_eq!(path.to_path_buf(), Path::new("notes.txt"));
                let attempt = delete_count.fetch_add(1, Ordering::SeqCst);
                if attempt == 0 {
                    Err(WireFileFailure::WriteFailed {
                        detail: "permission denied fixture".into(),
                    })
                } else {
                    Ok(WireFileValue::Deleted)
                }
            }
            _ => return None,
        };
        Some(Outcome::Completed {
            body: serde_json::to_value(WireFileReply {
                schema: WIRE_SCHEMA_VERSION,
                workspace: access.workspace,
                outcome,
            })
            .unwrap(),
        })
    });

    let mut h = FilesHarness::new();
    h.install(&peer);
    let (mut ui, mut h) = mutate_ui(h);

    // 1. Open inline rename on the `notes.txt` row: no modal opens, stem is pre-selected,
    // typing `renamed.txt` and confirming executes `WireFileOperation::Rename` and closes inline input.
    ui.press("Begin file rename");
    assert!(ui.modals.is_empty(), "file rename must render inline on row, not as a modal");
    let input = *ui.inputs.keys().next().unwrap();
    assert!(
        ui.selections.contains(&(input, 0, 5)),
        "expected stem selection (0, 5) on notes.txt, got: {:?}",
        ui.selections
    );
    assert!(ui.core.component_event(
        input,
        EventKind::ChangeText,
        &EventPayload::Text {
            text: "renamed.txt".into(),
            count: 0,
        },
    ));
    ui.settle();
    ui.press("Save");
    pump_until(&mut ui, &mut h, |ui| ui.inputs.is_empty());
    assert_eq!(renames.load(Ordering::SeqCst), 1);

    // 2. Open delete dialog: first failure stays open showing error, second succeeds.
    ui.press("Begin file delete");
    assert!(ui.texts.values().any(|t| t.contains("notes.txt")));
    let press_delete = |ui: &mut MenuHarness| {
        let button = ui.test_ids["file-delete-confirm"];
        ui.focus(button);
        assert!(
            ui.core
                .component_event(button, EventKind::Press, &EventPayload::None)
        );
        ui.settle();
    };
    press_delete(&mut ui);
    pump_until(&mut ui, &mut h, |ui| {
        ui.texts.values().any(|t| t.contains("Delete failed:"))
    });
    press_delete(&mut ui);
    pump_until(&mut ui, &mut h, |ui| !ui.has_test_id("file-delete-dialog"));
    assert_eq!(deletes.load(Ordering::SeqCst), 2);
}
