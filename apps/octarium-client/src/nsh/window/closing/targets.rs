//! Registered close targets: one kit per resource kind builds consent facts
//! and pane snapshots from its own identity. Close policy only routes.
use std::{any::Any, rc::Rc};

use octarium_ui_surface::window::close::{CloseKind, CloseKindSources, CloseSnapshots};

use super::policy::{CloseRequirement, map_kind};
use crate::nsh::window::{ViewState, pane::item::PaneItem};

type Requirement = fn(&ViewState, &dyn Any) -> Option<CloseKind>;
type Snapshot = fn(&ViewState, &[PaneItem]) -> Option<Box<dyn Any>>;

#[derive(Clone)]
struct Kit {
    id: &'static str,
    requirement: Requirement,
    snapshot: Snapshot,
}

#[derive(Clone)]
pub(crate) struct CloseTargets {
    kits: Vec<Kit>,
    sources: Rc<CloseKindSources>,
}

impl CloseTargets {
    pub(crate) fn new(sources: Rc<CloseKindSources>) -> Self {
        Self {
            kits: vec![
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
            ],
            sources,
        }
    }

    fn kit(&self, id: &str) -> Option<&Kit> {
        self.kits.iter().find(|kit| kit.id == id)
    }

    pub(crate) fn requirement(&self, state: &ViewState, item: &PaneItem) -> CloseRequirement {
        self.kit(item.kind())
            .and_then(|kit| (kit.requirement)(state, item.identity()))
            .map_or(CloseRequirement::Direct, map_kind)
    }

    /// Pane-scoped snapshots, so the registered kinds count only these tabs.
    pub(crate) fn snapshots(&self, state: &ViewState, items: &[PaneItem]) -> PaneSnapshots {
        PaneSnapshots {
            entries: self
                .kits
                .iter()
                .filter_map(|kit| Some((kit.id, (kit.snapshot)(state, items)?)))
                .collect(),
        }
    }

    pub(crate) fn window_snapshots(&self, state: &ViewState) -> WindowSnapshots {
        let sessions = octarium_ui_sessions::tab::CloseSnapshot {
            states: state.model.with_untracked(|model| {
                model.sessions.iter().map(|row| row.state.clone()).collect()
            }),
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

pub(crate) struct PaneSnapshots {
    entries: Vec<(&'static str, Box<dyn Any>)>,
}

impl CloseSnapshots for PaneSnapshots {
    fn snapshot(&self, kind: &'static str) -> Option<&dyn Any> {
        self.entries
            .iter()
            .find(|(id, _)| *id == kind)
            .map(|(_, snapshot)| snapshot.as_ref())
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
    match item {
        PaneItem::Session(key) => Some(key),
        _ => None,
    }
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
            .filter_map(|item| match item {
                PaneItem::Terminal(request) => {
                    state.terminal_projection.with_untracked(|projection| {
                        projection.get(request).map(|p| p.state.get_untracked())
                    })
                }
                _ => None,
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
            .map(|item| match item {
                PaneItem::File(file) => label.as_ref().is_some_and(|label| {
                    label.dirty
                        && state
                            .model
                            .with_untracked(|model| model.active_file.as_ref() == Some(file))
                }),
                _ => false,
            })
            .collect(),
    }))
}
