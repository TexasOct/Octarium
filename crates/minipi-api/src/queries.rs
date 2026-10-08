use crate::{commands::ReleasePreparation, files::*, identity::*, snapshots::*};
use minipi_domain::workspace::WorkspaceFileId;

#[derive(Clone, Debug)]
pub enum Query {
    Registry,
    DiscoverSessions {
        workspace: WorkspaceKey,
    },
    Session {
        session: SessionKey,
    },
    History {
        session: SessionKey,
        since: Option<String>,
    },
    Settings {
        session: SessionKey,
    },
    ResolveFile {
        workspace: WorkspaceKey,
        path: WorkspaceFileId,
    },
    ListDirectory {
        workspace: WorkspaceKey,
        path: Option<WorkspaceFileId>,
    },
    PreviewFile {
        file: FileKey,
    },
    LoadFile {
        file: FileKey,
        generation: u64,
    },
    StatFile {
        file: FileKey,
        generation: u64,
    },
    ValidateWorkspaceRelease {
        token: PreparationToken,
    },
    WorkspaceReleaseProgress {
        token: PreparationToken,
    },
    RequestOutcome {
        request: RequestId,
    },
}
#[derive(Clone, Debug)]
pub enum QueryResult {
    Registry(RegistrySnapshot),
    Sessions(Vec<SessionRecord>),
    Session(Box<SessionSnapshot>),
    History(minipi_domain::session::history::HistoryBatch),
    Settings(Box<SettingsSnapshot>),
    FileResolved(FileKey),
    Directory(Vec<DirectoryEntry>),
    Preview(Preview),
    FileLoaded {
        generation: u64,
        text: EditableText,
    },
    FileStat {
        file: FileKey,
        generation: u64,
        fingerprint: FileFingerprint,
    },
    ReleaseValidated(ReleasePreparation),
    ReleaseProgress(ReleaseProgress),
    RequestOutcome(crate::requests::RetainedOutcome),
}
