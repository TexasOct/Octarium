//! Close admission per built-in native kind. The queue, polling and settlement
//! stay in `closing`; this file is the only place that knows how a session,
//! file or terminal is asked to close.
use std::any::Any;

use octarium_api::WorkspaceKey;
use octarium_sync::PoisonExt;
use octarium_ui_files::editor::{CloseStatus, Editor, EditorAction, FileClose};
use octarium_ui_surface::window::close::{
    CloseDecision, CloseHandle, CloseJob, CloseOrder, CloseProgress,
};
use octarium_ui_terminal::controller::TerminalState;

use octarium_ui_surface::window::close::CloseKind;

use crate::{
    nsh::window::{
        ViewState,
        pane::{item::PaneItem, placement::ResourceIdentity},
    },
    runtime::{Connection, SessionCloseResult, TerminalBinding},
};

use super::targets::Kit;

/// One kind's close behavior. `order` decides whether a decision precedes a
/// process close; `checkpoint` requests a layout checkpoint after settling.
pub(crate) struct KindCloser {
    pub(crate) id: &'static str,
    pub(crate) admit: fn(
        &Connection,
        u64,
        &WorkspaceKey,
        &ResourceIdentity,
    ) -> Result<Option<CloseHandle>, String>,
    pub(crate) order: CloseOrder,
    pub(crate) checkpoint: bool,
}

/// The tab-level close kits: requirement + snapshot per kind.
pub(crate) fn kits() -> Vec<Kit> {
    vec![
        Kit {
            id: "session",
            requirement: session_requirement,
            snapshot: session_snapshot,
        },
        Kit {
            id: "terminal",
            requirement: terminal_requirement,
            snapshot: terminal_snapshot,
        },
        Kit {
            id: "file",
            requirement: file_requirement,
            snapshot: file_snapshot,
        },
    ]
}

pub(crate) fn all() -> Vec<KindCloser> {
    vec![
        KindCloser {
            id: "session",
            admit: session,
            order: CloseOrder::Process,
            checkpoint: false,
        },
        KindCloser {
            id: "file",
            admit: file,
            order: CloseOrder::Decision,
            checkpoint: false,
        },
        KindCloser {
            id: "terminal",
            admit: terminal,
            order: CloseOrder::Process,
            checkpoint: true,
        },
    ]
}

fn session(
    connection: &Connection,
    _id: u64,
    workspace: &WorkspaceKey,
    identity: &ResourceIdentity,
) -> Result<Option<CloseHandle>, String> {
    let ResourceIdentity::Session {
        key,
        incarnation,
        generation,
        authority_request,
        service,
        ..
    } = identity
    else {
        return Err("Session close identity mismatch".into());
    };
    let incarnation = incarnation.ok_or("Session opening is unavailable")?;
    Ok(Some(CloseHandle::new(SessionJob(
        connection.close_session(
            workspace.clone(),
            key.clone(),
            incarnation,
            *generation,
            (
                *authority_request,
                service.clone().ok_or("Session service is unavailable")?,
            ),
        )?,
    ))))
}

fn file(
    connection: &Connection,
    _id: u64,
    workspace: &WorkspaceKey,
    identity: &ResourceIdentity,
) -> Result<Option<CloseHandle>, String> {
    let ResourceIdentity::File { file, incarnation } = identity else {
        return Err("File close identity mismatch".into());
    };
    let editor = connection
        .editor(workspace)
        .ok_or("File owner is unavailable")?;
    let receipt = editor.close_retained(file.to_owned(), *incarnation)?;
    Ok(Some(CloseHandle::new(FileJob { editor, receipt })))
}

fn terminal(
    connection: &Connection,
    id: u64,
    _workspace: &WorkspaceKey,
    identity: &ResourceIdentity,
) -> Result<Option<CloseHandle>, String> {
    let ResourceIdentity::Terminal { binding_request } = identity else {
        return Err("Terminal close identity mismatch".into());
    };
    let binding = connection
        .retained_terminal(*binding_request)
        .ok_or("Terminal owner is unavailable")?;
    let generation = binding.controller.generation();
    let state = binding.controller.latest().map(|view| view.state);
    if state == Some(TerminalState::Closed) {
        binding
            .retired
            .store(true, std::sync::atomic::Ordering::Release);
        binding.controller.dispose();
        return Ok(None);
    }
    if generation == 0 && state.is_none_or(|state| state == TerminalState::Idle) {
        // No process was ever admitted. Stop future launch before retiring.
        binding
            .retired
            .store(true, std::sync::atomic::Ordering::Release);
        binding.controller.dispose();
        return Ok(None);
    }
    binding.controller.close(id, generation)?;
    Ok(Some(CloseHandle::new(TerminalJob {
        binding: Box::new(binding),
        request: id,
        generation,
    })))
}

struct SessionJob(SessionCloseResult);
impl CloseJob for SessionJob {
    fn poll(&self) -> CloseProgress {
        match self.0.lock_or_recover().as_ref() {
            None => CloseProgress::Pending,
            Some(Ok(())) => CloseProgress::Closed,
            Some(Err((error, unknown))) => CloseProgress::Failed {
                error: error.clone(),
                unknown: *unknown,
            },
        }
    }
    fn decide(&self, _: CloseDecision) -> Result<(), String> {
        Err("A session close takes no file decision".into())
    }
}

struct FileJob {
    editor: Editor,
    receipt: FileClose,
}
impl CloseJob for FileJob {
    fn poll(&self) -> CloseProgress {
        match self.receipt.status() {
            CloseStatus::Closed => CloseProgress::Closed,
            CloseStatus::Failed(error) => CloseProgress::Failed {
                error,
                unknown: false,
            },
            CloseStatus::Cancelled => CloseProgress::Cancelled,
            CloseStatus::Pending | CloseStatus::DecisionRequired => CloseProgress::Pending,
        }
    }
    fn needs_decision(&self) -> bool {
        self.receipt.status() == CloseStatus::DecisionRequired
    }
    fn decide(&self, decision: CloseDecision) -> Result<(), String> {
        let action = match decision {
            CloseDecision::Save => EditorAction::SaveAndClose,
            CloseDecision::Discard => EditorAction::DiscardAndClose,
            CloseDecision::KeepOpen => EditorAction::CancelClose,
        };
        self.receipt.decide(&self.editor, action)
    }
}

struct TerminalJob {
    binding: Box<TerminalBinding>,
    request: u64,
    generation: u64,
}
impl CloseJob for TerminalJob {
    fn poll(&self) -> CloseProgress {
        match self.binding.controller.receipts().close.filter(|receipt| {
            receipt.request == self.request && receipt.generation == self.generation
        }) {
            None => CloseProgress::Pending,
            Some(receipt) => match receipt.result {
                Ok(()) => {
                    self.binding
                        .retired
                        .store(true, std::sync::atomic::Ordering::Release);
                    CloseProgress::Closed
                }
                Err(error) => CloseProgress::Failed {
                    error,
                    unknown: true,
                },
            },
        }
    }
    fn decide(&self, _: CloseDecision) -> Result<(), String> {
        Err("A terminal close takes no file decision".into())
    }
}

pub(crate) fn window_snapshots(state: &ViewState) -> WindowSnapshots {
    let sessions = octarium_ui_sessions::tab::CloseSnapshot {
        states: state
            .model
            .with_untracked(|model| model.sessions.iter().map(|row| row.state.clone()).collect()),
    };
    let controllers = state.connection.as_ref().and_then(|connection| {
        connection.terminal_bindings().map(|bindings| {
            bindings
                .iter()
                .map(|binding| octarium_ui_terminal::view::ControllerSnapshot {
                    state: binding.controller.latest().map(|view| view.state),
                    generation: binding.controller.generation(),
                })
                .collect::<Vec<_>>()
        })
    });
    let terminals = match controllers {
        Some(controllers) => octarium_ui_terminal::view::CloseSnapshot {
            tabs: Vec::new(),
            controllers,
        },
        None => octarium_ui_terminal::view::CloseSnapshot {
            tabs: state.terminal_projection.with_untracked(|projection| {
                projection
                    .values()
                    .map(|entry| entry.state.get_untracked())
                    .collect()
            }),
            controllers: Vec::new(),
        },
    };
    let documents = if let Some(editors) = state
        .connection
        .as_ref()
        .and_then(|connection| connection.retained_editors())
    {
        editors
            .iter()
            .flat_map(|editor| {
                let view = editor.view();
                view.documents
                    .iter()
                    .map(|document| document.dirty)
                    .collect::<Vec<_>>()
            })
            .collect()
    } else {
        #[cfg(test)]
        {
            state
                .fixture_editors
                .borrow()
                .values()
                .flat_map(|editor| {
                    let view = editor.view();
                    view.documents
                        .iter()
                        .map(|document| document.dirty)
                        .collect::<Vec<_>>()
                })
                .collect()
        }
        #[cfg(not(test))]
        {
            Vec::new()
        }
    };
    WindowSnapshots {
        sessions,
        terminals,
        files: octarium_ui_files::view::files::CloseSnapshot { documents },
    }
}

pub(crate) struct WindowSnapshots {
    sessions: octarium_ui_sessions::tab::CloseSnapshot,
    terminals: octarium_ui_terminal::view::CloseSnapshot,
    files: octarium_ui_files::view::files::CloseSnapshot,
}

impl octarium_ui_surface::window::close::CloseSnapshots for WindowSnapshots {
    fn snapshot(&self, kind: &'static str) -> Option<&dyn std::any::Any> {
        match kind {
            "session" => Some(&self.sessions),
            "terminal" => Some(&self.terminals),
            "file" => Some(&self.files),
            _ => None,
        }
    }
}

fn file_label(state: &ViewState) -> Option<octarium_ui_files::view::editor::FileTabLabel> {
    state
        .model
        .with_untracked(|model| model.selected.clone())
        .and_then(|workspace| state.file_editor(&workspace))
        .and_then(|editor| octarium_ui_files::view::editor::file_tab_label(&editor.view()))
}

fn session_host(
    state: &ViewState,
    key: &octarium_api::SessionKey,
) -> octarium_ui_sessions::tab::CloseHost {
    let saved = state.saved_session_tab_labels.get_untracked();
    let cached = saved
        .as_ref()
        .filter(|(workspace, _)| workspace == &key.workspace)
        .and_then(|(_, labels)| labels.get(&key.session.0))
        .cloned();
    state
        .model
        .with_untracked(|model| octarium_ui_sessions::tab::CloseHost {
            title: model.session_tab_label(key, cached.as_ref()).0,
            state: model
                .sessions
                .iter()
                .find(|row| &row.key == key)
                .map(|row| row.state.clone()),
        })
}

fn session_requirement(state: &ViewState, identity: &dyn Any) -> Option<CloseKind> {
    let key = identity.downcast_ref::<octarium_api::SessionKey>()?;
    let host = session_host(state, key);
    state
        .close_kind_sources
        .close_kind("session", identity, Some(&host))
}

fn session_snapshot(state: &ViewState, items: &[PaneItem]) -> Option<Box<dyn Any>> {
    Some(Box::new(octarium_ui_sessions::tab::CloseSnapshot {
        states: items
            .iter()
            .filter_map(session_key)
            .filter_map(|key| {
                state.model.with_untracked(|model| {
                    model
                        .sessions
                        .iter()
                        .find(|row| row.key == *key)
                        .map(|row| row.state.clone())
                })
            })
            .collect(),
    }))
}

fn session_key(item: &PaneItem) -> Option<&octarium_api::SessionKey> {
    item.as_session()
}

fn terminal_requirement(state: &ViewState, identity: &dyn Any) -> Option<CloseKind> {
    let request = identity.downcast_ref::<u64>()?;
    let host = octarium_ui_terminal::view::CloseHost {
        projection: state
            .terminal_projection
            .with_untracked(|projection| projection.get(request).cloned()),
    };
    state
        .close_kind_sources
        .close_kind("terminal", identity, Some(&host))
}

fn terminal_snapshot(state: &ViewState, items: &[PaneItem]) -> Option<Box<dyn Any>> {
    Some(Box::new(octarium_ui_terminal::view::CloseSnapshot {
        tabs: items
            .iter()
            .filter_map(|item| {
                let request = item.as_terminal()?;
                state.terminal_projection.with_untracked(|projection| {
                    projection.get(&request).map(|p| p.state.get_untracked())
                })
            })
            .collect(),
        controllers: Vec::new(),
    }))
}

fn file_requirement(state: &ViewState, identity: &dyn Any) -> Option<CloseKind> {
    let host = octarium_ui_files::view::files::CloseHost {
        label: file_label(state),
        connected: state.connection.is_some(),
    };
    state
        .close_kind_sources
        .close_kind("file", identity, Some(&host))
}

fn file_snapshot(state: &ViewState, items: &[PaneItem]) -> Option<Box<dyn Any>> {
    let label = file_label(state);
    Some(Box::new(octarium_ui_files::view::files::CloseSnapshot {
        documents: items
            .iter()
            .map(|item| {
                item.as_file().is_some_and(|file| {
                    label.as_ref().is_some_and(|label| {
                        label.dirty
                            && state
                                .model
                                .with_untracked(|model| model.active_file.as_ref() == Some(file))
                    })
                })
            })
            .collect(),
    }))
}
