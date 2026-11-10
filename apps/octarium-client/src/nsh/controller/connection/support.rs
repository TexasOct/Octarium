//! Shared connection-worker fixture. Never connects or opens user draft stores.
use super::*;

pub(super) fn worker() -> (Worker, SyncSender<Business>) {
    let (business, commands) = mpsc::sync_channel(16);
    (
        Worker {
            editors: Arc::new(Mutex::new(HashMap::new())),
            client_directory: std::path::PathBuf::from("/unused-client-test"),
            files_view: Arc::new(Mutex::new(None)),
            profile: octarium_daemon_manager::LocalProfile::attach("/unused-controller-test"),
            actions: Arc::new(Mutex::new(None)),
            latest: Arc::new(Mutex::new(None)),
            request: Arc::new(AtomicU64::new(3)),
            stop: Arc::new(AtomicBool::new(false)),
            control: None,
            observation: None,
            model: Model::connecting(3),
            edits: Arc::new(Mutex::new(Vec::new())),
            applied_edits: Arc::new(Mutex::new(Vec::new())),
            retained_edits: Vec::new(),
            business: commands,
            composers: Composers::without_persistence(),
            snapshots: HashMap::new(),
            retained_snapshots: HashMap::new(),
            submission: 0,
            permission_submission: 0,
            permissions: Permissions::default(),
            transcripts: Transcripts::default(),
            stops: Stops::default(),
            discoveries: Discoveries::default(),
            recoveries: Recoveries::default(),
            stop_submission: 0,
            agent_submission: 0,
            agent_picker: AgentPicker::default(),
            created_sessions: Arc::new(Mutex::new(Vec::new())),
            composing: Arc::new(AtomicBool::new(false)),
            recovery_resync: false,
            files: None,
            files_incarnation: 0,
            files_admission_error: None,
            focused: Vec::new(),
        },
        business,
    )
}
