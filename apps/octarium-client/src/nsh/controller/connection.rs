//! Client worker composition: connections, observation intake, intent dispatch
//! and immutable session views. Feature owners retain their original requests.
//! No toolkit objects or synchronous IO cross into the native UI.

#![allow(
    dead_code,
    reason = "intent variants consumed once the composer/settings are wired"
)]
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, SyncSender, TryRecvError},
    },
    thread,
    time::{Duration, Instant},
};

use octarium_api::{
    BackendHandle, BackendSnapshot, ErrorCode, ServiceId, SessionKey, SnapshotSubscription,
    SubscriptionPoll, WorkspaceKey, events::BackendEvent, identity::ResourceKey,
    snapshots::SessionSnapshot,
};
use octarium_domain::session::DraftMode;

use super::{
    super::model::{Model, SessionRow},
    agent::{
        picker::{AgentIntent, AgentPicker, CreatedSession},
        settings::{SessionSettings, SettingsSubmission},
    },
    completion::{Discoveries, DiscoveryIntent},
    draft::{
        attachment_draft::RemoveAttachment,
        composer::{Composers, SendIntent},
    },
    permissions::{DecisionIntent, Permissions},
    queue::{
        control::{StopIntent, Stops},
        recovery::Recoveries,
    },
    session::{
        child_inspection::{ChildInspections, InspectionIntent},
        transcript::Transcripts,
    },
};
use crate::{ClientControl, RemoteWorkspace};

/// Successful local application, independent of the currently observed workspace.
/// A mailbox admission or another session's watermark is not this proof.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::nsh) struct EditAck {
    pub(in crate::nsh) key: SessionKey,
    pub(in crate::nsh) slot: DraftMode,
    pub(in crate::nsh) binding: u64,
    pub(in crate::nsh) restoration: u64,
    pub(in crate::nsh) version: u64,
}

pub(in crate::nsh) fn apply_edit_ack(
    composers: &mut Composers,
    ack: EditAck,
    text: String,
) -> Result<EditAck, String> {
    composers.edit(
        &ack.key,
        ack.slot,
        ack.binding,
        ack.restoration,
        text,
        ack.version,
    )?;
    Ok(ack)
}

struct Edit {
    key: SessionKey,
    slot: DraftMode,
    binding: u64,
    restoration: u64,
    text: String,
    version: u64,
}
enum Business {
    Focus(u64, SessionKey),
    NewAgentSession(u64, Box<AgentIntent>),
    SessionSettings(u64, Box<SettingsSubmission>),
    RemoveAttachment(RemoveAttachment),
    Send(u64, SendIntent),
    Decide(u64, DecisionIntent),
    StopWork(u64, StopIntent),
    DiscoverCommands(u64, DiscoveryIntent),
    Bound(u64, SessionKey, u64, u64),
    Files(super::files::FilesIntent),
    Git(Box<super::git::GitIntent>),
    InspectChild(u64, InspectionIntent),
}

const POLL_INTERVAL: Duration = Duration::from_millis(16);

enum Action {
    Connect(u64),
    Select(u64, WorkspaceKey),
}

/// Only nonblocking channels/atomics cross the UI boundary. Drop never joins.
pub(crate) struct Connection {
    actions: Arc<Mutex<Option<Action>>>,
    latest: Arc<Mutex<Option<Model>>>,
    request: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
    edits: Arc<Mutex<Vec<Edit>>>,
    applied_edits: Arc<Mutex<Vec<EditAck>>>,
    edit_sequence: AtomicU64,
    created_sessions: Arc<Mutex<Vec<CreatedSession>>>,
    composing: Arc<AtomicBool>,
    business: SyncSender<Business>,
    /// Workspace-owned file buffers survive session and workspace navigation.
    editors: Arc<Mutex<HashMap<WorkspaceKey, super::editor::Editor>>>,
    /// Latest Files projection published by the worker (worker-owned browser).
    files_view: Arc<Mutex<Option<super::files::FilesView>>>,
}

impl Connection {
    pub(crate) fn start(profile: octarium_daemon_manager::LocalProfile) -> std::io::Result<Self> {
        let actions = Arc::new(Mutex::new(None));
        let pending = actions.clone();
        let latest = Arc::new(Mutex::new(None));
        let request = Arc::new(AtomicU64::new(1));
        let stop = Arc::new(AtomicBool::new(false));
        let mailbox = latest.clone();
        let current = request.clone();
        let stopping = stop.clone();
        let edits = Arc::new(Mutex::new(Vec::new()));
        let worker_edits = edits.clone();
        let applied_edits = Arc::new(Mutex::new(Vec::new()));
        let worker_applied_edits = applied_edits.clone();
        let composing = Arc::new(AtomicBool::new(false));
        let worker_composing = composing.clone();
        let created_sessions = Arc::new(Mutex::new(Vec::new()));
        let worker_created_sessions = created_sessions.clone();
        let shared_files_view = Arc::new(Mutex::new(None));
        let worker_files_view = shared_files_view.clone();
        let editors = Arc::new(Mutex::new(HashMap::new()));
        let worker_editors = editors.clone();
        let client_directory = crate::ipc::preferences::client_directory();
        let (business, commands) = mpsc::sync_channel(16);
        let git = super::git::GitReader::start()?;
        // Capture storage policy once; reconnecting never recaptures it. The
        // injected factory opens each scoped store lazily on the worker.
        let draft_root = client_directory.join("session-drafts-v1");
        let composers = Composers::new(move |key| {
            octarium_store::persistence::SessionDraftStore::new(
                draft_root.clone(),
                octarium_store::persistence::DraftScope::new(
                    key.workspace.backend.clone(),
                    key.workspace.workspace.clone(),
                ),
            )
            .start()
        });
        thread::Builder::new()
            .name("octarium-nsh-client".into())
            .spawn(move || {
                Worker {
                    editors: worker_editors,
                    client_directory,
                    files_view: worker_files_view,
                    profile,
                    actions: pending,
                    latest: mailbox,
                    request: current,
                    stop: stopping,
                    control: None,
                    observation: None,
                    model: Model::connecting(1),
                    edits: worker_edits,
                    applied_edits: worker_applied_edits,
                    retained_edits: Vec::new(),
                    business: commands,
                    composers,
                    snapshots: HashMap::new(),
                    retained_snapshots: HashMap::new(),
                    submission: 0,
                    permission_submission: 0,
                    permissions: Permissions::default(),
                    transcripts: Transcripts::default(),
                    stops: Stops::default(),
                    discoveries: Discoveries::default(),
                    child_inspections: ChildInspections::default(),
                    recoveries: Recoveries::default(),
                    agent_picker: AgentPicker::default(),
                    session_settings: SessionSettings::default(),
                    settings_submission: 0,
                    created_sessions: worker_created_sessions,
                    stop_submission: 0,
                    agent_submission: 0,
                    composing: worker_composing,
                    recovery_resync: false,
                    files: None,
                    git,
                    files_incarnation: 0,
                    files_admission_error: None,
                    #[cfg(test)]
                    focused: Vec::new(),
                }
                .run();
            })?;
        Ok(Self {
            editors,
            files_view: shared_files_view,
            actions,
            latest,
            request,
            stop,
            edits,
            applied_edits,
            edit_sequence: AtomicU64::new(0),
            created_sessions,
            composing,
            business,
        })
    }

    pub(crate) fn editor(&self, workspace: &WorkspaceKey) -> Option<super::editor::Editor> {
        self.editors.try_lock().ok()?.get(workspace).cloned()
    }

    /// A passive mirror of `Model.files`, never another actor-mailbox consumer.
    pub(crate) fn take_files(&self) -> Option<super::files::FilesView> {
        if self.stop.load(Ordering::Acquire) {
            return None;
        }
        let view = self.files_view.try_lock().ok()?.take()?;
        if view
            .scope
            .as_ref()
            .is_some_and(|scope| scope.request != self.request.load(Ordering::Acquire))
        {
            return None;
        }
        Some(view)
    }

    pub(crate) fn git_intent(&self, intent: super::git::GitIntent) -> Result<(), String> {
        if self.stop.load(Ordering::Acquire)
            || self.request.load(Ordering::Acquire) != intent.scope.request
        {
            return Err("Git connection changed".into());
        }
        self.business
            .try_send(Business::Git(Box::new(intent)))
            .map_err(|_| "Git command mailbox busy or unavailable".into())
    }

    pub(crate) fn files(&self, intent: super::files::FilesIntent) -> Result<(), String> {
        if self.stop.load(Ordering::Acquire)
            || self.request.load(Ordering::Acquire) != intent.scope.request
        {
            return Err("Files observation changed".into());
        }
        self.business
            .try_send(Business::Files(intent))
            .map_err(|e| format!("Files command not admitted: {e}"))
    }

    pub(crate) fn reconnect(&self) -> Result<u64, String> {
        self.submit(Action::Connect)
    }

    pub(crate) fn select(&self, key: WorkspaceKey) -> Result<u64, String> {
        self.submit(|request| Action::Select(request, key))
    }

    fn submit(&self, action: impl FnOnce(u64) -> Action) -> Result<u64, String> {
        let mut pending = self
            .actions
            .try_lock()
            .map_err(|_| "Connection worker is busy; try the selection again")?;
        let next = self
            .request
            .load(Ordering::Acquire)
            .checked_add(1)
            .ok_or("Connection request sequence exhausted")?;
        // A single latest-intent slot coalesces rapid selections. Publish the fence
        // under the same lock, so rejection cannot roll back an already seen intent.
        self.request.store(next, Ordering::Release);
        *pending = Some(action(next));
        Ok(next)
    }

    pub(crate) fn edit(
        &self,
        key: SessionKey,
        slot: DraftMode,
        binding: u64,
        restoration: u64,
        text: String,
    ) -> Result<u64, String> {
        if self.stop.load(Ordering::Acquire) {
            return Err("Draft worker has stopped; keep the editor text before closing".into());
        }
        let mut edits = self
            .edits
            .try_lock()
            .map_err(|_| "Draft mailbox is busy; the editor will retry this edit")?;
        let version = self.edit_sequence.fetch_add(1, Ordering::Relaxed) + 1;
        let edit = Edit {
            key,
            slot,
            binding,
            restoration,
            text,
            version,
        };
        if let Some(previous) = edits.iter_mut().find(|previous| {
            previous.key == edit.key
                && previous.slot == edit.slot
                && previous.binding == edit.binding
        }) {
            *previous = edit;
        } else {
            edits.push(edit);
        }
        Ok(version)
    }

    pub(crate) fn focus(&self, request: u64, key: SessionKey) -> Result<(), String> {
        self.business
            .try_send(Business::Focus(request, key))
            .map_err(|_| "Session worker is busy; select again".into())
    }

    pub(crate) fn session_settings(&self, intent: SettingsSubmission) -> Result<(), String> {
        self.business
            .try_send(Business::SessionSettings(
                intent.target.connection,
                Box::new(intent),
            ))
            .map_err(|_| "Settings were not queued; try again".into())
    }

    pub(crate) fn new_agent_session(
        &self,
        request: u64,
        intent: AgentIntent,
    ) -> Result<(), String> {
        self.business
            .try_send(Business::NewAgentSession(request, Box::new(intent)))
            .map_err(|_| "New agent session was not queued; try again".into())
    }

    pub(crate) fn take_created_sessions(&self) -> Vec<CreatedSession> {
        self.created_sessions
            .try_lock()
            .map(|mut results| std::mem::take(&mut *results))
            .unwrap_or_default()
    }

    pub(crate) fn remove_attachment(&self, intent: RemoveAttachment) -> Result<(), String> {
        self.business
            .try_send(Business::RemoveAttachment(intent))
            .map_err(|_| "Attachment removal was not queued; try again".into())
    }

    pub(crate) fn send(&self, request: u64, intent: SendIntent) -> Result<(), String> {
        self.business
            .try_send(Business::Send(request, intent))
            .map_err(|_| "Delivery was not queued; review the draft and try again".into())
    }

    pub(crate) fn decide(&self, request: u64, intent: DecisionIntent) -> Result<(), String> {
        self.business
            .try_send(Business::Decide(request, intent))
            .map_err(|_| {
                "Permission response admission is busy or closed. No decision was submitted.".into()
            })
    }

    pub(crate) fn stop_work(&self, request: u64, intent: StopIntent) -> Result<(), String> {
        self.business
            .try_send(Business::StopWork(request, intent))
            .map_err(|_| "Stop was not queued; no runtime command was submitted.".into())
    }

    pub(in crate::nsh) fn discover_commands(
        &self,
        request: u64,
        intent: DiscoveryIntent,
    ) -> Result<(), String> {
        self.business
            .try_send(Business::DiscoverCommands(request, intent))
            .map_err(|_| "Command discovery mailbox is full or closed".to_owned())
    }

    pub(in crate::nsh) fn inspect_child(
        &self,
        request: u64,
        intent: InspectionIntent,
    ) -> Result<(), String> {
        self.business
            .try_send(Business::InspectChild(request, intent))
            .map_err(|_| "Inspection mailbox is full or closed; no request queued.".into())
    }

    pub(crate) fn acknowledge_binding(
        &self,
        request: u64,
        key: SessionKey,
        binding: u64,
        restoration: u64,
    ) -> Result<(), String> {
        self.business
            .try_send(Business::Bound(request, key, binding, restoration))
            .map_err(|_| "Native binding acknowledgment is pending; the worker will retry".into())
    }

    pub(crate) fn composing(&self, active: bool) {
        self.composing.store(active, Ordering::Release);
    }

    pub(crate) fn take(&self) -> Option<Model> {
        self.latest.try_lock().ok()?.take()
    }

    pub(in crate::nsh) fn take_applied_edits(&self) -> Vec<EditAck> {
        self.applied_edits
            .try_lock()
            .map(|mut acks| std::mem::take(&mut *acks))
            .unwrap_or_default()
    }

    pub(crate) fn stop(&self) {
        self.stop.store(true, Ordering::Release);
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.stop();
    }
}

struct Observation {
    // Last field to drop: all potentially blocking RemoteWorkspace cleanup stays here.
    backend: BackendHandle,
    bootstrap: SnapshotSubscription,
    service: ServiceId,
    workspace: RemoteWorkspace,
}

impl Observation {
    fn subscribe(workspace: RemoteWorkspace) -> Result<Self, String> {
        let backend = workspace.backend();
        let service = backend.identity();
        let bootstrap = backend
            .snapshot_subscribe(vec![ResourceKey::Workspace(workspace.key().clone())], None)
            .map_err(|error| error.to_string())?;
        validate_snapshot(&bootstrap.snapshot, &service, workspace.key())?;
        Ok(Self {
            backend,
            bootstrap,
            service,
            workspace,
        })
    }

    fn resubscribe(&mut self) -> Result<bool, String> {
        let bootstrap = match self.backend.snapshot_subscribe(
            vec![ResourceKey::Workspace(self.workspace.key().clone())],
            None,
        ) {
            Ok(bootstrap) => bootstrap,
            Err(error) if error.code == ErrorCode::Busy => return Ok(false),
            Err(error) => return Err(error.to_string()),
        };
        validate_snapshot(&bootstrap.snapshot, &self.service, self.workspace.key())?;
        if bootstrap.snapshot.cursor.revision < self.bootstrap.snapshot.cursor.revision {
            return Err("Replacement snapshot moved behind the observed cursor".into());
        }
        self.bootstrap = bootstrap;
        Ok(true)
    }
}

fn validate_snapshot(
    snapshot: &BackendSnapshot,
    service: &ServiceId,
    key: &WorkspaceKey,
) -> Result<(), String> {
    if &snapshot.cursor.service != service
        || service.epoch == 0
        || service.backend != key.backend
        || snapshot
            .sessions
            .iter()
            .any(|session| session.key.workspace != *key)
    {
        return Err("Daemon returned a foreign service or workspace snapshot".into());
    }
    Ok(())
}

struct Worker {
    editors: Arc<Mutex<HashMap<WorkspaceKey, super::editor::Editor>>>,
    client_directory: std::path::PathBuf,
    /// Latest Files projection the worker publishes for the UI.
    files_view: Arc<Mutex<Option<super::files::FilesView>>>,
    profile: octarium_daemon_manager::LocalProfile,
    actions: Arc<Mutex<Option<Action>>>,
    latest: Arc<Mutex<Option<Model>>>,
    request: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
    control: Option<ClientControl>,
    observation: Option<Observation>,
    model: Model,
    edits: Arc<Mutex<Vec<Edit>>>,
    applied_edits: Arc<Mutex<Vec<EditAck>>>,
    retained_edits: Vec<Edit>,
    business: Receiver<Business>,
    composers: Composers,
    snapshots: HashMap<SessionKey, Arc<SessionSnapshot>>,
    retained_snapshots: HashMap<SessionKey, Arc<SessionSnapshot>>,
    submission: u64,
    permission_submission: u64,
    permissions: Permissions,
    transcripts: Transcripts,
    stops: Stops,
    discoveries: Discoveries,
    child_inspections: ChildInspections,
    recoveries: Recoveries,
    agent_picker: AgentPicker,
    session_settings: SessionSettings,
    settings_submission: u64,
    created_sessions: Arc<Mutex<Vec<CreatedSession>>>,
    stop_submission: u64,
    agent_submission: u64,
    composing: Arc<AtomicBool>,
    recovery_resync: bool,
    files: Option<super::files::FileBrowser>,
    git: super::git::GitReader,
    files_incarnation: u64,
    files_admission_error: Option<(super::files::FilesScope, String)>,
    #[cfg(test)]
    focused: Vec<SessionKey>,
}

impl Worker {
    fn publish(&self) {
        if !self.stop.load(Ordering::Acquire)
            && self.request.load(Ordering::Acquire) == self.model.request
        {
            *self.latest.lock().expect("NSH state mailbox poisoned") = Some(self.model.clone());
            // `project_files` is the sole actor-mailbox consumer and has already
            // merged exact-scope admission errors. Mirror that same immutable
            // value for the recovering UI, not a raw actor projection.
            *self.files_view.lock().expect("Files mailbox poisoned") =
                Some(self.model.files.clone());
        }
    }

    fn connect(&mut self, request: u64) -> Result<(), String> {
        self.withdraw_files();
        self.discoveries.withdraw();
        self.child_inspections.withdraw();
        self.permissions.withdraw();
        self.recoveries.withdraw();
        self.transcripts.clear();
        self.snapshots.clear();
        self.observation = None;
        self.control = None;
        self.model = Model::connecting(request);
        self.publish();
        let control = ClientControl::connect_profile(
            self.profile.clone(),
            "octarium-ui",
            env!("CARGO_PKG_VERSION"),
        )
        .map_err(|error| error.to_string())?;
        let registry = control
            .registry()
            .and_then(|registry| registry.to_api().map_err(Into::into))
            .map_err(|error| error.to_string())?;
        let registry_service = control
            .bootstrap()
            .service
            .to_api()
            .map_err(|error| error.to_string())?;
        self.model.registry(&registry_service.backend, &registry);
        self.model.registry_service = Some(registry_service);
        self.model.registry_request = Some(request);
        self.model.connected = true;
        self.model.status = if self.model.workspaces.is_empty() {
            "Connected · no registered workspaces".into()
        } else {
            "Connected · select a workspace".into()
        };
        self.control = Some(control);
        Ok(())
    }

    fn select(&mut self, request: u64, key: WorkspaceKey) -> Result<(), String> {
        self.withdraw_files();
        self.discoveries.withdraw();
        self.child_inspections.withdraw();
        self.permissions.withdraw();
        self.recoveries.withdraw();
        // Keep inactive workspaces' source-owned reading maps. Full service
        // identity and opening incarnation still fence reuse in project().
        self.snapshots.clear();
        self.observation = None;
        self.model.request = request;
        self.model.registry_request = None;
        self.model.selected = Some(key.clone());
        self.model.sessions.clear();
        self.model.error = None;
        self.model.status = "Opening workspace observation…".into();
        self.publish();
        let control = self.control.as_ref().ok_or("Connect to the daemon first")?;
        let remote = control
            .open_workspace_key(key)
            .map_err(|error| error.to_string())?;
        let expected_daemon = control
            .bootstrap()
            .service
            .to_api()
            .map_err(|error| error.to_string())?;
        let workspace_lane_daemon = remote
            .bootstrap()
            .service
            .to_api()
            .map_err(|error| error.to_string())?;
        if workspace_lane_daemon != expected_daemon {
            return Err("Daemon service changed. Reconnect explicitly.".into());
        }
        // The acquired workspace owns a distinct service epoch. Its full
        // identity is validated against its own snapshot, not the daemon's
        // control-lane bootstrap identity.
        let observation = Observation::subscribe(remote)?;
        self.snapshots = observation
            .bootstrap
            .snapshot
            .sessions
            .iter()
            .map(|snapshot| (snapshot.key.clone(), snapshot.clone()))
            .collect();
        self.transcripts
            .retain_workspace(observation.workspace.key(), &self.snapshots);
        self.model.service = Some(observation.service.clone());
        self.model.sessions = observation
            .bootstrap
            .snapshot
            .sessions
            .iter()
            .map(|session| {
                SessionRow::from_snapshot(
                    session,
                    self.transcripts.project(&observation.service, session),
                )
            })
            .collect();
        self.model.status = format!(
            "Observing · {} retained sessions",
            self.model.sessions.len()
        );
        self.permissions
            .attach(&observation.backend, observation.workspace.key());
        self.recoveries
            .attach(&observation.backend, observation.workspace.key());
        self.recoveries
            .discover(&observation.bootstrap.snapshot.queue_recoveries);
        self.recovery_resync = false;
        self.files_incarnation = self
            .files_incarnation
            .checked_add(1)
            .ok_or("Files observation sequence exhausted")?;
        let scope = super::files::FilesScope {
            workspace: observation.workspace.key().clone(),
            request,
            incarnation: self.files_incarnation,
        };
        // An unavailable editor store must not tear down healthy session/tree
        // observations. Keep its diagnostic and let an explicit selection retry.
        let editor_result = (|| -> Result<(), String> {
            let existing = self
                .editors
                .lock()
                .map_err(|_| "Editor registry unavailable")?
                .get(&scope.workspace)
                .cloned();
            let editor_workspace = control
                .open_workspace_key(scope.workspace.clone())
                .map_err(|error| error.to_string())?;
            if let Some(editor) = existing {
                editor.attach(scope.clone(), editor_workspace)?;
            } else {
                // Reuse the detached client's actual namespace and generation.
                let store = crate::ipc::preferences::open_remote_preferences(
                    control,
                    &self.client_directory,
                    scope.workspace.backend.clone(),
                )?;
                let drafts = store.file_drafts(octarium_store::persistence::DraftScope::new(
                    scope.workspace.backend.clone(),
                    scope.workspace.workspace.clone(),
                ));
                let editor = super::editor::Editor::start(
                    scope.clone(),
                    editor_workspace,
                    Arc::new(drafts),
                    self.request.clone(),
                )?;
                self.editors
                    .lock()
                    .map_err(|_| "Editor registry unavailable")?
                    .insert(scope.workspace.clone(), editor);
            }
            Ok(())
        })();
        if let Err(error) = editor_result {
            self.model.error = Some(format!("Workspace editor unavailable: {error}"));
        }
        self.model.files.scope = Some(scope.clone());
        self.files = Some(super::files::FileBrowser::start(
            scope,
            observation.workspace.workspace_root().display().to_string(),
            observation.workspace.files(),
            self.request.clone(),
        )?);
        // Re-admit navigation only after acquisition validated this control
        // bootstrap against the workspace transport, never its observation epoch.
        self.model.registry_service = Some(expected_daemon);
        self.model.registry_request = Some(request);
        self.git.attach(
            super::git::GitScope {
                workspace: observation.workspace.key().clone(),
                request,
                incarnation: self.files_incarnation,
            },
            observation.workspace.git(),
            observation.workspace.workspace_root().to_path_buf(),
        );
        self.model.git = self.git.view.clone();
        self.observation = Some(observation);
        Ok(())
    }

    fn events(&mut self) -> Result<bool, String> {
        let Some(observation) = &mut self.observation else {
            return Ok(false);
        };
        let mut changed = false;
        // Bound each turn so workspace selection/stop cannot starve behind a stream.
        for _ in 0..64 {
            let poll = match observation.bootstrap.subscription.try_poll() {
                Ok(poll) => poll,
                Err(error) if error.code == ErrorCode::Busy => break,
                Err(error) => return Err(error.to_string()),
            };
            match poll {
                SubscriptionPoll::Empty => break,
                SubscriptionPoll::Closed => {
                    return Err("Workspace connection closed. Reconnect explicitly.".into());
                }
                SubscriptionPoll::ResyncRequired { cursor } => {
                    if cursor.service != observation.service {
                        return Err("Service changed. Reconnect explicitly.".into());
                    }
                    if !observation.resubscribe()? {
                        break;
                    }
                    self.recoveries
                        .discover(&observation.bootstrap.snapshot.queue_recoveries);
                    self.recovery_resync = false;
                    self.model.registry(
                        &observation.service.backend,
                        &observation.bootstrap.snapshot.registry,
                    );
                    self.snapshots = observation
                        .bootstrap
                        .snapshot
                        .sessions
                        .iter()
                        .map(|snapshot| (snapshot.key.clone(), snapshot.clone()))
                        .collect();
                    self.transcripts
                        .retain_workspace(observation.workspace.key(), &self.snapshots);
                    self.model.sessions = observation
                        .bootstrap
                        .snapshot
                        .sessions
                        .iter()
                        .map(|session| {
                            SessionRow::from_snapshot(
                                session,
                                self.transcripts.project(&observation.service, session),
                            )
                        })
                        .collect();
                    changed = true;
                    break;
                }
                SubscriptionPoll::Event(event) => {
                    if event.cursor.service != observation.service {
                        return Err("Foreign service event refused".into());
                    }
                    if event.cursor.revision <= observation.bootstrap.snapshot.cursor.revision {
                        continue;
                    }
                    observation.bootstrap.snapshot.cursor = event.cursor;
                    match event.value {
                        BackendEvent::QueueRecoveriesChanged => {
                            self.recovery_resync = true;
                            changed = true;
                        }
                        BackendEvent::SessionChanged(session) => {
                            if session.key.workspace != *observation.workspace.key() {
                                return Err("Foreign workspace event refused".into());
                            }
                            if let Some(row) = self
                                .model
                                .sessions
                                .iter_mut()
                                .find(|row| row.key == session.key)
                            {
                                if session.revision > row.revision {
                                    *row = SessionRow::from_snapshot(
                                        &session,
                                        self.transcripts.project(&observation.service, &session),
                                    );
                                }
                            } else {
                                self.model.sessions.push(SessionRow::from_snapshot(
                                    &session,
                                    self.transcripts.project(&observation.service, &session),
                                ));
                            }
                            if self
                                .snapshots
                                .get(&session.key)
                                .is_none_or(|previous| session.revision > previous.revision)
                            {
                                self.snapshots.insert(session.key.clone(), session);
                            }
                            changed = true;
                        }
                        BackendEvent::SessionReleased(lease) => {
                            if lease.service != observation.service
                                || lease.session.workspace != *observation.workspace.key()
                            {
                                return Err("Foreign runtime release refused".into());
                            }
                            self.model.sessions.retain(|row| {
                                row.key != lease.session || row.generation != Some(lease.generation)
                            });
                            if self.snapshots.get(&lease.session).is_some_and(|snapshot| {
                                snapshot.generation == Some(lease.generation)
                            }) {
                                self.snapshots.remove(&lease.session);
                                self.transcripts.remove(&lease.session);
                            }
                            changed = true;
                        }
                        BackendEvent::RegistryChanged(registry) => {
                            self.model.registry(&observation.service.backend, &registry);
                            changed = true;
                        }
                        BackendEvent::WorkspaceReleased(key)
                            if key == *observation.workspace.key() =>
                        {
                            return Err(
                                "Workspace observation released. Select it again to reacquire."
                                    .into(),
                            );
                        }
                        BackendEvent::Diagnostic { error, .. } => {
                            self.model.error = Some(error.to_string());
                            changed = true;
                        }
                        _ => {}
                    }
                }
            }
        }
        if self.recovery_resync && observation.resubscribe()? {
            self.recoveries
                .discover(&observation.bootstrap.snapshot.queue_recoveries);
            self.recovery_resync = false;
            self.model.registry(
                &observation.service.backend,
                &observation.bootstrap.snapshot.registry,
            );
            self.snapshots = observation
                .bootstrap
                .snapshot
                .sessions
                .iter()
                .map(|snapshot| (snapshot.key.clone(), snapshot.clone()))
                .collect();
            self.transcripts
                .retain_workspace(observation.workspace.key(), &self.snapshots);
            self.model.sessions = observation
                .bootstrap
                .snapshot
                .sessions
                .iter()
                .map(|session| {
                    SessionRow::from_snapshot(
                        session,
                        self.transcripts.project(&observation.service, session),
                    )
                })
                .collect();
            changed = true;
        }
        Ok(changed)
    }

    fn project_files(&mut self) -> bool {
        let mut view = self
            .files
            .as_ref()
            .and_then(|files| files.take())
            .unwrap_or_else(|| self.model.files.clone());
        // Ordinary tree progress cannot acknowledge a refused command. Merge its
        // separately retained diagnostic after taking the latest actor projection.
        if let Some((scope, error)) = &self.files_admission_error
            && view.scope.as_ref() == Some(scope)
        {
            view.error = Some(error.clone());
        }
        let changed = self.model.files != view;
        self.model.files = view;
        changed
    }

    fn withdraw_files(&mut self) {
        self.git.withdraw();
        self.model.git = Default::default();
        if let Some(workspace) = &self.model.selected
            && let Some(editor) = self
                .editors
                .lock()
                .ok()
                .and_then(|editors| editors.get(workspace).cloned())
        {
            editor.detach();
        }
        self.files = None;
        self.files_admission_error = None;
        self.model.files = Default::default();
    }

    fn fail(&mut self, error: String) {
        self.withdraw_files();
        self.discoveries.withdraw();
        self.child_inspections.withdraw();
        self.permissions.withdraw();
        self.recoveries.withdraw();
        self.model.error = Some(error);
        self.model.service = None;
        self.model.registry_service = None;
        self.model.registry_request = None;
        for row in &mut self.model.sessions {
            row.composer.sendable = false;
            row.stop.enabled = false;
            row.completion = Default::default();
            row.subagents.inspection.enabled = false;
            row.agent = Default::default();
            row.session_settings = Default::default();
            for permission in &mut row.permissions {
                permission.enabled = false;
                permission.status =
                    "Responding connection was withdrawn. Reconnect or select the workspace again."
                        .into();
            }
        }
        self.model.status = "Observation unavailable · reconnect or select a workspace".into();
        // Expose the failure before potentially blocking workspace-release cleanup.
        self.publish();
        self.observation = None;
    }

    fn apply_edits(&mut self) -> bool {
        // One latest value per draft slot, not one queued copy per keystroke while
        // connection IO is blocked. This lock never spans IO or draft publication.
        let incoming = std::mem::take(&mut *self.edits.lock().expect("NSH edit mailbox poisoned"));
        let mut changed = !incoming.is_empty();
        for edit in incoming {
            if let Some(previous) = self.retained_edits.iter_mut().find(|previous| {
                previous.key == edit.key
                    && previous.slot == edit.slot
                    && previous.binding == edit.binding
            }) {
                *previous = edit;
            } else {
                self.retained_edits.push(edit);
            }
        }
        for edit in std::mem::take(&mut self.retained_edits) {
            // Reserve bounded success-ACK storage before applying. If the UI
            // has not drained it yet, keep the original edit rather than apply
            // without an observable retirement path. No IO spans this lock.
            let mut acks = self
                .applied_edits
                .lock()
                .expect("NSH edit acknowledgment mailbox poisoned");
            if acks.len() >= 64 {
                self.retained_edits.push(edit);
                continue;
            }
            let ack = EditAck {
                key: edit.key.clone(),
                slot: edit.slot,
                binding: edit.binding,
                restoration: edit.restoration,
                version: edit.version,
            };
            match apply_edit_ack(&mut self.composers, ack, edit.text.clone()) {
                Ok(ack) => {
                    acks.push(ack);
                    changed = true;
                }
                Err(error) => {
                    changed |= self.model.error.as_ref() != Some(&error);
                    self.model.error = Some(error);
                    self.retained_edits.push(edit);
                }
            }
        }
        changed
    }

    fn commands(&mut self) -> bool {
        self.dispatch_commands(
            self.observation
                .as_ref()
                .map(|observation| observation.backend.clone()),
        )
    }

    fn dispatch_commands(&mut self, backend: Option<BackendHandle>) -> bool {
        let mut changed = false;
        for _ in 0..16 {
            let command = match self.business.try_recv() {
                Ok(command) => command,
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => break,
            };
            changed = true;
            if let Business::SessionSettings(_, intent) = &command {
                self.settings_submission = self.settings_submission.max(intent.submission);
            }
            if let Business::NewAgentSession(_, intent) = &command {
                self.agent_submission = self.agent_submission.max(intent.submission);
            }
            if let Business::Send(_, intent) = &command {
                // Acknowledge every admitted UI click, including refusals after
                // navigation/EOF. This acknowledgment is not a delivery receipt.
                self.submission = self.submission.max(intent.submission);
                self.composers
                    .acknowledge_submission(&intent.key, intent.submission);
            }
            if let Business::StopWork(_, intent) = &command {
                self.stop_submission = self.stop_submission.max(intent.submission);
            }
            if let Business::DiscoverCommands(_, intent) = &command {
                self.discoveries
                    .acknowledge_submission(&intent.target.session, intent.submission);
            }
            if let Business::Decide(_, intent) = &command {
                // This is only click processing acknowledgment, never approval success.
                self.permission_submission = self.permission_submission.max(intent.submission);
            }
            // Local draft custody survives observation replacement/disconnection.
            // Never retarget a captured removal through the current selection.
            let command = match command {
                Business::Git(intent) => {
                    if self.request.load(Ordering::Acquire) == intent.scope.request {
                        self.git.submit(*intent);
                        self.model.git = self.git.view.clone();
                    }
                    continue;
                }
                Business::Files(intent) => {
                    if self.model.files.scope.as_ref() != Some(&intent.scope)
                        || self.request.load(Ordering::Acquire) != intent.scope.request
                    {
                        continue;
                    }
                    // Only a new interaction in this exact scope clears its refusal.
                    let scope = intent.scope.clone();
                    self.files_admission_error = None;
                    self.model.files.error = None;
                    let result = self
                        .files
                        .as_ref()
                        .ok_or_else(|| "Files observation unavailable".to_owned())
                        .and_then(|files| files.submit(intent));
                    if let Err(error) = result {
                        self.model.files.error = Some(error.clone());
                        self.files_admission_error = Some((scope, error));
                    }
                    continue;
                }
                Business::RemoveAttachment(intent) => {
                    if self.composing.load(Ordering::Acquire) {
                        self.model.error =
                            Some("Attachment removal is unavailable during composition".into());
                    } else {
                        self.apply_edits();
                        if let Err(error) = self.composers.remove_attachment(intent) {
                            self.model.error = Some(error);
                        }
                    }
                    continue;
                }
                command => command,
            };
            let request = match &command {
                Business::SessionSettings(request, _)
                | Business::NewAgentSession(request, _)
                | Business::Focus(request, _)
                | Business::Send(request, _)
                | Business::Decide(request, _)
                | Business::StopWork(request, _)
                | Business::InspectChild(request, _)
                | Business::DiscoverCommands(request, _)
                | Business::Bound(request, _, _, _) => *request,
                Business::RemoveAttachment(_) | Business::Files(_) | Business::Git(_) => {
                    unreachable!("handled local mutation")
                }
            };
            if request != self.request.load(Ordering::Acquire)
                || request != self.model.request
                || backend.is_none()
            {
                match command {
                    Business::Send(_, intent) => self.composers.feedback(&intent.key, "Delivery was not submitted because the connection changed. Review the current draft before sending.".into()),
                    Business::StopWork(_, _) => self.model.error = Some("Stop was not submitted because the connection changed.".into()),
                    Business::Decide(_, _) => self.model.error = Some("Permission response was not submitted because the connection changed. Review the latest request.".into()),
                    _ => {}
                }
                continue; // A stale UI intent is never retargeted into a new connection.
            }
            self.apply_edits();
            let backend = backend.as_ref().expect("checked observation backend");
            match command {
                Business::Bound(_, key, binding, restoration) => self
                    .composers
                    .acknowledge_binding(&key, binding, restoration),
                Business::Focus(_, key) if self.snapshots.contains_key(&key) => {
                    #[cfg(test)]
                    self.focused.push(key.clone());
                    if let Err(error) = self.composers.focus(backend, &key) {
                        self.model.error = Some(error);
                    }
                }
                Business::SessionSettings(_, intent) => {
                    if self.composing.load(Ordering::Acquire) {
                        self.model.error =
                            Some("Settings are unavailable during composition".into());
                        continue;
                    }
                    let result = self
                        .snapshots
                        .get(&intent.target.session)
                        .zip(
                            self.model
                                .workspaces
                                .iter()
                                .find(|row| row.key == intent.target.session.workspace),
                        )
                        .ok_or_else(|| {
                            "Settings source session or project is no longer observed".to_owned()
                        })
                        .and_then(|(snapshot, project)| {
                            self.session_settings.submit(
                                backend,
                                snapshot,
                                request,
                                &project.project_id,
                                *intent,
                            )
                        });
                    if let Err(error) = result {
                        self.model.error = Some(error);
                    }
                }
                Business::NewAgentSession(_, intent) => {
                    if self.composing.load(Ordering::Acquire) {
                        self.model.error =
                            Some("New session is unavailable during composition".into());
                        continue;
                    }
                    let project = self
                        .model
                        .workspaces
                        .iter()
                        .find(|row| row.key == intent.target.session.workspace)
                        .map(|row| &row.project_id);
                    let result = self
                        .snapshots
                        .get(&intent.target.session)
                        .zip(project)
                        .ok_or_else(|| "Source session or project is no longer observed".to_owned())
                        .and_then(|(snapshot, project)| {
                            self.agent_picker
                                .submit(backend, snapshot, request, project, *intent)
                        });
                    if let Err(error) = result {
                        self.model.error = Some(error);
                    }
                }
                Business::Send(_, intent) => {
                    if self.composing.load(Ordering::Acquire) {
                        self.composers.feedback(
                            &intent.key,
                            "Delivery was not submitted during native composition".into(),
                        );
                        continue;
                    }
                    let key = intent.key.clone();
                    self.composers
                        .acknowledge_submission(&key, intent.submission);
                    let result = self
                        .snapshots
                        .get(&key)
                        .ok_or_else(|| "Session is no longer observed".into())
                        .and_then(|snapshot| self.composers.send(backend, snapshot, intent));
                    if let Err(error) = result {
                        self.composers.feedback(&key, error);
                    }
                }
                Business::StopWork(_, intent) => {
                    if self.composing.load(Ordering::Acquire) {
                        self.model.error =
                            Some("Stop was not submitted during native composition.".into());
                        continue;
                    }
                    let result = self
                        .snapshots
                        .get(&intent.target.lease.session)
                        .ok_or_else(|| "Stop session is no longer observed".into())
                        .and_then(|snapshot| self.stops.submit(backend, snapshot, intent));
                    if let Err(error) = result {
                        self.model.error = Some(error);
                    }
                }
                Business::InspectChild(_, intent) => {
                    let feedback = intent.clone();
                    let key = intent.scope.lease.session.clone();
                    let result = self
                        .snapshots
                        .get(&key)
                        .ok_or_else(|| "Inspection session is no longer observed".to_owned())
                        .and_then(|snapshot| {
                            self.child_inspections
                                .submit(backend, request, snapshot, intent)
                        });
                    if let Err(error) = result {
                        self.child_inspections.feedback(feedback, error);
                    }
                }
                Business::DiscoverCommands(_, intent) => {
                    let result = self
                        .snapshots
                        .get(&intent.target.session)
                        .ok_or_else(|| "Discovery session is no longer observed".into())
                        .and_then(|snapshot| {
                            self.discoveries.submit(backend, snapshot, request, intent)
                        });
                    if let Err(error) = result {
                        self.model.error = Some(error);
                    }
                }
                Business::Decide(_, intent) => {
                    let result = self
                        .snapshots
                        .get(&intent.target.session)
                        .ok_or_else(|| "Permission session is no longer observed".into())
                        .and_then(|snapshot| self.permissions.decide(backend, snapshot, intent));
                    if let Err(error) = result {
                        self.model.error = Some(error);
                    }
                }
                _ => {}
            }
        }
        changed
    }

    fn poll_agent_results(&mut self) -> bool {
        let changed = self.agent_picker.tick() | self.session_settings.tick();
        self.created_sessions
            .lock()
            .expect("NSH created session mailbox poisoned")
            .extend(self.agent_picker.take_created());
        changed
    }

    fn project_sessions(&mut self) {
        if let Some(service) = &self.model.service {
            for snapshot in self.snapshots.values() {
                self.permissions.reconcile(service, snapshot);
            }
        }
        self.model.submission = self.submission;
        self.model.permission_submission = self.permission_submission;
        self.model.stop_submission = self.stop_submission;
        self.model.agent_submission = self.agent_submission;
        self.model.settings_submission = self.settings_submission;
        for row in &mut self.model.sessions {
            if let Some(snapshot) = self.snapshots.get(&row.key) {
                row.subagents.inspection = self.child_inspections.view(
                    self.model.request,
                    self.model.service.as_ref(),
                    snapshot,
                );
                row.composer = self.composers.view(snapshot, self.model.service.as_ref());
                row.session_settings = self.session_settings.view(
                    snapshot,
                    self.model.service.as_ref(),
                    self.model.request,
                    self.model
                        .workspaces
                        .iter()
                        .find(|workspace| workspace.key == snapshot.key.workspace)
                        .map(|workspace| &workspace.project_id),
                );
                row.agent = self.agent_picker.view(
                    snapshot,
                    self.model.service.as_ref(),
                    self.model.request,
                    self.model
                        .workspaces
                        .iter()
                        .find(|workspace| workspace.key == snapshot.key.workspace)
                        .map(|workspace| &workspace.project_id),
                );
                row.completion = self.discoveries.view(
                    snapshot,
                    self.model.service.as_ref(),
                    self.model.request,
                );
                if self.model.service.is_some() {
                    row.stop = self.stops.view(snapshot, self.model.service.as_ref());
                } else {
                    row.stop.enabled = false;
                }
                row.recovery_status = self.recoveries.status(&row.key);
                if self.model.service.is_some() {
                    row.permissions = self.permissions.view(snapshot, self.model.service.as_ref());
                }
            } else {
                row.composer.sendable = false;
            }
        }
    }

    fn run(mut self) {
        if let Err(error) = self.connect(1) {
            self.fail(error);
        }
        self.publish();
        let mut stopping_at = None;
        loop {
            let stopping = self.stop.load(Ordering::Acquire);
            let mut changed = self.apply_edits();
            changed |= self.composers.tick();
            changed |= self.permissions.tick();
            if stopping {
                self.withdraw_files();
                self.discoveries.withdraw();
                self.child_inspections.withdraw();
                self.permissions.withdraw();
                let deadline =
                    *stopping_at.get_or_insert_with(|| Instant::now() + Duration::from_secs(5));
                if (self.retained_edits.is_empty()
                    && self.composers.is_settled()
                    && self.permissions.is_settled()
                    && self.stops.is_settled()
                    && self.discoveries.is_settled()
                    && self.child_inspections.is_settled()
                    && self.agent_picker.is_settled()
                    && self.session_settings.is_settled()
                    && self.recoveries.is_settled())
                    || Instant::now() >= deadline
                {
                    break;
                }
            } else {
                let action = self
                    .actions
                    .lock()
                    .expect("NSH action mailbox poisoned")
                    .take();
                if let Some(action) = action {
                    // Draft owners and original observers outlive connection
                    // replacement. A disk error must not prevent reconnecting.
                    let result = match action {
                        Action::Connect(request) => self.connect(request),
                        Action::Select(request, key) => self.select(request, key),
                    };
                    if let Err(error) = result {
                        self.fail(error);
                    }
                    changed = true;
                } else {
                    match self.events() {
                        Ok(events_changed) => changed |= events_changed,
                        Err(error) => {
                            self.fail(error);
                            changed = true;
                        }
                    }
                }
                for snapshot in self.snapshots.values() {
                    changed |= self
                        .composers
                        .fence_context(snapshot, self.model.service.as_ref());
                }
                self.discoveries.reconcile(
                    self.model.request,
                    self.model.service.as_ref(),
                    &self.snapshots,
                );
                changed |= self.commands();
            }
            changed |= self.project_files();
            changed |= self.git.tick();
            if self.model.git != self.git.view {
                self.model.git = self.git.view.clone();
                changed = true;
            }
            changed |= self.apply_edits();
            let pinned = self.composing.load(Ordering::Acquire) || !self.retained_edits.is_empty();
            for snapshot in self.snapshots.values() {
                changed |= self
                    .composers
                    .reconcile(snapshot, self.model.service.as_ref(), pinned);
            }
            self.retained_snapshots.extend(
                self.snapshots
                    .iter()
                    .map(|(key, snapshot)| (key.clone(), snapshot.clone())),
            );
            changed |= self.child_inspections.tick();
            changed |= self.child_inspections.reconcile(
                self.model.request,
                self.model.service.as_ref(),
                &self.snapshots,
            );
            changed |= self.discoveries.tick();
            changed |= self.poll_agent_results();
            changed |= self.stops.tick();
            changed |= self
                .stops
                .restore(&mut self.composers, &self.retained_snapshots, pinned);
            for key in self.stops.observed() {
                self.recoveries.discover_key(key);
            }
            changed |= self.recoveries.tick(
                &mut self.composers,
                &self.retained_snapshots,
                pinned,
                stopping,
            );
            if changed {
                self.project_sessions();
                self.publish();
            }
            thread::sleep(POLL_INTERVAL);
        }
        // Accepted draft writes outlive their observers. Cleanup never joins on the UI.
        // Process termination is not a flush barrier; an unsaved notice is not durability.
        self.discoveries.withdraw();
        self.child_inspections.withdraw();
        self.permissions.withdraw();
        self.recoveries.withdraw();
        self.observation = None;
        self.control = None;
    }
}

#[cfg(test)]
pub(in crate::nsh) struct AgentFixture {
    worker: Worker,
    backend: BackendHandle,
    pub(in crate::nsh) connection: Option<Connection>,
    pub(in crate::nsh) requests:
        octarium_api::requests::RequestReceiver<octarium_api::Command, octarium_api::CommandResult>,
}
#[cfg(test)]
impl AgentFixture {
    pub(in crate::nsh) fn new() -> Self {
        let (mut worker, business) = support::worker();
        let (service, snapshot, project) = super::agent::picker::tests::fixture();
        let (backend, requests) = super::agent::picker::tests::queued_backend(&service);
        worker.model.service = Some(service);
        worker.model.selected = Some(snapshot.key.workspace.clone());
        worker
            .model
            .workspaces
            .push(crate::nsh::model::WorkspaceRow {
                key: snapshot.key.workspace.clone(),
                title: "Fixture".into(),
                project: "Project".into(),
                project_id: project,
            });
        let connection = Connection {
            editors: worker.editors.clone(),
            files_view: Arc::new(Mutex::new(None)),
            actions: worker.actions.clone(),
            latest: worker.latest.clone(),
            request: worker.request.clone(),
            stop: worker.stop.clone(),
            edits: worker.edits.clone(),
            applied_edits: worker.applied_edits.clone(),
            edit_sequence: AtomicU64::new(0),
            created_sessions: worker.created_sessions.clone(),
            composing: worker.composing.clone(),
            business,
        };
        let mut fixture = Self {
            worker,
            backend,
            connection: Some(connection),
            requests,
        };
        fixture.snapshot(snapshot);
        fixture
    }
    pub(in crate::nsh) fn snapshot(&mut self, snapshot: SessionSnapshot) {
        let key = snapshot.key.clone();
        let mut drafts = octarium_domain::ConversationDrafts {
            prompt: "source caption 中文".into(),
            ..Default::default()
        };
        drafts
            .prompt_images
            .push(octarium_domain::session::PromptImage {
                mime_type: "image/png".into(),
                data: "YQ==".into(),
                display_name: Some("source.png".into()),
            });
        self.worker.composers.insert_loaded_test_draft(
            key.clone(),
            Arc::new(NoDisk),
            octarium_api::SessionDraft::new(1, drafts, vec![]),
        );
        self.worker
            .model
            .sessions
            .push(SessionRow::from_snapshot(&snapshot, Arc::new(Vec::new())));
        self.worker.snapshots.insert(key, Arc::new(snapshot));
        self.project();
    }
    pub(in crate::nsh) fn turn(&mut self) {
        self.worker.dispatch_commands(Some(self.backend.clone()));
        self.worker.poll_agent_results();
        self.worker.composers.tick();
        self.project();
    }
    fn project(&mut self) {
        self.worker.project_sessions();
        self.worker.publish();
    }
    pub(in crate::nsh) fn focused(&self) -> &[SessionKey] {
        &self.worker.focused
    }

    pub(in crate::nsh) fn fill_business(&self, connection: &Connection) {
        for _ in 0..16 {
            connection
                .business
                .try_send(Business::Focus(
                    0,
                    self.worker.model.sessions[0].key.clone(),
                ))
                .unwrap_or_else(|_| panic!("fill business queue"));
        }
    }
    pub(in crate::nsh) fn disable_choice(&mut self) {
        let snapshot = Arc::make_mut(self.worker.snapshots.values_mut().next().unwrap());
        snapshot.settings.controls.agent.as_mut().unwrap().choices[0].enabled = false;
    }
    pub(in crate::nsh) fn change_project(&mut self) {
        self.worker.model.workspaces[0].project_id =
            octarium_domain::workspace::ProjectId::from_persisted_path(std::path::Path::new(
                "/tmp/changed-agent-project",
            ))
            .unwrap();
        self.project();
    }
}
#[cfg(test)]
struct NoDisk;
#[cfg(test)]
impl octarium_api::SessionDraftPersistence for NoDisk {
    fn load(
        &self,
        _: SessionKey,
    ) -> Result<octarium_api::RequestHandle<octarium_api::SessionDraft>, octarium_api::BackendError>
    {
        panic!("loaded fixture must not read user stores")
    }
    fn commit(
        &self,
        _: SessionKey,
        _: u64,
        _: octarium_domain::ConversationDrafts,
        _: Vec<octarium_api::QueueRecoveryKey>,
    ) -> Result<octarium_api::RequestHandle<octarium_api::SessionDraft>, octarium_api::BackendError>
    {
        panic!("picker must not write source drafts")
    }
}

#[cfg(test)]
mod support;

#[cfg(test)]
mod tests {
    use super::{support::worker, *};

    #[test]
    fn discovery_business_acknowledges_stale_click_and_projects_live_catalog_without_edits() {
        let (mut worker, business) = worker();
        let service = ServiceId {
            backend: octarium_api::BackendId::parse("worker-discovery").unwrap(),
            epoch: 3,
        };
        let key = SessionKey {
            workspace: WorkspaceKey {
                backend: service.backend.clone(),
                workspace: octarium_domain::workspace::WorkspaceId::new(),
            },
            session: octarium_domain::SessionId::new("test"),
        };
        let mut snapshot = super::super::draft::composer::test_snapshot(&key);
        worker.model.service = Some(service.clone());
        worker
            .model
            .sessions
            .push(SessionRow::from_snapshot(&snapshot, Arc::new(Vec::new())));
        worker
            .snapshots
            .insert(key.clone(), Arc::new(snapshot.clone()));
        worker.project_sessions();
        let target = worker.model.sessions[0].completion.target.clone().unwrap();
        assert!(worker.model.sessions[0].completion.inventory.is_none());
        business
            .try_send(Business::DiscoverCommands(
                2,
                DiscoveryIntent {
                    submission: 7,
                    target,
                },
            ))
            .unwrap_or_else(|_| panic!("test mailbox"));
        assert!(worker.commands());
        worker.project_sessions();
        assert_eq!(worker.model.sessions[0].completion.submission, 7);
        snapshot.commands = Some(octarium_api::snapshots::SessionCommandInventory::new(
            4,
            vec![],
        ));
        worker.snapshots.insert(key, Arc::new(snapshot));
        worker.project_sessions();
        let catalog = worker.model.sessions[0]
            .completion
            .inventory
            .as_ref()
            .unwrap();
        assert_eq!(catalog.version, Some(4));
        assert!(catalog.commands.is_empty());
        assert!(worker.retained_edits.is_empty());
        worker.fail("test observation withdrawn".into());
        assert!(worker.model.sessions[0].completion.target.is_none());
        assert!(worker.model.sessions[0].completion.inventory.is_none());
    }
    #[test]
    fn agent_worker_projects_exact_advertisement_and_acknowledges_stale_intent_without_draft_edits()
    {
        let (mut worker, business) = worker();
        let (service, snapshot, project) = super::super::agent::picker::tests::fixture();
        worker.model.service = Some(service.clone());
        worker
            .model
            .workspaces
            .push(crate::nsh::model::WorkspaceRow {
                key: snapshot.key.workspace.clone(),
                title: "workspace".into(),
                project: "project".into(),
                project_id: project,
            });
        worker
            .model
            .sessions
            .push(SessionRow::from_snapshot(&snapshot, Arc::new(Vec::new())));
        worker
            .snapshots
            .insert(snapshot.key.clone(), Arc::new(snapshot.clone()));
        worker.project_sessions();
        let view = worker.model.sessions[0].agent.clone();
        assert_eq!(view.control, snapshot.settings.controls.agent);
        let intent = AgentIntent {
            target: view.target.unwrap(),
            choice: view.control.unwrap().choices[0].clone(),
            submission: 7,
        };
        business
            .try_send(Business::NewAgentSession(2, Box::new(intent)))
            .unwrap_or_else(|_| panic!("fixture mailbox"));
        worker.commands();
        worker.project_sessions();
        assert_eq!(worker.model.agent_submission, 7);
        assert!(worker.retained_edits.is_empty());
        worker.fail("fixture disconnect".into());
        assert!(!worker.model.sessions[0].agent.enabled);
    }
}

// Restored independently of the UI: exercises the production directory actor
// and connection admission/projection path without mounting native views.
#[cfg(test)]
mod files_tests;
