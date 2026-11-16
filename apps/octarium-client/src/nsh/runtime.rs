//! App runtime composition: connection, workspace acquisition and admission,
//! observation intake and Model publication. Feature owners keep their own
//! state, originals and fences: session intents cross through the
//! `ui-sessions` mailbox pair and Files/Git pane intents go to their
//! `ui-files` actors. No toolkit objects or synchronous IO cross into the
//! native UI. Shared state and thread-boundary types stay here; the private
//! submodules group implementation by lifecycle, workspace, terminal, session,
//! projection and pane wiring.

use std::{
    collections::HashMap,
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    thread,
    time::{Duration, Instant},
};

use octarium_api::{
    BackendHandle, BackendSnapshot, Command, CommandResult, ErrorCode, RequestHandle, RequestPoll,
    ServiceId, SessionKey, WorkspaceKey, snapshots::SessionSnapshot,
};
use octarium_domain::settings::locale::SupportedLocale;
use octarium_ui_files::{
    browser::{FileBrowser, FilesIntent, FilesScope},
    editor::Editor,
    git::reader::{GitIntent, GitReader, GitScope},
};
use octarium_ui_message::transcripts::Transcripts;
use octarium_ui_sessions::{
    controller::{
        DraftFactory, SessionController, SessionHandle,
        mailbox::{self, Admission, Outcome, Projection, SessionInbox, SessionMailbox},
    },
    row::SessionRow,
};

use crate::{
    ClientControl, RemoteWorkspace,
    nsh::model::{Model, Status},
};

mod backend_owner;
pub(crate) mod closing;
use backend_owner::BackendOwner;
mod dispatch;
mod failure;
mod lifecycle;
use failure::Failure;
mod projection;
mod session;
mod terminal;
#[cfg(test)]
mod tests;
mod workspace;
pub(crate) use closing::SessionCloseResult;

/// Pane intents for the worker-owned Files and Git actors.
enum PaneIntent {
    CloseSession(
        WorkspaceKey,
        SessionKey,
        u64,
        Option<u64>,
        (u64, ServiceId),
        SessionCloseResult,
    ),
    Files(FilesIntent),
    Git(Box<GitIntent>),
}

const POLL_INTERVAL: Duration = Duration::from_millis(16);

enum Action {
    Connect(u64),
    Select(u64, WorkspaceKey),
}

/// Only nonblocking channels/atomics cross the UI boundary. Drop never joins.
pub(crate) struct Connection {
    terminal: Arc<Mutex<Option<TerminalBinding>>>,
    terminals: Arc<Mutex<TerminalRegistry>>,
    actions: Arc<Mutex<Option<Action>>>,
    latest: Arc<Mutex<Option<Model>>>,
    request: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
    /// The session intents' UI half; the worker holds its inbox.
    sessions: Rc<SessionMailbox>,
    /// Projection input for retained readings; the worker reprojects on change.
    locale: Arc<Mutex<SupportedLocale>>,
    panes: SyncSender<PaneIntent>,
    /// Project roots the user chose to register; never a selection.
    projects: SyncSender<std::path::PathBuf>,
    /// Explicit "new session" presses: the workspace and the App's submission.
    creations: SyncSender<(WorkspaceKey, u64)>,
    /// Workspace-owned file buffers survive session and workspace navigation.
    editors: Arc<Mutex<HashMap<WorkspaceKey, Editor>>>,
}

/// Stable bindings keep receipt identity; only the workspace index is revoked
/// on reconnect. Never choose an arbitrary historical binding for reuse.
#[derive(Default)]
struct TerminalRegistry {
    bindings: HashMap<u64, TerminalBinding>,
    current: HashMap<WorkspaceKey, u64>,
    /// Logical disk identity is consumed only when allocating a fresh controller.
    restore_ids: HashMap<WorkspaceKey, octarium_domain::workspace::WorkspaceTerminalId>,
}

#[derive(Clone)]
pub(crate) struct TerminalBinding {
    /// Binding identity, not the workspace observation request.
    pub(crate) request: u64,
    pub(crate) authority_request: u64,
    pub(crate) retired: Arc<AtomicBool>,
    pub(crate) controller: octarium_ui_terminal::controller::TerminalController,
    pub(crate) scope: octarium_ui_terminal::controller::TerminalScope,
    pub(crate) opener: octarium_ui_terminal::pty::PtyOpener,
    pub(crate) agent_intent: Option<octarium_api::terminal_agents::TerminalAgentRestore>,
    // The opener holds a transport, not its acquired workspace lease.
    owner: Arc<RemoteWorkspace>,
    control_service: ServiceId,
}

struct Creation {
    submission: u64,
    workspace: WorkspaceKey,
    handle: RequestHandle<CommandResult>,
}

struct Observation {
    backend: BackendHandle,
    sessions: SessionController,
    service: ServiceId,
    published_cursor: Option<octarium_api::identity::EventCursor>,
    // Last field to drop: acquired transport lifetime stays on the worker.
    workspace: Arc<RemoteWorkspace>,
}

struct Worker {
    terminal: Arc<Mutex<Option<TerminalBinding>>>,
    terminals: Arc<Mutex<TerminalRegistry>>,
    editors: Arc<Mutex<HashMap<WorkspaceKey, Editor>>>,
    backend: BackendOwner,
    actions: Arc<Mutex<Option<Action>>>,
    latest: Arc<Mutex<Option<Model>>>,
    request: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
    observation: Option<Observation>,
    model: Model,
    /// The session intents' worker half: edits, dispatch, watermarks, rows.
    inbox: SessionInbox,
    pane_intents: Receiver<PaneIntent>,
    project_roots: Receiver<std::path::PathBuf>,
    creation_intents: Receiver<(WorkspaceKey, u64)>,
    /// The one original CreateSession request; it outlives navigation.
    creation: Option<Creation>,
    closing_sessions: Vec<closing::SessionClose>,
    close_workspaces: HashMap<u64, closing::CloseAuthority>,
    // This weak handle carries no draft state or original request ownership.
    session: SessionHandle,
    draft_factory: Option<DraftFactory>,
    snapshots: HashMap<SessionKey, Arc<SessionSnapshot>>,
    retired_sessions: Vec<SessionController>,
    transcripts: Transcripts,
    /// Where the app publishes its locale; read once per tick.
    locale: Arc<Mutex<SupportedLocale>>,
    locale_applied: SupportedLocale,
    files: Option<FileBrowser>,
    git: GitReader,
    files_incarnation: u64,
    files_admission_error: Option<(FilesScope, String)>,
}
