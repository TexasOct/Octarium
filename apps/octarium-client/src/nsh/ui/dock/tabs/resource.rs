//! Dock tab contract, shared presentation types, and dispatch by resource.
use std::collections::HashMap;

use octarium_ui_files::view::editor::FileTabLabel;
use octarium_ui_surface::window::tab::Tab;
use octarium_ui_theme::style::StatusLight;

use super::*;
use crate::nsh::window::pane::terminal::Projection;

type Locale = ReadSignal<Rc<RefCell<octarium_i18n::I18n>>>;

pub(super) struct Context<'a> {
    pub(super) copy: Locale,
    pub(super) model: &'a Model,
    pub(super) saved_session_labels: Option<&'a (
        octarium_api::WorkspaceKey,
        Rc<crate::nsh::window::SessionTabLabels>,
    )>,
    pub(super) file_label: Option<&'a FileTabLabel>,
    pub(super) terminals: Signal<HashMap<u64, Projection>>,
}

#[derive(Clone, PartialEq)]
pub(super) struct Presentation {
    pub(super) title: String,
    pub(super) close_title: String,
    pub(super) accessibility: String,
    pub(super) dirty: bool,
}

/// The command target a row exposes: a session fence, a terminal request, or
/// just the item. Presentation is owned by the feature tab, not mirrored here.
#[derive(Clone, PartialEq)]
pub(super) struct Target {
    pub(super) session: bool,
    pub(super) identity: Option<Identity>,
    pub(super) terminal: Option<u64>,
}

impl Target {
    /// Sessions and terminals keep a Rename entry; terminals show it disabled.
    pub(super) fn offers_rename(&self) -> bool {
        self.session || self.terminal.is_some()
    }
}

/// One tab, still owned by the feature crate that knows how to draw it.
///
/// This is the single static dispatch: presentation, decoration and close
/// policy all come from the variant, and no `dyn` crosses the tab boundary.
pub(super) enum TabRef<'a> {
    Session(octarium_ui_sessions::tab::SessionTab<'a>),
    File(octarium_ui_files::view::files::FileTab<'a>),
    Terminal(octarium_ui_terminal::view::TerminalTab),
}

impl Tab for TabRef<'_> {
    fn title(&self) -> String {
        match self {
            Self::Session(tab) => tab.title(),
            Self::File(tab) => tab.title(),
            Self::Terminal(tab) => tab.title(),
        }
    }

    fn close_title(&self) -> String {
        match self {
            Self::Session(tab) => tab.close_title(),
            Self::File(tab) => tab.close_title(),
            Self::Terminal(tab) => tab.close_title(),
        }
    }

    fn accessibility(&self) -> String {
        match self {
            Self::Session(tab) => tab.accessibility(),
            Self::File(tab) => tab.accessibility(),
            Self::Terminal(tab) => tab.accessibility(),
        }
    }

    fn dirty(&self) -> bool {
        match self {
            Self::Session(_) | Self::Terminal(_) => false,
            Self::File(tab) => tab.dirty(),
        }
    }

    fn decoration(&self) -> AnyElement {
        match self {
            Self::Session(tab) => tab.decoration(),
            Self::File(tab) => tab.decoration(),
            Self::Terminal(tab) => tab.decoration(),
        }
    }
}

/// Build the owning tab for one pane item. `status` is only needed by hosts
/// that draw the activity light.
pub(super) fn tab<'a>(
    item: &'a PaneItem,
    cx: &'a Context<'_>,
    status: Option<Memo<StatusLight>>,
) -> TabRef<'a> {
    match item {
        PaneItem::Session(key) => {
            let model = cx.model;
            let row = model.sessions.iter().find(|row| &row.key == key);
            let cached = cx
                .saved_session_labels
                .filter(|(workspace, _)| workspace == &key.workspace)
                .and_then(|(_, labels)| labels.get(&key.session.0));
            TabRef::Session(octarium_ui_sessions::tab::SessionTab {
                facts: model.session_tab_facts(key, cached),
                state: row.map(|row| row.state.clone()),
                status,
                copy: Some(cx.copy),
                commit_rename: None,
            })
        }
        PaneItem::File(file) => {
            let label = cx
                .file_label
                .filter(|_| cx.model.active_file.as_ref() == Some(file));
            TabRef::File(octarium_ui_files::view::files::FileTab {
                file,
                label,
                connected: cx.model.connected,
                copy: Some(cx.copy),
                commit_rename: None,
            })
        }
        PaneItem::Terminal(request) => TabRef::Terminal(octarium_ui_terminal::view::TerminalTab {
            projection: cx.terminals.with(|bindings| bindings.get(request).cloned()),
            agent_kind: None,
            status,
            copy: Some(cx.copy),
        }),
    }
}

/// The Dock row's data plus the command target for this item.
pub(super) fn project(item: &PaneItem, cx: &Context<'_>) -> (Presentation, Target) {
    let target = match item {
        PaneItem::Session(key) => {
            let identity = cx
                .model
                .sessions
                .iter()
                .find(|row| &row.key == key)
                .map(|row| Identity {
                    key: key.clone(),
                    request: cx.model.request,
                    service: cx.model.service.clone(),
                    incarnation: row.incarnation,
                });
            Target {
                session: true,
                identity,
                terminal: None,
            }
        }
        PaneItem::File(_) => Target {
            session: false,
            identity: None,
            terminal: None,
        },
        PaneItem::Terminal(request) => Target {
            session: false,
            identity: None,
            terminal: Some(*request),
        },
    };
    let tab = tab(item, cx, None);
    (
        Presentation {
            title: tab.title(),
            close_title: tab.close_title(),
            accessibility: tab.accessibility(),
            dirty: tab.dirty(),
        },
        target,
    )
}
