//! Typed UI-port fixtures; canonical Backend policy remains tested by Desktop.
use crate::client::{
    DraftCapture, DraftPersisted, EditorEffect, EditorRead, EditorStatus, FileIntent, FileJob,
    FilePolicy, Wake,
};
use crate::client::{DraftDeliveryScope, DraftRestoreTicket, RestoredText};
use crate::editor::batch::{DraftBatch, RetainedEditor};
use gpui_kit::{
    AppContext as _, Context, Entity, IntoElement, Render, TestAppContext, Window, div,
};
use minipi_domain::workspace::{WorkspaceFileId, WorkspaceId};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

#[derive(Default)]
struct Control {
    saving: AtomicBool,
    fail_persist: AtomicBool,
    fail_ack: AtomicBool,
    materialized: AtomicUsize,
    acknowledged: AtomicUsize,
}
struct Policy {
    control: Arc<Control>,
    draft: bool,
    workspace: WorkspaceId,
    file: WorkspaceFileId,
}
struct Capture {
    control: Arc<Control>,
    workspace: WorkspaceId,
    file: WorkspaceFileId,
    revision: u64,
}
impl DraftCapture for Capture {
    fn workspace(&self) -> &WorkspaceId {
        &self.workspace
    }
    fn file(&self) -> &WorkspaceFileId {
        &self.file
    }
    fn edit_revision(&self) -> u64 {
        self.revision
    }
    fn persist(self: Box<Self>) -> Result<DraftPersisted, String> {
        if self.control.fail_persist.load(Ordering::SeqCst) {
            return Err("fixture persist refused".into());
        }
        Ok(DraftPersisted {
            workspace: self.workspace,
            file: self.file,
            edit_revision: self.revision,
        })
    }
}
impl FilePolicy for Policy {
    fn read(&self) -> EditorRead {
        EditorRead {
            status: if self.control.saving.load(Ordering::SeqCst) {
                EditorStatus::Saving
            } else {
                EditorStatus::Clean
            },
            dirty: false,
            draft_revision: None,
            baseline: None,
            pending_save: None,
        }
    }
    fn set_wake(&mut self, _: Wake) {}
    fn observe_dirty(&mut self, _: bool, _: u64) {}
    fn command(
        &mut self,
        _: FileIntent,
        _: &mut dyn FnMut() -> String,
    ) -> Result<Vec<EditorEffect>, String> {
        Ok(Vec::new())
    }
    fn take_jobs(&mut self) -> Vec<Box<dyn FileJob>> {
        Vec::new()
    }
    fn poll_one(&mut self, _: bool) -> Option<Vec<EditorEffect>> {
        None
    }
    fn capture(
        &self,
        revision: u64,
        text: &mut dyn FnMut() -> String,
    ) -> Result<Option<Box<dyn DraftCapture>>, String> {
        if !self.draft {
            return Ok(None);
        }
        let _ = text();
        self.control.materialized.fetch_add(1, Ordering::SeqCst);
        Ok(Some(Box::new(Capture {
            control: self.control.clone(),
            workspace: self.workspace.clone(),
            file: self.file.clone(),
            revision,
        })))
    }
    fn acknowledge_capture(&mut self, _: &DraftPersisted, _: u64) -> Result<(), String> {
        if self.control.fail_ack.load(Ordering::SeqCst) {
            return Err("fixture ack refused".into());
        }
        self.control.acknowledged.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
    fn restore(
        &mut self,
        ticket: Box<dyn DraftRestoreTicket>,
        _: u64,
    ) -> Result<RestoredText, String> {
        Ok(RestoredText {
            text: "restored Ω\n".into(),
            edit_revision: ticket.revision(),
            draft_revision: ticket.revision(),
        })
    }
}
struct Ticket {
    scope: DraftDeliveryScope,
    workspace: WorkspaceId,
    file: WorkspaceFileId,
}
impl DraftRestoreTicket for Ticket {
    fn origin(&self) -> &DraftDeliveryScope {
        &self.scope
    }
    fn delivery_id(&self) -> u64 {
        1
    }
    fn workspace(&self) -> &WorkspaceId {
        &self.workspace
    }
    fn file(&self) -> &WorkspaceFileId {
        &self.file
    }
    fn revision(&self) -> u64 {
        41
    }
}
struct Harness {
    resources: Vec<Entity<RetainedEditor>>,
}
impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

#[gpui_kit::test]
fn real_retained_batch_refusals_preserve_every_pump_and_success_stops_all(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let controls: Vec<_> = (0..3).map(|_| Arc::new(Control::default())).collect();
    let workspace = WorkspaceId::new();
    let (harness, cx) = cx.add_window_view(|window, cx| Harness {
        resources: controls
            .iter()
            .enumerate()
            .map(|(index, control)| {
                cx.new(|cx| {
                    RetainedEditor::new(
                        Box::new(Policy {
                            control: control.clone(),
                            draft: index == 1,
                            workspace: workspace.clone(),
                            file: WorkspaceFileId::new(format!("{index}.txt")).unwrap(),
                        }),
                        window,
                        cx,
                    )
                })
            })
            .collect(),
    });
    let resources = harness.read_with(cx, |h, _| h.resources.clone());
    let pair = &resources[..2];
    let running = |cx: &gpui_kit::App| assert!(pair.iter().all(|e| e.read(cx).pump.is_some()));
    let capture = |cx: &gpui_kit::App| DraftBatch::capture(pair, cx).unwrap();
    harness.update_in(cx, |_, _, cx| {
        assert!(DraftBatch::capture(&[resources[0].clone(), resources[0].clone()], cx).is_err());
        let (batch, _) = capture(cx);
        assert!(
            batch
                .preflight(&[resources[1].clone(), resources[0].clone()], cx)
                .is_ok()
        );
        for current in [
            vec![resources[0].clone()],
            resources.clone(),
            vec![resources[0].clone(), resources[2].clone()],
            vec![resources[0].clone(), resources[0].clone()],
        ] {
            assert!(batch.preflight(&current, cx).is_err());
        }
        assert_eq!(controls[0].materialized.load(Ordering::SeqCst), 0);
        controls[0].saving.store(true, Ordering::SeqCst);
        assert!(batch.preflight(pair, cx).is_err());
        assert!(DraftBatch::capture(pair, cx).is_err());
        controls[0].saving.store(false, Ordering::SeqCst);
        resources[0].update(cx, |e, _| e.edit_revision += 1);
        assert!(batch.preflight(pair, cx).is_err());
        running(cx);
        let (batch, _) = capture(cx);
        assert!(batch.release(pair, Vec::new(), cx).is_err());
        running(cx);
        let (batch, job) = capture(cx);
        let mut receipts = job.run().unwrap();
        receipts[0].edit_revision += 1;
        assert!(batch.release(pair, receipts, cx).is_err());
        running(cx);
        controls[1].fail_persist.store(true, Ordering::SeqCst);
        let (_, job) = capture(cx);
        assert!(job.run().is_err());
        running(cx);
        controls[1].fail_persist.store(false, Ordering::SeqCst);
        controls[1].fail_ack.store(true, Ordering::SeqCst);
        let (batch, job) = capture(cx);
        assert!(batch.release(pair, job.run().unwrap(), cx).is_err());
        running(cx);
        controls[1].fail_ack.store(false, Ordering::SeqCst);
        let (batch, job) = capture(cx);
        batch.release(pair, job.run().unwrap(), cx).unwrap();
        assert_eq!(controls[1].acknowledged.load(Ordering::SeqCst), 1);
        assert!(pair.iter().all(|e| e.read(cx).pump.is_none()));
    });
}

#[gpui_kit::test]
fn restore_reuses_existing_editor_and_programmatic_text_does_not_advance_revision(
    cx: &mut TestAppContext,
) {
    use gpui_kit::Focusable as _;
    cx.update(gpui_kit::init);
    let workspace = WorkspaceId::new();
    let file = WorkspaceFileId::new("existing.txt").unwrap();
    let (harness, cx) = cx.add_window_view(|window, cx| Harness {
        resources: vec![cx.new(|cx| {
            RetainedEditor::new(
                Box::new(Policy {
                    control: Arc::new(Control::default()),
                    draft: false,
                    workspace: workspace.clone(),
                    file: file.clone(),
                }),
                window,
                cx,
            )
        })],
    });
    let resource = harness.read_with(cx, |h, _| h.resources[0].clone());
    let (editor_id, focus) = resource.update_in(cx, |resource, window, cx| {
        resource.install_text("old\n".into(), window, cx);
        let editor = resource.editor().unwrap().clone();
        editor.update(cx, |editor, cx| editor.focus(window, cx));
        let focus = editor.read(cx).focus_handle(cx);
        (editor.entity_id(), focus)
    });
    resource.update_in(cx, |resource, window, cx| {
        resource
            .restore(
                Box::new(Ticket {
                    scope: DraftDeliveryScope::new(),
                    workspace,
                    file,
                }),
                1,
                window,
                cx,
            )
            .unwrap()
    });
    // Separate application round allows queued toolkit notifications to settle.
    resource.update_in(cx, |resource, window, cx| {
        assert_eq!(resource.editor().unwrap().entity_id(), editor_id);
        assert_eq!(
            resource.editor().unwrap().read(cx).text().to_string(),
            "restored Ω\n"
        );
        assert_eq!(resource.edit_revision(), 41);
        assert!(focus.is_focused(window));
    });
}
