//! One retained window form. The runtime owns the grant and original operation;
//! this owner only confirms the already-captured lexical parent, never a replacement path.
pub(super) mod receipts;

use octarium_api::{
    BackendError, ErrorCode,
    files::operations::{FileCreateObservation, FileOperationAuthority, FileOperationStatus},
};
use octarium_ui_files::{
    TreeProjectionKey,
    browser::FilesScope,
    view::{
        files::{CreateTarget, FileCreateKind},
        new_file::{NewFilePhase, RefreshCreatedDirectory, can_confirm, can_edit},
    },
};
use octarium_ui_theme::style::ColorRole;

use super::super::*;
use crate::runtime::files::create::{
    Capture, RootTicket,
    coordinator::{PreparationPhase, Progress},
};

#[derive(Clone, PartialEq, Eq, Default)]
pub(crate) struct Report {
    phase: Option<PreparationPhase>,
    authority: Option<FileOperationAuthority>,
    until: Option<std::time::Instant>,
    error: Option<BackendError>,
    pub(crate) execution: Option<Progress>,
}
#[derive(Clone)]
pub(in crate::nsh::window) struct Fields {
    value: Signal<String>,
    composing: Signal<bool>,
    visible: Signal<bool>,
    report: Signal<Report>,
    receipts: Signal<receipts::Receipts>,
    query: receipts::Query,
    confirming: Signal<bool>,
    receipt_view: Signal<bool>,
    /// Cleanup must not read signals after their reactive owner is disposed.
    custody: Rc<std::cell::RefCell<Option<RootTicket>>>,
}
impl Fields {
    pub(in crate::nsh::window) fn new() -> Self {
        let custody = Rc::new(std::cell::RefCell::new(None::<RootTicket>));
        let cleanup_custody = custody.clone();
        cleanup(move || {
            if let Some(ticket) = cleanup_custody.borrow_mut().take() {
                ticket.withdraw();
            }
        });
        Self {
            value: signal(String::new()),
            composing: signal(false),
            visible: signal(false),
            report: signal(Report::default()),
            receipts: signal(receipts::Receipts::default()),
            query: Rc::new(std::cell::RefCell::new(None)),
            confirming: signal(false),
            receipt_view: signal(false),
            custody,
        }
    }
    fn open(
        &self,
        capture: Capture,
        target: CreateTarget,
        parent_key: octarium_ui_files::TreeProjectionKey,
        trigger: ElementRef,
        ticket: RootTicket,
    ) -> Naming {
        self.value.set(String::new());
        self.composing.set(false);
        self.visible.set(true);
        self.report.set(Report::default());
        self.receipts.set(receipts::Receipts::default());
        self.query.borrow_mut().take();
        self.confirming.set(false);
        self.receipt_view.set(false);
        *self.custody.borrow_mut() = Some(ticket.clone());
        Naming {
            token: Rc::new(()),
            refresh: Rc::new(RefreshCreatedDirectory::new(
                capture.scope.clone(),
                parent_key.clone(),
            )),
            capture,
            target,
            parent_key,
            restore_focus: Rc::new(move || {
                trigger.focus();
            }),
            ticket,
            value: self.value,
            composing: self.composing,
            visible: self.visible,
            report: self.report,
            receipts: self.receipts,
            query: self.query.clone(),
            confirming: self.confirming,
            receipt_view: self.receipt_view,
        }
    }
}
#[derive(Clone)]
pub(crate) struct Naming {
    pub(crate) token: Rc<()>,
    capture: Capture,
    target: CreateTarget,
    parent_key: TreeProjectionKey,
    refresh: Rc<RefreshCreatedDirectory>,
    restore_focus: Rc<dyn Fn()>,
    ticket: RootTicket,
    pub(crate) value: Signal<String>,
    pub(crate) composing: Signal<bool>,
    pub(crate) visible: Signal<bool>,
    pub(crate) report: Signal<Report>,
    receipts: Signal<receipts::Receipts>,
    query: receipts::Query,
    confirming: Signal<bool>,
    // Explicitly displaying an original is independent of foreground authority.
    // This is never permission to confirm, recapture, inspect or replay.
    receipt_view: Signal<bool>,
}
impl Naming {
    pub(crate) fn kind(&self) -> FileCreateKind {
        self.target.create_kind
    }

    pub(crate) fn anchor(&self) -> (&FilesScope, &TreeProjectionKey) {
        (&self.capture.scope, &self.parent_key)
    }

    pub(crate) fn editable(&self) -> Memo<bool> {
        let report = self.report;
        let confirming = self.confirming;
        computed(move || {
            !confirming.get()
                && report.with(|r| {
                    matches!(
                        r.phase,
                        None | Some(PreparationPhase::Capturing | PreparationPhase::Ready)
                    )
                })
        })
    }

    pub(crate) fn ready(&self) -> Memo<bool> {
        let report = self.report;
        let confirming = self.confirming;
        computed(move || {
            report.with(|r| {
                let ready_until =
                    if r.phase == Some(PreparationPhase::Ready) && r.authority.is_some() {
                        r.until
                    } else {
                        None
                    };
                can_edit(confirming.get(), ready_until)
            })
        })
    }
    pub(crate) fn status(&self, copy: ShellCopy) -> (String, ColorRole) {
        self.report.with(|report| {
            self.receipt_status(copy, report).unwrap_or_else(|| {
                let phase = match report.phase {
                    Some(PreparationPhase::Ready) => NewFilePhase::Ready,
                    Some(PreparationPhase::Confirming | PreparationPhase::Executing) => {
                        NewFilePhase::Pending
                    }
                    Some(PreparationPhase::Finished) => NewFilePhase::Finished,
                    Some(PreparationPhase::Capturing) | None => NewFilePhase::Capturing,
                };
                self.value
                    .with(|name| phase.status(copy, name, report.error.as_ref()))
            })
        })
    }
}
impl ViewState {
    pub(crate) fn file_name_visible(&self) -> bool {
        self.file_naming
            .with(|f| f.as_ref().is_some_and(|f| f.visible.get()))
    }
    fn file_target_current(&self, capture: &Capture, target: &CreateTarget) -> bool {
        self.model.with(|m| {
            m.connected
                && !m.files_composing
                && m.request == capture.scope.request
                && m.selected.as_ref() == Some(&capture.scope.workspace)
                && m.service.as_ref() == Some(&capture.service)
                && m.files.scope.as_ref() == Some(&capture.scope)
                && (target.create_kind == FileCreateKind::File || m.files.can_create_directory)
                && target.scope == capture.scope
                && m.files
                    .tree
                    .as_ref()
                    .is_some_and(|root| target.matches(root))
        })
    }
    /// Compatibility root seam for internal fixtures.
    #[cfg(test)]
    pub(crate) fn prepare_file_name(
        &self,
        capture: Capture,
        key: TreeProjectionKey,
        trigger: ElementRef,
    ) -> Result<(), BackendError> {
        let target = CreateTarget {
            scope: capture.scope.clone(),
            key,
            path: octarium_ui_files::FilesTreePath::Root,
            kind: octarium_ui_files::TreeProjectionKind::Directory,
            create_kind: FileCreateKind::File,
        };
        self.prepare_file_target(capture, target, trigger)
    }
    pub(crate) fn files_create_callback(&self) -> octarium_ui_files::view::files::Create {
        let state = self.clone();
        Rc::new(move |target, trigger| {
            let service = state
                .model
                .with_untracked(|m| m.service.clone())
                .ok_or_else(|| {
                    octarium_i18n::message::UiText::verbatim("The workspace service is unavailable")
                })?;
            let capture = Capture {
                scope: target.scope.clone(),
                service,
            };
            state
                .prepare_file_target(capture, target, trigger)
                .map_err(|error| octarium_i18n::message::UiText::verbatim(error.to_string()))
        })
    }
    fn prepare_file_target(
        &self,
        capture: Capture,
        target: CreateTarget,
        trigger: ElementRef,
    ) -> Result<(), BackendError> {
        if self.navigation_blocked()
            || self.close_confirmation_open()
            || self.naming.with(|n| n.is_some())
            || self
                .file_naming
                .with(|f| f.as_ref().is_some_and(|f| !f.completed()))
            || !self.file_target_current(&capture, &target)
        {
            return Err(BackendError::new(
                ErrorCode::StaleRevision,
                "The captured file target is unavailable",
            ));
        }
        let connection = self.connection.as_ref().ok_or_else(|| {
            BackendError::new(ErrorCode::WorkerFailed, "The connection is unavailable")
        })?;
        let parent_relative = target.parent_relative().ok_or_else(|| {
            BackendError::new(
                ErrorCode::InvalidInput,
                "The selected target has no lexical parent",
            )
        })?;
        let parent_key = self
            .model
            .with_untracked(|m| {
                fn find(
                    root: &octarium_ui_files::TreeProjectionItem,
                    parent: &str,
                ) -> Option<octarium_ui_files::TreeProjectionKey> {
                    if root.path.as_relative_path() == std::path::Path::new(parent)
                        && matches!(root.kind, octarium_ui_files::TreeProjectionKind::Directory)
                    {
                        return Some(root.key.clone());
                    }
                    root.children.iter().find_map(|child| find(child, parent))
                }
                m.files
                    .tree
                    .as_ref()
                    .and_then(|root| find(root, &parent_relative))
            })
            .ok_or_else(|| {
                BackendError::new(
                    ErrorCode::StaleRevision,
                    "The lexical parent is no longer projected",
                )
            })?;
        let ticket = connection.prepare_file_directory(capture.clone(), parent_relative)?;
        self.dismiss_file_mutation();
        self.file_naming.set(Some(
            self.file_naming_fields
                .open(capture, target, parent_key, trigger, ticket),
        ));
        Ok(())
    }
    pub(crate) fn file_name_is_current(&self, token: &Rc<()>) -> bool {
        self.file_naming.with_untracked(|f| {
            f.as_ref()
                .is_some_and(|f| f.visible.get_untracked() && Rc::ptr_eq(&f.token, token))
        })
    }
    pub(crate) fn submit_inline_file_name(&self) {
        let Some(file) = self.file_naming.get_untracked() else {
            return;
        };
        if !file.visible.get_untracked()
            || !can_confirm(
                file.editable().get_untracked(),
                file.composing.get_untracked(),
                &file.value.get_untracked(),
            )
            || self.navigation_blocked()
        {
            return;
        }
        // Remember this one Enter while the exact directory grant arrives.
        if file
            .report
            .with_untracked(|r| matches!(r.phase, None | Some(PreparationPhase::Capturing)))
        {
            file.confirming.set(true);
        } else {
            self.confirm_file_name();
        }
    }

    pub(crate) fn confirm_file_name(&self) {
        let Some(file) = self.file_naming.get_untracked() else {
            return;
        };
        if !file.visible.get_untracked()
            || self.navigation_blocked()
            || !can_confirm(
                !file.confirming.get_untracked(),
                file.composing.get_untracked(),
                &file.value.get_untracked(),
            )
        {
            return;
        }
        if !self.file_target_current(&file.capture, &file.target) {
            file.ticket.withdraw();
            file.report.update(|r| {
                r.error = Some(BackendError::new(
                    ErrorCode::StaleRevision,
                    "The captured directory changed; dismiss and reopen",
                ))
            });
            return;
        }
        file.confirming.set(true);
        if let Err(error) = file
            .ticket
            .confirm_kind(file.value.get_untracked(), file.kind())
        {
            file.confirming.set(false);
            file.report.update(|r| r.error = Some(error));
        }
    }
    pub(crate) fn dismiss_file_name(&self) {
        let Some(file) = self.file_naming.get_untracked() else {
            return;
        };
        if file.composing.get_untracked() {
            return;
        }
        file.ticket.withdraw();
        file.visible.set(false);
        file.receipt_view.set(false);
        // Hiding an original never cancels it, starts a new form or steals focus
        // after navigation. Polling keeps the retained result independently.
        if self.file_target_current(&file.capture, &file.target)
            && !self.close_confirmation_open()
            && !self.navigation_blocked()
        {
            (file.restore_focus)();
        }
    }
    pub(crate) fn resume_file_name(&self) -> bool {
        let Some(file) = self.file_naming.get_untracked() else {
            return false;
        };
        // An original may still be inspected after navigation. An unsent stale
        // preparation may not reappear over a different foreground target.
        let has_original = file.has_original();
        if !has_original && !self.file_target_current(&file.capture, &file.target) {
            return false;
        }
        if !self.navigation_blocked()
            && !self.close_confirmation_open()
            && !self
                .naming
                .with(|n| n.as_ref().is_some_and(|n| n.visible.get()))
            && !file.visible.get_untracked()
        {
            // Keep the original, not the dismissed presentation's callbacks.
            let mut resumed = file;
            resumed.token = Rc::new(());
            batch(|| {
                self.file_naming.set(Some(resumed.clone()));
                resumed.receipt_view.set(has_original);
                resumed.visible.set(true);
            });
        }
        true
    }
    pub(in crate::nsh::window) fn poll_file_name(&self) {
        let Some(file) = self.file_naming.get_untracked() else {
            return;
        };
        if !self.file_target_current(&file.capture, &file.target) {
            file.ticket.withdraw();
            // Preserve marked text until its native owner ends composition.
            // No focus restoration belongs to this asynchronous invalidation.
            if !file.receipt_view.get_untracked() && !file.composing.get_untracked() {
                file.visible.set(false);
            }
        }
        let next = match file.ticket.progress() {
            Ok(Some(p)) => Report {
                phase: Some(p.phase),
                authority: p.authority,
                until: p.ready_until,
                error: p.error,
                execution: p.execution.map(|t| t.progress()),
            },
            Ok(None) => Report::default(),
            Err(error) => Report {
                phase: Some(PreparationPhase::Finished),
                error: Some(error),
                ..Default::default()
            },
        };
        let became_ready = next.phase == Some(PreparationPhase::Ready)
            && file
                .report
                .with_untracked(|r| matches!(r.phase, None | Some(PreparationPhase::Capturing)));
        let queued_enter = file.confirming.get_untracked();
        if matches!(
            next.phase,
            Some(PreparationPhase::Ready | PreparationPhase::Finished)
        ) {
            file.confirming.set(false);
        }
        file.poll_receipts(next.execution.as_ref());
        file.refresh.after_completion(
            file.completed(),
            |scope| {
                self.model.with_untracked(|m| {
                    m.connected
                        && m.request == scope.request
                        && m.selected.as_ref() == Some(&scope.workspace)
                        && m.files.scope.as_ref() == Some(scope)
                })
            },
            |intent| {
                if let Some(connection) = &self.connection {
                    let _ = connection.files(intent);
                }
            },
        );
        let release_unsent = !file.visible.get_untracked()
            && next.phase == Some(PreparationPhase::Finished)
            && !file.has_original();
        if file.report.get_untracked() != next {
            file.report.set(next);
        }
        if release_unsent {
            // Only terminal preparation with no original can free the form.
            // Even an unconfirmed persistence attempt retains its original.
            self.file_naming_fields.custody.borrow_mut().take();
            self.file_naming.set(None);
        }
        // A queued Enter is consumed exactly once and only while its form owns
        // a freshly ready grant. Dismissal/target loss never dispatch it.
        if file.visible.get_untracked() && queued_enter && became_ready {
            self.confirm_file_name();
        }
        // Do not discard unknown originals. Recovery UI is a separate explicit
        // interaction; there is no automatic Inspect or retry from this poller.
    }
}
