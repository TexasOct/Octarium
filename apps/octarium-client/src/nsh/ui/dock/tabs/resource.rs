//! Dock tab contract, shared presentation types, and dispatch by resource.
use std::collections::HashMap;

use octarium_api::terminal_agents::TerminalAgentKind;
use octarium_ui_files::view::editor::FileTabLabel;

use super::*;
use crate::nsh::window::pane::terminal::Projection;

type Locale = ReadSignal<Rc<RefCell<octarium_i18n::I18n>>>;

pub(super) struct Context<'a> {
    pub(super) copy: Locale,
    pub(super) model: &'a Model,
    pub(super) saved_session_labels: Option<&'a (
        octarium_api::WorkspaceKey,
        Rc<octarium_store::workspaces::layout::SessionTabLabels>,
    )>,
    pub(super) file_label: Option<&'a FileTabLabel>,
    pub(super) terminals: Signal<HashMap<u64, Projection>>,
}

#[derive(Clone, PartialEq)]
pub(super) enum Mark {
    Session(Option<TerminalAgentKind>),
    File(String),
    Terminal(Option<TerminalAgentKind>),
}

#[derive(Clone, PartialEq)]
pub(super) struct Presentation {
    pub(super) title: String,
    pub(super) close_title: String,
    pub(super) accessibility: String,
    pub(super) mark: Mark,
    pub(super) dirty: bool,
}

#[derive(Clone, PartialEq)]
pub(super) enum Menu {
    Session(Option<Identity>),
    File,
    Terminal(u64),
}

impl Menu {
    pub(super) fn identity(&self) -> Option<&Identity> {
        match self {
            Self::Session(identity) => identity.as_ref(),
            Self::File | Self::Terminal(_) => None,
        }
    }

    pub(super) fn offers_rename(&self) -> bool {
        // Terminals retain a disabled Rename entry.
        matches!(self, Self::Session(_) | Self::Terminal(_))
    }

    pub(super) fn terminal(&self) -> Option<u64> {
        match self {
            Self::Terminal(request) => Some(*request),
            Self::Session(_) | Self::File => None,
        }
    }
}

/// Supplies the variable parts of a Dock tab. The shared widget applies
/// selection, drag and close, and the command inventory adds split actions.
trait DockTab {
    fn project(self, cx: &Context<'_>) -> (Presentation, Menu);
}

mod file;
mod session;
mod terminal;

pub(super) fn project(item: &PaneItem, cx: &Context<'_>) -> (Presentation, Menu) {
    match item {
        PaneItem::Session(key) => session::SessionTab(key).project(cx),
        PaneItem::File(file) => file::FileTab(file).project(cx),
        PaneItem::Terminal(request) => terminal::TerminalTab(*request).project(cx),
    }
}
