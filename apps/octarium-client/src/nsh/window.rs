//! Retained window/view state. Layouts read this owner; changing width never
//! creates another draft, connection, permission responder or command observer.
//!
//! The app half lives here: workspace/session selection, the published
//! model, created-session navigation and the worker polling cadence. The
//! composer half is `octarium_ui_sessions::composer::state::Composer`, reached
//! through the window-owned session host registry. Leaf selection chooses a
//! retained host; placement never substitutes another native editor.

#![allow(
    dead_code,
    reason = "view-state helpers consumed once the composer is wired"
)]
mod closing;
pub(crate) mod drag;
mod files;
pub(crate) mod focus;
mod lifecycle;
mod pane;
mod persistence;
pub(crate) mod session;
mod tab_activity;
mod workspace;
use session::{agent, hosts as session_hosts, reconcile_selection};

#[cfg(test)]
mod tests;

use std::{cell::Cell, rc::Rc, time::Duration};

use nsh_core::{
    element::reactive::{Owner, create_root},
    prelude::*,
};
use octarium_api::SessionKey;
use octarium_ui_sessions::composer::{port::SessionPort, state::ComposerSequencer};
#[cfg(test)]
use octarium_ui_sessions::controller::AgentIntent;

use crate::nsh::{
    model::{Model, Status, WorkspaceRow},
    runtime::Connection,
    selection::{SelectionPublication, WorkspaceSelection},
    ui::dock::{
        closing::CloseQueue,
        placement::Placements,
        tree::{Axis, LeafId, Tiling},
    },
};

type ShellCopy = ReadSignal<Rc<std::cell::RefCell<octarium_i18n::I18n>>>;
type ReadingRenderer = Rc<dyn Fn(&octarium_i18n::message::UiText) -> String>;
type LayoutCheckpoint = Rc<std::cell::RefCell<Option<Rc<dyn Fn()>>>>;

#[derive(Clone)]
pub(crate) struct ViewState {
    pub(crate) model: Signal<Model>,
    /// Dock navigation observes workspace changes, not transcript publications.
    pub(crate) selected_workspace: Memo<Option<octarium_api::WorkspaceKey>>,
    pub(crate) tab_activity: Signal<crate::nsh::tab_activity::Ledger>,
    pub(crate) tab_foreground: Signal<bool>,
    pub(crate) selected: Signal<Option<SessionKey>>,
    /// Presentation pin only; the Pane derives its selected Session from `selected`.
    pub(crate) session_surface: Signal<bool>,
    pub(crate) file_composing: Signal<bool>,
    /// Short actor activation reservation; distinct from composition and close.
    file_activating: Signal<bool>,
    file_navigation: Rc<std::cell::RefCell<Option<files::Navigation>>>,
    pub(crate) file_line_jump: Signal<Option<octarium_ui_files::view::editor::DocumentLineJump>>,
    drag_activation: Rc<std::cell::RefCell<Option<drag::Activation>>>,
    pub(crate) dock_drag: drag::Coordinator,
    /// Aggregate of identity-local retained terminal marked-text pins.
    pub(crate) terminal_composing: Signal<bool>,
    /// The app's shell copy, set before any session host exists so authored
    /// composer status reaches the native editor in the locale in effect.
    copy: Rc<Cell<Option<ShellCopy>>>,
    pub(crate) terminal_pins: Signal<Vec<(u64, Signal<bool>)>>,
    pub(crate) terminal_projection:
        Signal<std::collections::HashMap<u64, crate::nsh::ui::hosts::terminal::Projection>>,
    pub(crate) connection: Option<Rc<Connection>>,
    #[cfg(test)]
    pub(in crate::nsh) fixture_editors: Rc<
        std::cell::RefCell<
            std::collections::HashMap<
                octarium_api::WorkspaceKey,
                octarium_ui_files::editor::Editor,
            >,
        >,
    >,
    /// The session intents into the same worker as `connection`, seen only
    /// through `SessionPort`. The composer holds the same port.
    pub(crate) port: Option<Rc<dyn SessionPort>>,
    hosts: Signal<Vec<session_hosts::SessionHost>>,
    // Cleanup must not read signals: NSH may dispose their owner first.
    host_custody: Rc<std::cell::RefCell<Vec<session_hosts::SessionHost>>>,
    workspace_selection: Signal<WorkspaceSelection>,
    agent_selection: Signal<agent::Selection>,
    selection_revision: Signal<u64>,
    agent_awaiting: Signal<Option<u64>>,
    /// Explicit "new session" submissions and the one the App awaits.
    session_sequence: Signal<u64>,
    session_awaiting: Signal<Option<u64>>,
    leaves: Signal<Vec<LeafState>>,
    pub(crate) topology: Signal<Tiling>,
    pub(crate) placements: Signal<Placements>,
    /// Default tab hydration never resurrects an explicitly closed logical tab.
    pub(in crate::nsh) closed_tabs: Signal<
        Vec<(
            octarium_api::WorkspaceKey,
            crate::nsh::ui::dock::pane::PaneItem,
        )>,
    >,
    pub(crate) closes: Signal<CloseQueue>,
    close_jobs: closing::Jobs,
    pub(crate) close_decisions: Signal<Vec<u64>>,
    /// Retained focus-return targets; populated once by each flat pane card.
    pub(crate) leaf_focus: Signal<std::collections::HashMap<LeafId, ElementRef>>,
    pub(crate) content_focus: focus::Registry,
    pub(crate) terminal_focus_blocked: Signal<bool>,
    pub(crate) terminal_focus_request:
        Signal<Option<(octarium_api::WorkspaceKey, u64, u64, std::time::Instant)>>,
    pub(crate) focused_content: Signal<
        Option<(
            octarium_api::WorkspaceKey,
            octarium_store::workspaces::layout::LayoutFocus,
        )>,
    >,
    layout_checkpoint: LayoutCheckpoint,
    leaf_owner: Owner,
    leaf_index: usize,
    routed: bool,
    sequencer: ComposerSequencer,
}

/// Only leaf-local handles live in this registry: no connection, poller or
/// recursive ViewState ownership is duplicated by opening a split.
#[derive(Clone)]
struct LeafState {
    selected: Signal<Option<SessionKey>>,
    session_surface: Signal<bool>,
    selection_revision: Signal<u64>,
    agent_selection: Signal<agent::Selection>,
    agent_awaiting: Signal<Option<u64>>,
    session_awaiting: Signal<Option<u64>>,
}
