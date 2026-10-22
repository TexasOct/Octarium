//! Workspace-scoped editor drafts, stored separately from GUI metadata and project files.
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::domain::workspace::{WorkspaceFileId, WorkspaceId};
use crate::files::service::{
    FileFingerprint, LineEnding, MAX_EDITABLE_BYTES, validate_text_for_save,
};

use super::store::{UiMetadataStore, write_atomic_with_names};

const VERSION: u32 = 1;
// JSON can escape each byte in both the editor and baseline text as six bytes.
const MAX_RECORD_BYTES: u64 = MAX_EDITABLE_BYTES * 12 + 16384;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    version: u32,
    draft: FileDraft,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DraftSourceState {
    Dirty,
    Restored,
    Conflict { actual: FileFingerprint },
    Deleted,
    Failed,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FileDraft {
    pub workspace_id: WorkspaceId,
    pub file_id: WorkspaceFileId,
    pub revision: u64,
    pub text: String,
    pub baseline_text: Option<String>,
    pub baseline_fingerprint: Option<FileFingerprint>,
    pub line_ending: LineEnding,
    pub source_state: DraftSourceState,
}

impl FileDraft {
    pub fn validate(&self, workspace: &WorkspaceId) -> Result<()> {
        if &self.workspace_id != workspace {
            bail!("draft belongs to a different workspace");
        }
        validate_text_for_save(&self.text).context("draft text exceeds editor limits")?;
        if let Some(text) = &self.baseline_text {
            validate_text_for_save(text).context("draft baseline exceeds editor limits")?;
        }
        if self.baseline_text.is_some() != self.baseline_fingerprint.is_some() {
            bail!("draft baseline is incomplete");
        }
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub struct DraftStore {
    root: PathBuf,
}

impl DraftStore {
    pub fn default_store() -> Self {
        Self::for_metadata_path(&UiMetadataStore::default_path())
    }

    pub fn for_metadata_path(path: &Path) -> Self {
        Self::new(path.with_file_name("drafts-v1"))
    }

    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// The directory this store owns. The desktop uses it to place the legacy
    /// `drafts-v1` tree beside the metadata document and to keep it intact as
    /// the migration rollback input.
    pub fn root(&self) -> &Path {
        &self.root
    }

    fn workspace_dir(&self, workspace: &WorkspaceId) -> PathBuf {
        self.root.join(hex_digest(workspace.as_str().as_bytes()))
    }

    fn path(&self, workspace: &WorkspaceId, file: &WorkspaceFileId) -> PathBuf {
        self.workspace_dir(workspace)
            .join(format!("{}.json", hex_digest(file.to_string().as_bytes())))
    }

    pub fn save(&self, draft: &FileDraft) -> Result<()> {
        draft.validate(&draft.workspace_id)?;
        let path = self.path(&draft.workspace_id, &draft.file_id);
        let bytes = serde_json::to_vec(&Record {
            version: VERSION,
            draft: draft.clone(),
        })?;
        if bytes.len() as u64 > MAX_RECORD_BYTES {
            bail!("draft record exceeds {MAX_RECORD_BYTES} bytes");
        }
        fs::create_dir_all(path.parent().expect("draft directory"))?;
        // Reuse the metadata store's synced temporary-file and atomic rename protocol.
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        write_atomic_with_names(&path, &bytes, || {
            path.with_extension(format!(
                "{}.{}.tmp",
                std::process::id(),
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ))
        })
    }

    pub fn load(
        &self,
        workspace: &WorkspaceId,
        file: &WorkspaceFileId,
    ) -> Result<Option<FileDraft>> {
        let path = self.path(workspace, file);
        let mut handle = match File::open(&path) {
            Ok(handle) => handle,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        if handle.metadata()?.len() > MAX_RECORD_BYTES {
            bail!("draft record is oversized: {}", path.display());
        }
        let mut bytes = Vec::new();
        handle
            .by_ref()
            .take(MAX_RECORD_BYTES + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_RECORD_BYTES {
            bail!("draft record is oversized: {}", path.display());
        }
        let record: Record = serde_json::from_slice(&bytes).context("invalid draft record")?;
        if record.version != VERSION {
            bail!("unsupported draft version");
        }
        let draft = record.draft;
        draft.validate(workspace)?;
        if &draft.file_id != file {
            bail!("draft file identity mismatch");
        }
        Ok(Some(draft))
    }

    /// Invalid records do not block mounting the remaining tabs.
    pub fn load_workspace(&self, workspace: &WorkspaceId) -> (Vec<FileDraft>, Vec<String>) {
        let mut drafts = Vec::new();
        let mut errors = Vec::new();
        let entries = match fs::read_dir(self.workspace_dir(workspace)) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return (drafts, errors),
            Err(error) => return (drafts, vec![error.to_string()]),
        };
        for entry in entries {
            match entry {
                Ok(entry) if entry.path().extension().is_some_and(|ext| ext == "json") => {
                    let path = entry.path();
                    match self.load_path(workspace, &path) {
                        Ok(draft) => drafts.push(draft),
                        Err(error) => errors.push(format!("{}: {error}", path.display())),
                    }
                }
                Ok(_) => {}
                Err(error) => errors.push(error.to_string()),
            }
        }
        (drafts, errors)
    }

    fn load_path(&self, workspace: &WorkspaceId, path: &Path) -> Result<FileDraft> {
        let name = path
            .file_stem()
            .and_then(|name| name.to_str())
            .context("invalid draft name")?;
        let mut file = File::open(path)?;
        if file.metadata()?.len() > MAX_RECORD_BYTES {
            bail!("oversized draft");
        }
        let mut bytes = Vec::new();
        file.by_ref()
            .take(MAX_RECORD_BYTES + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_RECORD_BYTES {
            bail!("oversized draft");
        }
        let record: Record = serde_json::from_slice(&bytes)?;
        if record.version != VERSION {
            bail!("unsupported draft version");
        }
        let draft = record.draft;
        draft.validate(workspace)?;
        if hex_digest(draft.file_id.to_string().as_bytes()) != name {
            bail!("draft filename does not match file identity");
        }
        Ok(draft)
    }

    /// A clean save may include edits made after the last persisted snapshot.
    /// Never delete a snapshot written for a newer editor revision.
    pub fn remove_through_revision(
        &self,
        workspace: &WorkspaceId,
        file: &WorkspaceFileId,
        revision: u64,
    ) -> Result<()> {
        if self
            .load(workspace, file)?
            .is_some_and(|draft| draft.revision <= revision)
        {
            let path = self.path(workspace, file);
            fs::remove_file(path)?;
        }
        Ok(())
    }
}

fn hex_digest(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut hex = String::with_capacity(64);
    for byte in Sha256::digest(bytes) {
        write!(hex, "{byte:02x}").expect("hex formatting");
    }
    hex
}

#[cfg(test)]
mod tests {
    use super::{DraftSourceState, DraftStore, FileDraft};
    use crate::domain::workspace::{WorkspaceFileId, WorkspaceId};
    use crate::files::service::LineEnding;

    #[test]
    fn invalid_and_unwritable_records_do_not_replace_a_saved_draft() {
        let dir = tempfile::tempdir().unwrap();
        let store = DraftStore::new(dir.path().join("drafts"));
        let workspace = WorkspaceId::new();
        let file = WorkspaceFileId::new("src/main.rs").unwrap();
        let mut draft = FileDraft {
            workspace_id: workspace.clone(),
            file_id: file.clone(),
            revision: 1,
            text: "retained".into(),
            baseline_text: None,
            baseline_fingerprint: None,
            line_ending: LineEnding::Lf,
            source_state: DraftSourceState::Dirty,
        };
        store.save(&draft).unwrap();
        draft.text = "\n".repeat(crate::files::service::MAX_EDITABLE_LOGICAL_LINES);
        assert!(store.save(&draft).is_err());
        assert_eq!(
            store.load(&workspace, &file).unwrap().unwrap().text,
            "retained"
        );
        let blocked = dir.path().join("not-a-directory");
        std::fs::write(&blocked, "occupied").unwrap();
        assert!(
            DraftStore::new(blocked)
                .save(&draft_with_text(draft, "valid"))
                .is_err()
        );
    }

    fn draft_with_text(mut draft: FileDraft, text: &str) -> FileDraft {
        draft.text = text.into();
        draft
    }

    #[test]
    fn isolated_round_trip_and_revision_cleanup() {
        let dir = tempfile::tempdir().unwrap();
        let store = DraftStore::new(dir.path());
        let a = WorkspaceId::new();
        let b = WorkspaceId::new();
        let file = WorkspaceFileId::new("src/main.rs").unwrap();
        let draft = |workspace_id, text: &str| FileDraft {
            workspace_id,
            file_id: file.clone(),
            revision: 4,
            text: text.into(),
            baseline_text: None,
            baseline_fingerprint: None,
            line_ending: LineEnding::Lf,
            source_state: DraftSourceState::Dirty,
        };
        store.save(&draft(a.clone(), "A")).unwrap();
        store.save(&draft(b.clone(), "B")).unwrap();
        store.remove_through_revision(&a, &file, 3).unwrap();
        assert_eq!(store.load(&a, &file).unwrap().unwrap().text, "A");
        store.remove_through_revision(&a, &file, 4).unwrap();
        assert!(store.load(&a, &file).unwrap().is_none());
        assert_eq!(store.load_workspace(&b).0[0].text, "B");
        // Saving edits made after restoration must clear the older snapshot.
        store.save(&draft(a.clone(), "older snapshot")).unwrap();
        store.remove_through_revision(&a, &file, 5).unwrap();
        assert!(store.load(&a, &file).unwrap().is_none());
        // A later capture must survive an earlier save's delayed cleanup.
        let mut newer = draft(a.clone(), "newer snapshot");
        newer.revision = 7;
        store.save(&newer).unwrap();
        store.remove_through_revision(&a, &file, 5).unwrap();
        assert_eq!(
            store.load(&a, &file).unwrap().unwrap().text,
            "newer snapshot"
        );
    }
}
