use std::borrow::Cow;
use std::fs::{self};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
#[cfg(unix)]
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context as _, Result, anyhow};
use sha2::{Digest, Sha256};

use crate::domain::workspace::{
    IdentityError, RestorePathError, RestoredPathStatus, WorkspaceFileId, WorkspaceId,
    WorkspaceRestoreResolver,
};

pub const MAX_PREVIEW_BYTES: u64 = 1024 * 1024;
pub const MAX_EDITABLE_BYTES: u64 = 1024 * 1024;
pub const MAX_EDITABLE_LOGICAL_LINES: usize = 50_000;
pub(crate) const DEFAULT_HISTORY_PREVIEW_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Debug, PartialEq, Eq)]
enum PreviewRead {
    Complete(Vec<u8>),
    Oversized,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorkspaceError {
    Denied,
    Missing,
    Unreadable(String),
}

pub use minipi_domain::files::{FileFingerprint, LineEnding};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EditableText {
    pub file_id: WorkspaceFileId,
    pub text: String,
    pub fingerprint: FileFingerprint,
    pub line_ending: LineEnding,
    pub logical_lines: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FileConflict {
    pub expected: FileFingerprint,
    pub actual: FileFingerprint,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum FileOperationError {
    Denied,
    Missing,
    NotRegularFile,
    UnsupportedEncoding,
    Binary,
    Oversized {
        size: u64,
        limit: u64,
    },
    TooManyLines {
        lines: usize,
        limit: usize,
    },
    /// The on-disk file no longer matches the expected fingerprint.
    ///
    /// Boxed so a `Result<_, FileOperationError>` stays small enough for the
    /// compiler to pass by value without a heap-allocated error path.
    Conflict(Box<FileConflict>),
    ChangedDuringOperation,
    ReadFailed(String),
    WriteFailed(String),
}

impl FileOperationError {
    /// Builds a [`Self::Conflict`] from the expected and observed fingerprints.
    pub fn conflict(expected: FileFingerprint, actual: FileFingerprint) -> Self {
        Self::Conflict(Box::new(FileConflict { expected, actual }))
    }
}

impl std::fmt::Display for FileOperationError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Denied => formatter.write_str("workspace file access was denied"),
            Self::Missing => formatter.write_str("workspace file is missing"),
            Self::NotRegularFile => formatter.write_str("workspace path is not a regular file"),
            Self::UnsupportedEncoding => formatter.write_str("workspace file is not UTF-8"),
            Self::Binary => formatter.write_str("workspace file contains binary data"),
            Self::Oversized { size, limit } => {
                write!(
                    formatter,
                    "workspace file is {size} bytes; limit is {limit}"
                )
            }
            Self::TooManyLines { lines, limit } => {
                write!(
                    formatter,
                    "workspace file has {lines} lines; limit is {limit}"
                )
            }
            Self::Conflict(_) => formatter.write_str("workspace file changed on disk"),
            Self::ChangedDuringOperation => {
                formatter.write_str("workspace path changed during operation")
            }
            Self::ReadFailed(reason) => write!(formatter, "workspace file read failed: {reason}"),
            Self::WriteFailed(reason) => write!(formatter, "workspace file write failed: {reason}"),
        }
    }
}

impl std::error::Error for FileOperationError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkspaceNode {
    pub name: String,
    pub relative_path: PathBuf,
    pub is_directory: bool,
    pub is_symlink: bool,
    pub size: Option<u64>,
    pub modified: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PreviewState {
    NoSelection,
    Loading {
        relative_path: PathBuf,
    },
    Text {
        relative_path: PathBuf,
        content: String,
        size: u64,
        modified: Option<u64>,
    },
    Binary {
        relative_path: PathBuf,
        size: u64,
    },
    Oversized {
        relative_path: PathBuf,
        size: u64,
        limit: u64,
    },
    Missing {
        relative_path: PathBuf,
    },
    Denied {
        relative_path: PathBuf,
    },
    Unreadable {
        relative_path: PathBuf,
        reason: String,
    },
}

#[derive(Clone, Debug)]
pub struct WorkspaceService {
    root: PathBuf,
    workspace_id: WorkspaceId,
    #[cfg(unix)]
    root_handle: Arc<fs::File>,
    #[cfg(not(unix))]
    root_metadata: fs::Metadata,
}

impl WorkspaceService {
    pub fn new(root: impl AsRef<Path>) -> Result<Self> {
        Self::for_workspace(root, WorkspaceId::new())
    }

    pub fn for_workspace(root: impl AsRef<Path>, workspace_id: WorkspaceId) -> Result<Self> {
        let root = root
            .as_ref()
            .canonicalize()
            .with_context(|| format!("workspace {} is unavailable", root.as_ref().display()))?;
        if !root.is_dir() {
            return Err(anyhow!("workspace root is not a directory"));
        }
        crate::domain::workspace::ProjectId::from_persisted_path(&root)?;
        #[cfg(unix)]
        let root_handle = {
            let before = fs::metadata(&root)?;
            let handle = unix_file::open_root(&root)?;
            if !same_file(&before, &handle.metadata()?) {
                return Err(anyhow!("workspace root changed while opening"));
            }
            Arc::new(handle)
        };
        #[cfg(not(unix))]
        let root_metadata = fs::metadata(&root)?;
        Ok(Self {
            root,
            workspace_id,
            #[cfg(unix)]
            root_handle,
            #[cfg(not(unix))]
            root_metadata,
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn workspace_id(&self) -> Result<WorkspaceId, IdentityError> {
        Ok(self.workspace_id.clone())
    }

    pub fn file_id(&self, relative: impl AsRef<Path>) -> Result<WorkspaceFileId, WorkspaceError> {
        let file_id = WorkspaceFileId::new(relative).map_err(|_| WorkspaceError::Denied)?;
        match self.classify_path(&file_id)? {
            RestoredPathStatus::File | RestoredPathStatus::Missing => {
                let path = self.resolve_contained_or_missing(file_id.as_path())?;
                WorkspaceFileId::new(
                    path.strip_prefix(&self.root)
                        .map_err(|_| WorkspaceError::Denied)?,
                )
                .map_err(|_| WorkspaceError::Denied)
            }
            RestoredPathStatus::Directory => Err(WorkspaceError::Unreadable(
                "workspace file path points to a directory".into(),
            )),
        }
    }

    /// Resolves an explicit editor target. Absolute targets can belong outside
    /// the workspace; navigator resolution through `file_id` stays contained.
    pub fn editor_file_id(
        &self,
        target: &WorkspaceFileId,
    ) -> Result<WorkspaceFileId, WorkspaceError> {
        let path = target.as_path();
        if !path.is_absolute() {
            return self.file_id(path);
        }
        let canonical = canonical_or_missing(path)?;
        if let Ok(relative) = canonical.strip_prefix(&self.root) {
            return self.file_id(relative);
        }
        let external =
            WorkspaceFileId::from_absolute_path(canonical).map_err(|_| WorkspaceError::Denied)?;
        match self.external_file_service(&external) {
            Ok((service, relative)) => {
                service.file_id(relative.as_path())?;
            }
            Err(WorkspaceError::Missing) => {}
            Err(error) => return Err(error),
        }
        Ok(external)
    }

    /// Reuse the contained file operations against the explicit file's parent.
    /// Reject parent substitution rather than following a later symlink to a
    /// different directory. This does not add an external tree to the workspace.
    fn external_file_service(
        &self,
        file: &WorkspaceFileId,
    ) -> Result<(Self, WorkspaceFileId), WorkspaceError> {
        let path = file.as_path();
        if !path.is_absolute() {
            return Err(WorkspaceError::Denied);
        }
        let parent = path.parent().ok_or(WorkspaceError::Denied)?;
        let name = path.file_name().ok_or(WorkspaceError::Denied)?;
        fs::metadata(parent).map_err(map_io_error)?;
        let service = Self::for_workspace(parent, self.workspace_id.clone())
            .map_err(|error| WorkspaceError::Unreadable(error.to_string()))?;
        if service.root() != parent {
            return Err(WorkspaceError::Denied);
        }
        let relative = WorkspaceFileId::new(Path::new(name)).map_err(|_| WorkspaceError::Denied)?;
        Ok((service, relative))
    }

    /// Classifies a workspace-relative path against the live filesystem.
    ///
    /// [`WorkspaceRestoreResolver::restored_path_status`] is the trait view of
    /// this check, with the workspace-state error contract.
    pub(crate) fn classify_path(
        &self,
        relative: &WorkspaceFileId,
    ) -> Result<RestoredPathStatus, WorkspaceError> {
        let joined = self.root.join(relative.as_path());
        match joined.canonicalize() {
            Ok(canonical) => {
                if !canonical.starts_with(&self.root) {
                    return Err(WorkspaceError::Denied);
                }
                let metadata = fs::metadata(canonical).map_err(map_io_error)?;
                if metadata.is_file() {
                    Ok(RestoredPathStatus::File)
                } else if metadata.is_dir() {
                    Ok(RestoredPathStatus::Directory)
                } else {
                    Err(WorkspaceError::Unreadable(
                        "workspace path is not a regular file or directory".into(),
                    ))
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                self.resolve_contained_or_missing(relative.as_path())?;
                Ok(RestoredPathStatus::Missing)
            }
            Err(error) => Err(map_io_error(error)),
        }
    }

    pub fn list_dir(
        &self,
        relative: impl AsRef<Path>,
    ) -> Result<Vec<WorkspaceNode>, WorkspaceError> {
        self.list_dir_with(relative.as_ref(), || {})
    }

    fn list_dir_with(
        &self,
        relative: &Path,
        before_open: impl FnOnce(),
    ) -> Result<Vec<WorkspaceNode>, WorkspaceError> {
        #[cfg(unix)]
        let (directory, handle) = self.verified_read_handle(relative, true, before_open)?;
        #[cfg(not(unix))]
        let (directory, original) = {
            let path = self.resolve_existing(relative)?;
            let original = fs::metadata(&path).map_err(map_io_error)?;
            before_open();
            self.portable_validate_read_path(relative, &path, &original)?;
            if !original.is_dir() {
                return Err(WorkspaceError::Unreadable(
                    "workspace path is not a directory".into(),
                ));
            }
            (path, original)
        };
        #[cfg(unix)]
        let entries = unix_file::directory_names(&handle).map_err(map_io_error)?;
        #[cfg(not(unix))]
        let entries = fs::read_dir(&directory)
            .map_err(map_io_error)?
            .map(|entry| entry.map(|entry| entry.file_name()).map_err(map_io_error))
            .collect::<Result<Vec<_>, _>>()?;
        let mut nodes = Vec::new();
        for entry in entries {
            #[cfg(unix)]
            let (is_symlink, metadata) = {
                let stat = unix_file::entry_stat(&handle, &entry).map_err(map_io_error)?;
                let is_symlink = (stat.st_mode & libc::S_IFMT) == libc::S_IFLNK;
                let metadata = if is_symlink {
                    self.verified_read_handle(&relative.join(&entry), false, || {})
                        .or_else(|_| self.verified_read_handle(&relative.join(&entry), true, || {}))
                        .ok()
                        .and_then(|(_, file)| file.metadata().ok())
                } else {
                    unix_file::open_at(&handle, &entry, libc::O_RDONLY | libc::O_NONBLOCK)
                        .ok()
                        .and_then(|file| file.metadata().ok())
                };
                (is_symlink, metadata)
            };
            #[cfg(not(unix))]
            let (is_symlink, metadata) = {
                let entry_path = directory.join(&entry);
                let is_symlink = fs::symlink_metadata(&entry_path)
                    .map_err(map_io_error)?
                    .file_type()
                    .is_symlink();
                let relative_entry = relative.join(&entry);
                let metadata = self
                    .resolve_existing(&relative_entry)
                    .ok()
                    .and_then(|path| {
                        let metadata = fs::metadata(&path).ok()?;
                        self.portable_validate_read_path(&relative_entry, &path, &metadata)
                            .ok()?;
                        Some(metadata)
                    });
                (is_symlink, metadata)
            };
            nodes.push(WorkspaceNode {
                name: entry.to_string_lossy().into_owned(),
                relative_path: relative.join(&entry),
                is_directory: metadata.as_ref().is_some_and(fs::Metadata::is_dir),
                is_symlink,
                size: metadata
                    .as_ref()
                    .filter(|value| value.is_file())
                    .map(fs::Metadata::len),
                modified: metadata
                    .and_then(|value| value.modified().ok())
                    .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                    .map(|duration| duration.as_secs()),
            });
        }
        nodes.sort_by(|left, right| {
            right
                .is_directory
                .cmp(&left.is_directory)
                .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
                .then_with(|| left.name.cmp(&right.name))
        });
        #[cfg(unix)]
        self.revalidate_read_handle(relative, &directory, &handle)?;
        #[cfg(not(unix))]
        self.portable_validate_read_path(relative, &directory, &original)?;
        Ok(nodes)
    }

    /// Captures opaque history bytes through the verified root/handle policy.
    /// Decoding must consume these bytes, never reopen the returned path.
    pub(crate) fn capture_history_preview(
        &self,
        relative: &Path,
        limit: u64,
    ) -> Result<(PathBuf, Vec<u8>, FileFingerprint), FileOperationError> {
        let (path, mut file) = self
            .verified_read_handle(relative, false, || {})
            .map_err(FileOperationError::from)?;
        let before = file.metadata().map_err(map_file_read_error)?;
        if !before.is_file() {
            return Err(FileOperationError::NotRegularFile);
        }
        if before.len() > limit {
            return Err(FileOperationError::Oversized {
                size: before.len(),
                limit,
            });
        }
        let sentinel = limit.checked_add(1).ok_or_else(|| {
            FileOperationError::ReadFailed("history preview budget is exhausted".into())
        })?;
        let mut bytes = Vec::new();
        Read::by_ref(&mut file)
            .take(sentinel)
            .read_to_end(&mut bytes)
            .map_err(map_file_read_error)?;
        let after = file.metadata().map_err(map_file_read_error)?;
        self.revalidate_read_handle(relative, &path, &file)
            .map_err(FileOperationError::from)?;
        if !same_snapshot(&before, &after) || !same_file(&before, &after) {
            return Err(FileOperationError::ChangedDuringOperation);
        }
        if bytes.len() as u64 > limit || after.len() > limit {
            return Err(FileOperationError::Oversized {
                size: after.len().max(bytes.len() as u64),
                limit,
            });
        }
        let identity = fingerprint(&after, &bytes);
        Ok((path, bytes, identity))
    }

    pub fn preview(&self, relative: impl AsRef<Path>) -> PreviewState {
        self.preview_with(relative.as_ref(), || {})
    }

    fn preview_with(&self, relative: &Path, before_open: impl FnOnce()) -> PreviewState {
        let relative = relative.to_path_buf();
        let (path, mut file) = match self.verified_read_handle(&relative, false, before_open) {
            Ok(opened) => opened,
            Err(WorkspaceError::Denied) => {
                return PreviewState::Denied {
                    relative_path: relative,
                };
            }
            Err(WorkspaceError::Missing) => {
                return PreviewState::Missing {
                    relative_path: relative,
                };
            }
            Err(WorkspaceError::Unreadable(reason)) => {
                return PreviewState::Unreadable {
                    relative_path: relative,
                    reason,
                };
            }
        };
        let metadata = match file.metadata() {
            Ok(metadata) => metadata,
            Err(error) => return preview_error(relative, error),
        };
        if !metadata.is_file() {
            return PreviewState::Unreadable {
                relative_path: relative,
                reason: "the selected path is not a regular file".into(),
            };
        }
        let size = metadata.len();
        if size > MAX_PREVIEW_BYTES {
            return PreviewState::Oversized {
                relative_path: relative,
                size,
                limit: MAX_PREVIEW_BYTES,
            };
        }
        let read = match read_preview_bytes(&mut file) {
            Ok(read) => read,
            Err(error) => return preview_error(relative, error),
        };
        if let Err(error) = self.revalidate_read_handle(&relative, &path, &file) {
            return preview_workspace_error(relative, error);
        }
        let metadata = file.metadata().unwrap_or(metadata);
        let size = metadata.len();
        let bytes = match read {
            PreviewRead::Complete(bytes) if size <= MAX_PREVIEW_BYTES => bytes,
            PreviewRead::Complete(_) | PreviewRead::Oversized => {
                return PreviewState::Oversized {
                    relative_path: relative,
                    size: size.max(MAX_PREVIEW_BYTES + 1),
                    limit: MAX_PREVIEW_BYTES,
                };
            }
        };
        let content = match String::from_utf8(bytes) {
            Ok(content) => content,
            Err(_) => {
                return PreviewState::Binary {
                    relative_path: relative,
                    size,
                };
            }
        };
        PreviewState::Text {
            relative_path: relative,
            content,
            size,
            modified: metadata
                .modified()
                .ok()
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map(|duration| duration.as_secs()),
        }
    }

    fn verified_read_handle(
        &self,
        relative: &Path,
        directory: bool,
        before_open: impl FnOnce(),
    ) -> Result<(PathBuf, fs::File), WorkspaceError> {
        let path = self.resolve_existing(relative)?;
        before_open();
        #[cfg(unix)]
        let file = if path == self.root {
            self.root_handle.try_clone().map_err(map_io_error)?
        } else {
            let (parent, name, _) = self
                .parent_handle(&path)
                .map_err(|_| WorkspaceError::Denied)?;
            unix_file::open_named(
                &parent,
                &name,
                libc::O_RDONLY
                    | if directory {
                        libc::O_DIRECTORY
                    } else {
                        libc::O_NONBLOCK
                    },
            )
            .map_err(map_io_error)?
        };
        #[cfg(not(unix))]
        let file = fs::File::open(&path).map_err(map_io_error)?;
        if directory && !file.metadata().map_err(map_io_error)?.is_dir() {
            return Err(WorkspaceError::Unreadable(
                "workspace path is not a directory".into(),
            ));
        }
        self.revalidate_read_handle(relative, &path, &file)?;
        Ok((path, file))
    }

    fn revalidate_read_handle(
        &self,
        relative: &Path,
        path: &Path,
        file: &fs::File,
    ) -> Result<(), WorkspaceError> {
        if self.resolve_existing(relative)? != path {
            return Err(WorkspaceError::Denied);
        }
        #[cfg(unix)]
        {
            if path == self.root {
                if !same_file(
                    &fs::symlink_metadata(&self.root).map_err(map_io_error)?,
                    &file.metadata().map_err(map_io_error)?,
                ) {
                    return Err(WorkspaceError::Denied);
                }
            } else {
                let parent_path = path.parent().ok_or(WorkspaceError::Denied)?;
                let (parent, name, _) = self
                    .parent_handle(path)
                    .map_err(|_| WorkspaceError::Denied)?;
                self.verify_parent(parent_path, &parent)
                    .map_err(|_| WorkspaceError::Denied)?;
                let current =
                    unix_file::open_named(&parent, &name, libc::O_RDONLY | libc::O_NONBLOCK)
                        .map_err(map_io_error)?;
                if !same_file(
                    &file.metadata().map_err(map_io_error)?,
                    &current.metadata().map_err(map_io_error)?,
                ) {
                    return Err(WorkspaceError::Denied);
                }
            }
        }
        #[cfg(not(unix))]
        {
            self.portable_validate_read_path(
                relative,
                path,
                &file.metadata().map_err(map_io_error)?,
            )?;
        }
        Ok(())
    }

    #[cfg(not(unix))]
    fn portable_validate_read_path(
        &self,
        relative: &Path,
        path: &Path,
        original: &fs::Metadata,
    ) -> Result<(), WorkspaceError> {
        let root = self.root.canonicalize().map_err(map_io_error)?;
        if root != self.root
            || self.resolve_existing(relative)? != path
            || !same_directory(
                &self.root_metadata,
                &fs::metadata(&root).map_err(map_io_error)?,
            )
        {
            return Err(WorkspaceError::Denied);
        }
        let parent = path.parent().ok_or(WorkspaceError::Denied)?;
        if path != self.root && parent.canonicalize().map_err(map_io_error)? != parent {
            return Err(WorkspaceError::Denied);
        }
        if !same_directory(original, &fs::metadata(path).map_err(map_io_error)?) {
            return Err(WorkspaceError::Denied);
        }
        Ok(())
    }

    pub fn load_editable_text(
        &self,
        workspace_id: &WorkspaceId,
        file_id: &WorkspaceFileId,
    ) -> Result<EditableText, FileOperationError> {
        self.validate_workspace(workspace_id)?;
        if file_id.as_path().is_absolute() {
            let (service, relative) = self.external_file_service(file_id)?;
            let mut loaded = service.load_editable_text(workspace_id, &relative)?;
            loaded.file_id = file_id.clone();
            return Ok(loaded);
        }
        self.load_editable_text_with_pre_open(workspace_id, file_id, || {})
    }

    fn load_editable_text_with_pre_open(
        &self,
        workspace_id: &WorkspaceId,
        file_id: &WorkspaceFileId,
        before_open: impl FnOnce(),
    ) -> Result<EditableText, FileOperationError> {
        let file_id = self.resolve_file_operation(workspace_id, file_id)?;
        let (path, mut file) = self
            .verified_read_handle(file_id.as_path(), false, before_open)
            .map_err(FileOperationError::from)?;
        let metadata_before = file.metadata().map_err(map_file_read_error)?;
        if !metadata_before.is_file() {
            return Err(FileOperationError::NotRegularFile);
        }
        if metadata_before.len() > MAX_EDITABLE_BYTES {
            return Err(FileOperationError::Oversized {
                size: metadata_before.len(),
                limit: MAX_EDITABLE_BYTES,
            });
        }

        let bytes = read_editable_bytes(&mut file).map_err(map_file_read_error)?;
        let metadata_after = file.metadata().map_err(map_file_read_error)?;
        self.revalidate_read_handle(file_id.as_path(), &path, &file)
            .map_err(FileOperationError::from)?;
        if bytes.len() as u64 > MAX_EDITABLE_BYTES || metadata_after.len() > MAX_EDITABLE_BYTES {
            return Err(FileOperationError::Oversized {
                size: metadata_after.len().max(bytes.len() as u64),
                limit: MAX_EDITABLE_BYTES,
            });
        }
        if !same_snapshot(&metadata_before, &metadata_after) {
            return Err(FileOperationError::conflict(
                fingerprint(&metadata_before, &bytes),
                fingerprint(&metadata_after, &bytes),
            ));
        }
        let fingerprint_after = fingerprint(&metadata_after, &bytes);
        let (text, logical_lines, line_ending) = validate_editable_bytes(&bytes)?;
        Ok(EditableText {
            file_id,
            text: text.to_owned(),
            fingerprint: fingerprint_after,
            line_ending,
            logical_lines,
        })
    }

    pub fn stat_file(
        &self,
        workspace_id: &WorkspaceId,
        file_id: &WorkspaceFileId,
    ) -> Result<FileFingerprint, FileOperationError> {
        self.validate_workspace(workspace_id)?;
        if file_id.as_path().is_absolute() {
            let (service, relative) = self.external_file_service(file_id)?;
            return service.stat_file(workspace_id, &relative);
        }
        self.stat_file_with_pre_open(workspace_id, file_id, || {})
    }

    fn stat_file_with_pre_open(
        &self,
        workspace_id: &WorkspaceId,
        file_id: &WorkspaceFileId,
        before_open: impl FnOnce(),
    ) -> Result<FileFingerprint, FileOperationError> {
        let file_id = self.resolve_file_operation(workspace_id, file_id)?;
        let (path, mut file) = self
            .verified_read_handle(file_id.as_path(), false, before_open)
            .map_err(FileOperationError::from)?;
        let metadata = file.metadata().map_err(map_file_read_error)?;
        if !metadata.is_file() {
            return Err(FileOperationError::NotRegularFile);
        }
        if metadata.len() > MAX_EDITABLE_BYTES {
            return Err(FileOperationError::Oversized {
                size: metadata.len(),
                limit: MAX_EDITABLE_BYTES,
            });
        }
        let bytes = read_editable_bytes(&mut file).map_err(map_file_read_error)?;
        let after = file.metadata().map_err(map_file_read_error)?;
        self.revalidate_read_handle(file_id.as_path(), &path, &file)
            .map_err(FileOperationError::from)?;
        if bytes.len() as u64 > MAX_EDITABLE_BYTES || !same_snapshot(&metadata, &after) {
            return Err(FileOperationError::ReadFailed(
                "file changed during stat".into(),
            ));
        }
        Ok(fingerprint(&after, &bytes))
    }

    pub fn save_existing_file(
        &self,
        workspace_id: &WorkspaceId,
        file_id: &WorkspaceFileId,
        expected: &FileFingerprint,
        text: &str,
    ) -> Result<FileFingerprint, FileOperationError> {
        self.validate_workspace(workspace_id)?;
        if file_id.as_path().is_absolute() {
            let (service, relative) = self.external_file_service(file_id)?;
            return service.save_existing_file(workspace_id, &relative, expected, text);
        }
        self.save_with_pre_replace(workspace_id, file_id, expected, text, || Ok(()))
    }

    fn save_with_pre_replace(
        &self,
        workspace_id: &WorkspaceId,
        file_id: &WorkspaceFileId,
        expected: &FileFingerprint,
        text: &str,
        before_replace: impl FnOnce() -> io::Result<()>,
    ) -> Result<FileFingerprint, FileOperationError> {
        validate_text_for_save(text)?;
        let file_id = self.resolve_file_operation(workspace_id, file_id)?;
        let path = self
            .resolve_existing(file_id.as_path())
            .map_err(FileOperationError::from)?;
        #[cfg(unix)]
        return self.save_unix(&path, expected, text, before_replace);
        #[cfg(not(unix))]
        return run_portable_write(portable_directory_sync_policy(cfg!(windows)), || {
            self.save_portable(&path, expected, text, before_replace)
        });
    }

    pub fn recreate_missing_file_confirmed(
        &self,
        workspace_id: &WorkspaceId,
        file_id: &WorkspaceFileId,
        text: &str,
    ) -> Result<FileFingerprint, FileOperationError> {
        self.validate_workspace(workspace_id)?;
        if file_id.as_path().is_absolute() {
            let (service, relative) = self.external_file_service(file_id)?;
            return service.recreate_missing_file_confirmed(workspace_id, &relative, text);
        }
        self.recreate_with_pre_write(workspace_id, file_id, text, || Ok(()))
    }

    fn recreate_with_pre_write(
        &self,
        workspace_id: &WorkspaceId,
        file_id: &WorkspaceFileId,
        text: &str,
        before_write: impl FnOnce() -> io::Result<()>,
    ) -> Result<FileFingerprint, FileOperationError> {
        validate_text_for_save(text)?;
        self.validate_workspace(workspace_id)?;
        let path = self
            .resolve_contained_or_missing(file_id.as_path())
            .map_err(FileOperationError::from)?;
        #[cfg(unix)]
        return self.recreate_unix(&path, text, before_write);
        #[cfg(not(unix))]
        return run_portable_write(portable_directory_sync_policy(cfg!(windows)), || {
            self.recreate_portable(&path, text, before_write)
        });
    }

    #[cfg(unix)]
    fn parent_handle(
        &self,
        path: &Path,
    ) -> Result<(fs::File, std::ffi::CString, PathBuf), FileOperationError> {
        let parent_path = path.parent().ok_or(FileOperationError::Denied)?;
        let relative = parent_path
            .strip_prefix(&self.root)
            .map_err(|_| FileOperationError::Denied)?;
        let mut parent = self
            .root_handle
            .try_clone()
            .map_err(map_file_write_open_error)?;
        for component in relative.components() {
            let Component::Normal(name) = component else {
                return Err(FileOperationError::Denied);
            };
            parent = unix_file::open_at(&parent, name, libc::O_RDONLY | libc::O_DIRECTORY)
                .map_err(map_file_write_open_error)?;
        }
        let name = unix_file::name(path.file_name().ok_or(FileOperationError::Denied)?)
            .map_err(map_file_write_open_error)?;
        self.verify_parent(parent_path, &parent)?;
        Ok((parent, name, parent_path.to_owned()))
    }

    #[cfg(unix)]
    fn verify_parent(&self, path: &Path, parent: &fs::File) -> Result<(), FileOperationError> {
        // The verified dirfd authorizes this directory object, not a permanent absolute path.
        // If another process moves it later, the handle's authority does not widen.
        let root_metadata = fs::symlink_metadata(&self.root).map_err(map_file_write_open_error)?;
        if !same_file(
            &root_metadata,
            &self
                .root_handle
                .metadata()
                .map_err(map_file_write_open_error)?,
        ) {
            return Err(FileOperationError::Denied);
        }
        let relative = path
            .strip_prefix(&self.root)
            .map_err(|_| FileOperationError::Denied)?;
        let mut current = self
            .root_handle
            .try_clone()
            .map_err(map_file_write_open_error)?;
        for component in relative.components() {
            let Component::Normal(name) = component else {
                return Err(FileOperationError::Denied);
            };
            current = unix_file::open_at(&current, name, libc::O_RDONLY | libc::O_DIRECTORY)
                .map_err(|_| FileOperationError::Denied)?;
        }
        if !same_file(
            &current.metadata().map_err(map_file_write_open_error)?,
            &parent.metadata().map_err(map_file_write_open_error)?,
        ) {
            return Err(FileOperationError::Denied);
        }
        Ok(())
    }

    #[cfg(unix)]
    fn checked_current(
        &self,
        parent: &fs::File,
        name: &std::ffi::CString,
        expected: &FileFingerprint,
    ) -> Result<(), FileOperationError> {
        let mut file = unix_file::open_named(parent, name, libc::O_RDONLY)
            .map_err(map_file_write_open_error)?;
        let metadata = file.metadata().map_err(map_file_read_error)?;
        if !metadata.is_file() {
            return Err(FileOperationError::NotRegularFile);
        }
        if metadata.len() > MAX_EDITABLE_BYTES {
            return Err(FileOperationError::Oversized {
                size: metadata.len(),
                limit: MAX_EDITABLE_BYTES,
            });
        }
        let bytes = read_editable_bytes(&mut file).map_err(map_file_read_error)?;
        let after = file.metadata().map_err(map_file_read_error)?;
        let current = unix_file::open_named(parent, name, libc::O_RDONLY)
            .map_err(map_file_write_open_error)?;
        if bytes.len() as u64 > MAX_EDITABLE_BYTES || !same_snapshot(&metadata, &after) {
            return Err(FileOperationError::ReadFailed(
                "file changed while checking save".into(),
            ));
        }
        if !same_file(&after, &current.metadata().map_err(map_file_read_error)?) {
            return Err(FileOperationError::Denied);
        }
        let actual = fingerprint(&after, &bytes);
        if &actual != expected {
            return Err(FileOperationError::conflict(expected.clone(), actual));
        }
        Ok(())
    }

    #[cfg(unix)]
    fn save_unix(
        &self,
        path: &Path,
        expected: &FileFingerprint,
        text: &str,
        before_replace: impl FnOnce() -> io::Result<()>,
    ) -> Result<FileFingerprint, FileOperationError> {
        let (parent, name, parent_path) = self.parent_handle(path)?;
        self.checked_current(&parent, &name, expected)?;
        let original = unix_file::open_named(&parent, &name, libc::O_RDONLY)
            .map_err(map_file_write_open_error)?;
        let permissions = original
            .metadata()
            .map_err(map_file_read_error)?
            .permissions();
        let (mut temporary, mut guard) =
            unix_file::temporary(&parent).map_err(map_file_write_open_error)?;
        temporary
            .set_permissions(permissions)
            .map_err(map_file_write_error)?;
        temporary
            .write_all(text.as_bytes())
            .map_err(map_file_write_error)?;
        temporary.flush().map_err(map_file_write_error)?;
        temporary.sync_all().map_err(map_file_write_error)?;
        let metadata = temporary.metadata().map_err(map_file_write_error)?;
        before_replace().map_err(map_file_write_error)?;
        self.verify_parent(&parent_path, &parent)?;
        self.checked_current(&parent, &name, expected)?;
        unix_file::rename(&parent, guard.name(), &name).map_err(map_file_write_error)?;
        guard.disarm();
        // A sync failure reports an error even though the replacement cannot be rolled back.
        parent.sync_all().map_err(map_file_write_error)?;
        Ok(fingerprint(&metadata, text.as_bytes()))
    }

    #[cfg(unix)]
    fn recreate_unix(
        &self,
        path: &Path,
        text: &str,
        before_write: impl FnOnce() -> io::Result<()>,
    ) -> Result<FileFingerprint, FileOperationError> {
        let (parent, name, parent_path) = self.parent_handle(path)?;
        before_write().map_err(map_file_write_error)?;
        self.verify_parent(&parent_path, &parent)?;
        let mut guard =
            unix_file::CreatedGuard::prepare(&parent, name).map_err(map_file_write_error)?;
        let mut file = unix_file::open_named(
            &parent,
            guard.name(),
            libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL,
        )
        .map_err(|error| {
            if error.kind() == io::ErrorKind::AlreadyExists {
                FileOperationError::conflict(missing_fingerprint(), missing_fingerprint())
            } else {
                map_file_write_open_error(error)
            }
        })?;
        guard.arm();
        guard.record_identity(&file).map_err(map_file_write_error)?;
        self.verify_parent(&parent_path, &parent)?;
        file.write_all(text.as_bytes())
            .map_err(map_file_write_error)?;
        file.flush().map_err(map_file_write_error)?;
        file.sync_all().map_err(map_file_write_error)?;
        let metadata = file.metadata().map_err(map_file_write_error)?;
        parent.sync_all().map_err(map_file_write_error)?;
        guard.disarm();
        Ok(fingerprint(&metadata, text.as_bytes()))
    }

    // Non-Unix paths are checked again after the callback and just before mutation.
    // Mutation after the final check is outside this fallback's threat boundary.
    #[cfg(not(unix))]
    fn save_portable(
        &self,
        path: &Path,
        expected: &FileFingerprint,
        text: &str,
        before_replace: impl FnOnce() -> io::Result<()>,
    ) -> Result<FileFingerprint, FileOperationError> {
        let mut original = fs::File::open(path).map_err(map_file_read_error)?;
        let metadata = original.metadata().map_err(map_file_read_error)?;
        if !metadata.is_file() {
            return Err(FileOperationError::NotRegularFile);
        }
        let current = read_editable_bytes(&mut original).map_err(map_file_read_error)?;
        if current.len() as u64 > MAX_EDITABLE_BYTES {
            return Err(FileOperationError::Oversized {
                size: current.len() as u64,
                limit: MAX_EDITABLE_BYTES,
            });
        }
        let actual = fingerprint(&metadata, &current);
        if &actual != expected {
            return Err(FileOperationError::conflict(expected.clone(), actual));
        }
        let (mut temporary, mut guard) = portable_temporary(path)?;
        temporary
            .set_permissions(metadata.permissions())
            .map_err(map_file_write_error)?;
        temporary
            .write_all(text.as_bytes())
            .map_err(map_file_write_error)?;
        temporary.flush().map_err(map_file_write_error)?;
        temporary.sync_all().map_err(map_file_write_error)?;
        let after = temporary.metadata().map_err(map_file_write_error)?;
        let parent = path.parent().ok_or(FileOperationError::Denied)?;
        let parent_metadata = fs::metadata(parent).map_err(map_file_write_open_error)?;
        before_replace().map_err(map_file_write_error)?;
        self.portable_validate_parent(path, &parent_metadata)?;
        self.portable_validate_destination(path, &metadata)?;
        let mut latest =
            fs::File::open(path).map_err(|_| FileOperationError::ChangedDuringOperation)?;
        let latest_metadata = latest
            .metadata()
            .map_err(|_| FileOperationError::ChangedDuringOperation)?;
        let bytes = read_editable_bytes(&mut latest)
            .map_err(|_| FileOperationError::ChangedDuringOperation)?;
        self.portable_validate_parent(path, &parent_metadata)?;
        self.portable_validate_destination(path, &metadata)?;
        if !same_file(
            &latest_metadata,
            &latest
                .metadata()
                .map_err(|_| FileOperationError::ChangedDuringOperation)?,
        ) || bytes.len() as u64 > MAX_EDITABLE_BYTES
        {
            return Err(FileOperationError::ChangedDuringOperation);
        }
        let actual = fingerprint(&latest_metadata, &bytes);
        if &actual != expected {
            return Err(FileOperationError::conflict(expected.clone(), actual));
        }
        self.portable_validate_parent(path, &parent_metadata)?;
        self.portable_validate_destination(path, &metadata)?;
        guard.validate_entry()?;
        fs::rename(&guard.path, path).map_err(map_file_write_error)?;
        guard.armed = false;
        sync_portable_directory(parent)?;
        Ok(fingerprint(&after, text.as_bytes()))
    }

    #[cfg(not(unix))]
    fn recreate_portable(
        &self,
        path: &Path,
        text: &str,
        before_write: impl FnOnce() -> io::Result<()>,
    ) -> Result<FileFingerprint, FileOperationError> {
        let parent = path.parent().ok_or(FileOperationError::Denied)?;
        let parent_metadata = fs::metadata(parent).map_err(map_file_write_open_error)?;
        let guard = PortableGuard {
            path: path.to_owned(),
            parent_metadata: parent_metadata.clone(),
            entry_metadata: None,
            armed: false,
        };
        before_write().map_err(map_file_write_error)?;
        self.portable_validate_parent(path, &parent_metadata)?;
        self.portable_validate_missing(path)?;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(map_file_write_open_error)?;
        let mut guard = guard;
        guard.armed = true;
        guard.entry_metadata = Some(file.metadata().map_err(map_file_write_error)?);
        file.write_all(text.as_bytes())
            .map_err(map_file_write_error)?;
        file.flush().map_err(map_file_write_error)?;
        file.sync_all().map_err(map_file_write_error)?;
        let metadata = file.metadata().map_err(map_file_write_error)?;
        sync_portable_directory(parent)?;
        guard.armed = false;
        Ok(fingerprint(&metadata, text.as_bytes()))
    }

    #[cfg(not(unix))]
    fn portable_validate_parent(
        &self,
        path: &Path,
        original: &fs::Metadata,
    ) -> Result<(), FileOperationError> {
        let root = self
            .root
            .canonicalize()
            .map_err(|_| FileOperationError::ChangedDuringOperation)?;
        if root != self.root
            || !same_directory(
                &self.root_metadata,
                &fs::metadata(&root).map_err(|_| FileOperationError::ChangedDuringOperation)?,
            )
        {
            return Err(FileOperationError::ChangedDuringOperation);
        }
        let parent = path.parent().ok_or(FileOperationError::Denied)?;
        let canonical = parent
            .canonicalize()
            .map_err(|_| FileOperationError::ChangedDuringOperation)?;
        if !canonical.starts_with(&root) {
            return Err(FileOperationError::Denied);
        }
        if canonical != parent
            || !same_directory(
                original,
                &fs::metadata(parent).map_err(|_| FileOperationError::ChangedDuringOperation)?,
            )
        {
            return Err(FileOperationError::ChangedDuringOperation);
        }
        Ok(())
    }

    #[cfg(not(unix))]
    fn portable_validate_destination(
        &self,
        path: &Path,
        original: &fs::Metadata,
    ) -> Result<(), FileOperationError> {
        let canonical = path
            .canonicalize()
            .map_err(|_| FileOperationError::ChangedDuringOperation)?;
        if !canonical.starts_with(&self.root) {
            return Err(FileOperationError::Denied);
        }
        let entry =
            fs::symlink_metadata(path).map_err(|_| FileOperationError::ChangedDuringOperation)?;
        if entry.file_type().is_symlink() {
            return Err(FileOperationError::ChangedDuringOperation);
        }
        if canonical != path
            || !same_directory(
                original,
                &fs::metadata(path).map_err(|_| FileOperationError::ChangedDuringOperation)?,
            )
        {
            return Err(FileOperationError::ChangedDuringOperation);
        }
        Ok(())
    }

    #[cfg(not(unix))]
    fn portable_validate_missing(&self, path: &Path) -> Result<(), FileOperationError> {
        match fs::symlink_metadata(path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            _ => Err(FileOperationError::ChangedDuringOperation),
        }
    }

    fn validate_workspace(&self, workspace_id: &WorkspaceId) -> Result<(), FileOperationError> {
        if workspace_id == &self.workspace_id {
            Ok(())
        } else {
            Err(FileOperationError::Denied)
        }
    }

    fn resolve_file_operation(
        &self,
        workspace_id: &WorkspaceId,
        file_id: &WorkspaceFileId,
    ) -> Result<WorkspaceFileId, FileOperationError> {
        self.validate_workspace(workspace_id)?;
        self.file_id(file_id.as_path())
            .map_err(FileOperationError::from)
    }

    fn resolve_existing(&self, relative: &Path) -> Result<PathBuf, WorkspaceError> {
        if relative.is_absolute()
            || relative
                .components()
                .any(|component| matches!(component, Component::ParentDir | Component::Prefix(_)))
        {
            return Err(WorkspaceError::Denied);
        }
        let joined = self.root.join(relative);
        let canonical = joined.canonicalize().map_err(map_io_error)?;
        if !canonical.starts_with(&self.root) {
            return Err(WorkspaceError::Denied);
        }
        Ok(canonical)
    }

    fn resolve_contained_or_missing(&self, relative: &Path) -> Result<PathBuf, WorkspaceError> {
        let canonical = canonical_or_missing(&self.root.join(relative))?;
        if canonical.starts_with(&self.root) {
            Ok(canonical)
        } else {
            Err(WorkspaceError::Denied)
        }
    }
}

fn canonical_or_missing(path: &Path) -> Result<PathBuf, WorkspaceError> {
    let mut ancestor = Some(path);
    let mut suffix = Vec::new();
    while let Some(candidate) = ancestor {
        match candidate.canonicalize() {
            Ok(canonical) => {
                return Ok(suffix
                    .iter()
                    .rev()
                    .fold(canonical, |path, part| path.join(part)));
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                if let Some(name) = candidate.file_name() {
                    suffix.push(name.to_os_string());
                }
                ancestor = candidate.parent();
            }
            Err(error) => return Err(map_io_error(error)),
        }
    }
    Err(WorkspaceError::Denied)
}

impl From<WorkspaceError> for FileOperationError {
    fn from(error: WorkspaceError) -> Self {
        match error {
            WorkspaceError::Denied => Self::Denied,
            WorkspaceError::Missing => Self::Missing,
            WorkspaceError::Unreadable(reason) => Self::ReadFailed(reason),
        }
    }
}

/// The workspace restore contract, implemented by the file service.
///
/// `domain::workspace` owns the pure identity and resolver contract;
/// `workspaces::dock` owns the wire layout. Filesystem resolution stays here.
impl WorkspaceRestoreResolver for WorkspaceService {
    fn workspace_root(&self) -> &Path {
        &self.root
    }

    fn workspace_identity(&self) -> Result<WorkspaceId, IdentityError> {
        WorkspaceService::workspace_id(self)
    }

    fn canonical_file_identity(
        &self,
        path: &WorkspaceFileId,
    ) -> Result<WorkspaceFileId, RestorePathError> {
        self.editor_file_id(path).map_err(restore_path_error)
    }

    fn restored_path_status(
        &self,
        path: &WorkspaceFileId,
    ) -> Result<RestoredPathStatus, RestorePathError> {
        if path.as_path().is_absolute() {
            return match self.external_file_service(path) {
                Ok((service, relative)) => {
                    service.classify_path(&relative).map_err(restore_path_error)
                }
                Err(WorkspaceError::Missing) => Ok(RestoredPathStatus::Missing),
                Err(error) => Err(restore_path_error(error)),
            };
        }
        WorkspaceService::classify_path(self, path).map_err(restore_path_error)
    }
}

/// Narrows a service error to the workspace-state restore contract.
///
/// A missing path is [`RestorePathError::Denied`] here because every resolver
/// caller first asks for the path status; only a path that cannot exist inside
/// the root reaches this mapping as missing.
fn restore_path_error(error: WorkspaceError) -> RestorePathError {
    match error {
        WorkspaceError::Denied | WorkspaceError::Missing => RestorePathError::Denied,
        WorkspaceError::Unreadable(reason) => RestorePathError::Unreadable(reason),
    }
}

fn read_editable_bytes(mut reader: impl Read) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::with_capacity(64 * 1024);
    reader
        .by_ref()
        .take(MAX_EDITABLE_BYTES + 1)
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn validate_editable_bytes(bytes: &[u8]) -> Result<(&str, usize, LineEnding), FileOperationError> {
    if bytes.contains(&0) {
        return Err(FileOperationError::Binary);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| FileOperationError::UnsupportedEncoding)?;
    let logical_lines = logical_line_count(text);
    if logical_lines > MAX_EDITABLE_LOGICAL_LINES {
        return Err(FileOperationError::TooManyLines {
            lines: logical_lines,
            limit: MAX_EDITABLE_LOGICAL_LINES,
        });
    }
    Ok((text, logical_lines, detect_line_ending(text)))
}

pub(crate) fn validate_text_for_save(text: &str) -> Result<(), FileOperationError> {
    if text.len() as u64 > MAX_EDITABLE_BYTES {
        return Err(FileOperationError::Oversized {
            size: text.len() as u64,
            limit: MAX_EDITABLE_BYTES,
        });
    }
    validate_editable_bytes(text.as_bytes()).map(|_| ())
}

fn logical_line_count(text: &str) -> usize {
    let bytes = text.as_bytes();
    let mut lines = 1usize;
    let mut index = 0usize;
    while index < bytes.len() {
        match bytes[index] {
            b'\n' => lines += 1,
            b'\r' if bytes.get(index + 1) != Some(&b'\n') => lines += 1,
            _ => {}
        }
        index += 1;
    }
    lines
}

fn detect_line_ending(text: &str) -> LineEnding {
    let bytes = text.as_bytes();
    let mut has_lf = false;
    let mut has_crlf = false;
    let mut has_cr = false;
    let mut index = 0usize;
    while index < bytes.len() {
        match bytes[index] {
            b'\r' if bytes.get(index + 1) == Some(&b'\n') => {
                has_crlf = true;
                index += 1;
            }
            b'\r' => has_cr = true,
            b'\n' => has_lf = true,
            _ => {}
        }
        index += 1;
    }
    match (has_lf, has_crlf, has_cr) {
        (false, false, false) => LineEnding::None,
        (true, false, false) => LineEnding::Lf,
        (false, true, false) => LineEnding::CrLf,
        (false, false, true) => LineEnding::Cr,
        _ => LineEnding::Mixed,
    }
}

/// Encodes logical newlines for a write that must keep a file's convention.
///
/// The editor buffer holds logical newlines, so a save of a CRLF or CR file
/// would otherwise silently rewrite every line ending. The caller passes the
/// convention the loaded baseline reported:
///
/// - [`LineEnding::Lf`] collapses `\r\n` and lone `\r` to `\n`;
/// - [`LineEnding::CrLf`] and [`LineEnding::Cr`] first collapse, then expand;
/// - [`LineEnding::None`] has no stored convention, so the buffer is written
///   as it is — LF for anything the user typed;
/// - [`LineEnding::Mixed`] describes a file that was already mixed, so the
///   buffer is written as it is rather than guessing one convention.
///
/// Returns a borrow when the text needs no change, so an LF buffer costs no
/// extra allocation at the write handoff.
pub fn encode_line_endings(text: &str, line_ending: LineEnding) -> Cow<'_, str> {
    match line_ending {
        LineEnding::None | LineEnding::Mixed => Cow::Borrowed(text),
        LineEnding::Lf => collapse_to_logical_newlines(text),
        LineEnding::CrLf => Cow::Owned(collapse_to_logical_newlines(text).replace('\n', "\r\n")),
        LineEnding::Cr => Cow::Owned(collapse_to_logical_newlines(text).replace('\n', "\r")),
    }
}

/// Collapses `\r\n` and lone `\r` to `\n`, borrowing text that has no `\r`.
fn collapse_to_logical_newlines(text: &str) -> Cow<'_, str> {
    if !text.contains('\r') {
        return Cow::Borrowed(text);
    }
    Cow::Owned(text.replace("\r\n", "\n").replace('\r', "\n"))
}

fn fingerprint(metadata: &fs::Metadata, bytes: &[u8]) -> FileFingerprint {
    FileFingerprint {
        size: metadata.len(),
        modified_nanos: metadata.modified().ok().and_then(system_time_nanos),
        identity: file_identity(metadata),
        // File operations run on background workers; model comparisons only touch 32 bytes.
        content_digest: Sha256::digest(bytes).into(),
    }
}

fn missing_fingerprint() -> FileFingerprint {
    FileFingerprint {
        size: 0,
        modified_nanos: None,
        identity: None,
        content_digest: [0; 32],
    }
}

fn same_snapshot(left: &fs::Metadata, right: &fs::Metadata) -> bool {
    same_file(left, right)
        && left.len() == right.len()
        && left.modified().ok() == right.modified().ok()
}

#[cfg(unix)]
fn file_identity(metadata: &fs::Metadata) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt as _;
    Some((metadata.dev(), metadata.ino()))
}

#[cfg(not(unix))]
fn file_identity(_metadata: &fs::Metadata) -> Option<(u64, u64)> {
    None
}

#[cfg(windows)]
fn same_directory(left: &fs::Metadata, right: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt as _;
    match (
        (left.volume_serial_number(), left.file_index()),
        (right.volume_serial_number(), right.file_index()),
    ) {
        ((Some(left_volume), Some(left_index)), (Some(right_volume), Some(right_index))) => {
            left_volume == right_volume && left_index == right_index
        }
        _ => false,
    }
}

#[cfg(not(any(unix, windows)))]
fn same_directory(_left: &fs::Metadata, _right: &fs::Metadata) -> bool {
    false
}

#[cfg(not(unix))]
struct PortableGuard {
    path: PathBuf,
    parent_metadata: fs::Metadata,
    entry_metadata: Option<fs::Metadata>,
    armed: bool,
}

#[cfg(not(unix))]
impl Drop for PortableGuard {
    fn drop(&mut self) {
        if self.armed
            && self
                .path
                .parent()
                .and_then(|parent| fs::metadata(parent).ok())
                .is_some_and(|current| same_directory(&self.parent_metadata, &current))
            && self.entry_metadata.as_ref().is_none_or(|original| {
                fs::symlink_metadata(&self.path)
                    .ok()
                    .is_some_and(|entry| !entry.file_type().is_symlink())
                    && fs::metadata(&self.path)
                        .ok()
                        .is_some_and(|current| same_directory(original, &current))
            })
        {
            let _ = fs::remove_file(&self.path);
        }
    }
}

#[cfg(not(unix))]
impl PortableGuard {
    fn validate_entry(&self) -> Result<(), FileOperationError> {
        let original = self
            .entry_metadata
            .as_ref()
            .ok_or(FileOperationError::ChangedDuringOperation)?;
        let entry = fs::symlink_metadata(&self.path)
            .map_err(|_| FileOperationError::ChangedDuringOperation)?;
        if entry.file_type().is_symlink() {
            return Err(FileOperationError::ChangedDuringOperation);
        }
        let current =
            fs::metadata(&self.path).map_err(|_| FileOperationError::ChangedDuringOperation)?;
        if same_directory(original, &current) {
            Ok(())
        } else {
            Err(FileOperationError::ChangedDuringOperation)
        }
    }
}

#[cfg(any(test, not(unix)))]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum PortableDirectorySyncPolicy {
    Skip,
    Unsupported,
}

#[cfg(any(test, not(unix)))]
const fn portable_directory_sync_policy(is_windows: bool) -> PortableDirectorySyncPolicy {
    if is_windows {
        PortableDirectorySyncPolicy::Skip
    } else {
        PortableDirectorySyncPolicy::Unsupported
    }
}

#[cfg(any(test, not(unix)))]
fn run_portable_write<T>(
    policy: PortableDirectorySyncPolicy,
    operation: impl FnOnce() -> Result<T, FileOperationError>,
) -> Result<T, FileOperationError> {
    match policy {
        PortableDirectorySyncPolicy::Skip => operation(),
        PortableDirectorySyncPolicy::Unsupported => Err(unsupported_portable_write_error()),
    }
}

#[cfg(any(test, not(unix)))]
fn unsupported_portable_write_error() -> FileOperationError {
    FileOperationError::WriteFailed(
        "containing-directory sync is unsupported on this platform".into(),
    )
}

#[cfg(windows)]
fn sync_portable_directory(_parent: &Path) -> Result<(), FileOperationError> {
    // Rust's directory File::sync_all contract is not portable to Windows.
    // The staged or recreated file has already been synced by the caller.
    debug_assert_eq!(
        portable_directory_sync_policy(true),
        PortableDirectorySyncPolicy::Skip
    );
    Ok(())
}

#[cfg(not(any(unix, windows)))]
fn sync_portable_directory(_parent: &Path) -> Result<(), FileOperationError> {
    debug_assert_eq!(
        portable_directory_sync_policy(false),
        PortableDirectorySyncPolicy::Unsupported
    );
    Err(unsupported_portable_write_error())
}

#[cfg(not(unix))]
fn portable_temporary(path: &Path) -> Result<(fs::File, PortableGuard), FileOperationError> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    for _ in 0..32 {
        let name = format!(
            ".minipi-{}-{}.tmp",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let temp = path.with_file_name(name);
        let parent_metadata = fs::metadata(path.parent().ok_or(FileOperationError::Denied)?)
            .map_err(map_file_write_open_error)?;
        let guard = PortableGuard {
            path: temp.clone(),
            parent_metadata,
            entry_metadata: None,
            armed: false,
        };
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
        {
            Ok(file) => {
                let mut guard = PortableGuard {
                    armed: true,
                    ..guard
                };
                guard.entry_metadata = Some(file.metadata().map_err(map_file_write_error)?);
                return Ok((file, guard));
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(map_file_write_open_error(error)),
        }
    }
    Err(FileOperationError::WriteFailed(
        "temporary name exhausted".into(),
    ))
}

#[cfg(unix)]
mod unix_file {
    use std::ffi::{CString, OsStr, OsString};
    use std::fs::File;
    use std::io;
    use std::os::fd::{AsRawFd, FromRawFd};
    use std::os::unix::ffi::{OsStrExt, OsStringExt};
    use std::path::Path;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(1);

    pub fn name(value: &OsStr) -> io::Result<CString> {
        CString::new(value.as_bytes())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "NUL in file name"))
    }

    pub fn open_root(path: &Path) -> io::Result<File> {
        use std::os::unix::ffi::OsStrExt;
        let path = CString::new(path.as_os_str().as_bytes())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "NUL in path"))?;
        let fd = unsafe {
            libc::open(
                path.as_ptr(),
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            )
        };
        if fd < 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(unsafe { File::from_raw_fd(fd) })
        }
    }

    pub fn open_at(parent: &File, value: &OsStr, flags: libc::c_int) -> io::Result<File> {
        open_named(parent, &name(value)?, flags)
    }

    pub fn open_named(parent: &File, value: &CString, flags: libc::c_int) -> io::Result<File> {
        let fd = unsafe {
            libc::openat(
                parent.as_raw_fd(),
                value.as_ptr(),
                flags | libc::O_NOFOLLOW | libc::O_CLOEXEC,
                0o600,
            )
        };
        if fd < 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(unsafe { File::from_raw_fd(fd) })
        }
    }

    pub fn directory_names(parent: &File) -> io::Result<Vec<OsString>> {
        let descriptor = open_named(
            parent,
            &name(OsStr::new("."))?,
            libc::O_RDONLY | libc::O_DIRECTORY,
        )?;
        use std::os::fd::IntoRawFd;
        let fd = descriptor.into_raw_fd();
        let dir = unsafe { libc::fdopendir(fd) };
        if dir.is_null() {
            let error = io::Error::last_os_error();
            unsafe { libc::close(fd) };
            return Err(error);
        }
        struct Directory(*mut libc::DIR);
        impl Drop for Directory {
            fn drop(&mut self) {
                unsafe { libc::closedir(self.0) };
            }
        }
        let dir = Directory(dir);
        let mut names = Vec::new();
        loop {
            errno::set_errno(errno::Errno(0));
            let entry = unsafe { libc::readdir(dir.0) };
            if entry.is_null() {
                match readdir_null_result(errno::errno().0) {
                    Ok(()) => break,
                    Err(error) => return Err(error),
                }
            }
            let bytes = unsafe { std::ffi::CStr::from_ptr((*entry).d_name.as_ptr()) }.to_bytes();
            if bytes != b"." && bytes != b".." {
                names.push(OsString::from_vec(bytes.to_vec()));
            }
        }
        Ok(names)
    }

    pub(super) fn readdir_null_result(error_code: i32) -> io::Result<()> {
        if error_code == 0 {
            Ok(())
        } else {
            Err(io::Error::from_raw_os_error(error_code))
        }
    }

    pub fn entry_stat(parent: &File, value: &OsStr) -> io::Result<libc::stat> {
        let mut metadata = std::mem::MaybeUninit::<libc::stat>::uninit();
        let result = unsafe {
            libc::fstatat(
                parent.as_raw_fd(),
                name(value)?.as_ptr(),
                metadata.as_mut_ptr(),
                libc::AT_SYMLINK_NOFOLLOW,
            )
        };
        if result < 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(unsafe { metadata.assume_init() })
        }
    }

    pub fn rename(parent: &File, old: &CString, new: &CString) -> io::Result<()> {
        let result = unsafe {
            libc::renameat(
                parent.as_raw_fd(),
                old.as_ptr(),
                parent.as_raw_fd(),
                new.as_ptr(),
            )
        };
        if result < 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    pub struct CreatedGuard {
        parent: File,
        name: CString,
        identity: Option<(u64, u64)>,
        armed: bool,
    }

    impl CreatedGuard {
        pub fn prepare(parent: &File, name: CString) -> io::Result<Self> {
            Self::prepare_with(parent, name, || Ok(()))
        }

        pub fn prepare_with(
            parent: &File,
            name: CString,
            setup: impl FnOnce() -> io::Result<()>,
        ) -> io::Result<Self> {
            let parent = parent.try_clone()?;
            setup()?;
            Ok(Self {
                parent,
                name,
                identity: None,
                armed: false,
            })
        }
        pub fn arm(&mut self) {
            self.armed = true;
        }
        pub fn record_identity(&mut self, file: &File) -> io::Result<()> {
            use std::os::unix::fs::MetadataExt as _;
            let metadata = file.metadata()?;
            self.identity = Some((metadata.dev(), metadata.ino()));
            Ok(())
        }
        pub fn name(&self) -> &CString {
            &self.name
        }
        pub fn disarm(&mut self) {
            self.armed = false;
        }
    }

    impl Drop for CreatedGuard {
        fn drop(&mut self) {
            if !self.armed {
                return;
            }
            let mut stat = std::mem::MaybeUninit::<libc::stat>::uninit();
            let result = unsafe {
                libc::fstatat(
                    self.parent.as_raw_fd(),
                    self.name.as_ptr(),
                    stat.as_mut_ptr(),
                    libc::AT_SYMLINK_NOFOLLOW,
                )
            };
            if result == 0 {
                let stat = unsafe { stat.assume_init() };
                if self
                    .identity
                    .is_none_or(|identity| (stat.st_dev as u64, stat.st_ino) == identity)
                {
                    unsafe {
                        libc::unlinkat(self.parent.as_raw_fd(), self.name.as_ptr(), 0);
                    }
                }
            }
        }
    }

    pub fn temporary(parent: &File) -> io::Result<(File, CreatedGuard)> {
        temporary_with_setup(parent, || Ok(()))
    }

    pub fn temporary_with_setup(
        parent: &File,
        setup: impl FnOnce() -> io::Result<()>,
    ) -> io::Result<(File, CreatedGuard)> {
        let mut setup = Some(setup);
        for _ in 0..32 {
            let name = CString::new(format!(
                ".minipi-{}-{}.tmp",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ))
            .expect("ASCII temporary name");
            let mut guard = CreatedGuard::prepare_with(parent, name, || {
                if let Some(setup) = setup.take() {
                    setup()?;
                }
                Ok(())
            })?;
            match open_named(
                parent,
                guard.name(),
                libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL,
            ) {
                Ok(file) => {
                    guard.arm();
                    guard.record_identity(&file)?;
                    return Ok((file, guard));
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "temporary name exhausted",
        ))
    }
}

fn system_time_nanos(time: SystemTime) -> Option<u128> {
    time.duration_since(UNIX_EPOCH)
        .ok()
        .map(|value| value.as_nanos())
}

#[cfg(unix)]
fn same_file(left: &fs::Metadata, right: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt as _;

    left.dev() == right.dev() && left.ino() == right.ino()
}

#[cfg(not(unix))]
fn same_file(left: &fs::Metadata, right: &fs::Metadata) -> bool {
    left.len() == right.len()
        && left.modified().ok() == right.modified().ok()
        && left.is_file() == right.is_file()
}

fn map_file_read_error(error: io::Error) -> FileOperationError {
    match error.kind() {
        io::ErrorKind::NotFound => FileOperationError::Missing,
        io::ErrorKind::PermissionDenied => FileOperationError::Denied,
        _ => FileOperationError::ReadFailed(error.to_string()),
    }
}

fn map_file_write_open_error(error: io::Error) -> FileOperationError {
    match error.kind() {
        io::ErrorKind::NotFound => FileOperationError::Missing,
        io::ErrorKind::PermissionDenied => FileOperationError::Denied,
        _ => FileOperationError::WriteFailed(error.to_string()),
    }
}

fn map_file_write_error(error: io::Error) -> FileOperationError {
    FileOperationError::WriteFailed(error.to_string())
}

fn read_preview_bytes(mut reader: impl Read) -> io::Result<PreviewRead> {
    let mut bytes = Vec::with_capacity(64 * 1024);
    reader
        .by_ref()
        .take(MAX_PREVIEW_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_PREVIEW_BYTES {
        Ok(PreviewRead::Oversized)
    } else {
        Ok(PreviewRead::Complete(bytes))
    }
}

fn map_io_error(error: std::io::Error) -> WorkspaceError {
    match error.kind() {
        std::io::ErrorKind::NotFound => WorkspaceError::Missing,
        std::io::ErrorKind::PermissionDenied => WorkspaceError::Denied,
        _ => WorkspaceError::Unreadable(error.to_string()),
    }
}

fn preview_error(relative_path: PathBuf, error: std::io::Error) -> PreviewState {
    preview_workspace_error(relative_path, map_io_error(error))
}

fn preview_workspace_error(relative_path: PathBuf, error: WorkspaceError) -> PreviewState {
    match error {
        WorkspaceError::Denied => PreviewState::Denied { relative_path },
        WorkspaceError::Missing => PreviewState::Missing { relative_path },
        WorkspaceError::Unreadable(reason) => PreviewState::Unreadable {
            relative_path,
            reason,
        },
    }
}

#[cfg(test)]
mod tests {
    use crate::workspaces::registry::ProjectIdExt as _;
    use std::borrow::Cow;
    use std::fs;

    use super::{
        FileOperationError, LineEnding, MAX_EDITABLE_BYTES, MAX_EDITABLE_LOGICAL_LINES,
        MAX_PREVIEW_BYTES, PortableDirectorySyncPolicy, PreviewRead, PreviewState, WorkspaceError,
        WorkspaceService, encode_line_endings, logical_line_count, portable_directory_sync_policy,
        read_editable_bytes, read_preview_bytes, run_portable_write,
    };
    use crate::domain::workspace::{
        RestorePathError, RestoredPathStatus, WorkspaceFileId, WorkspaceId,
        WorkspaceRestoreResolver,
    };
    use tempfile::tempdir;

    struct CountingReader {
        bytes_read: u64,
    }

    impl std::io::Read for CountingReader {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            buffer.fill(b'x');
            self.bytes_read += buffer.len() as u64;
            Ok(buffer.len())
        }
    }

    #[cfg(unix)]
    fn create_fifo(path: &std::path::Path) {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt as _;

        let path = CString::new(path.as_os_str().as_bytes()).unwrap();
        let result = unsafe { libc::mkfifo(path.as_ptr(), 0o600) };
        assert_eq!(
            result,
            0,
            "failed to create FIFO: {}",
            std::io::Error::last_os_error()
        );
    }

    #[cfg(unix)]
    fn matching_open_descriptor_count(metadata: &fs::Metadata) -> usize {
        use std::mem::MaybeUninit;
        use std::os::unix::fs::MetadataExt as _;

        let descriptors = fs::read_dir("/dev/fd")
            .or_else(|_| fs::read_dir("/proc/self/fd"))
            .expect("the platform must expose open descriptors for this check");
        descriptors
            .filter_map(Result::ok)
            .filter_map(|entry| entry.file_name().to_str()?.parse::<i32>().ok())
            .filter(|descriptor| {
                let mut stat = MaybeUninit::<libc::stat>::uninit();
                if unsafe { libc::fstat(*descriptor, stat.as_mut_ptr()) } != 0 {
                    return false;
                }
                let stat = unsafe { stat.assume_init() };
                stat.st_dev as u64 == metadata.dev() && stat.st_ino == metadata.ino()
            })
            .count()
    }

    #[cfg(unix)]
    #[test]
    fn readdir_null_distinguishes_eof_from_error() {
        assert!(super::unix_file::readdir_null_result(0).is_ok());
        let error = super::unix_file::readdir_null_result(libc::EIO).unwrap_err();
        assert_eq!(error.raw_os_error(), Some(libc::EIO));
    }

    #[test]
    fn directories_sort_before_files() {
        let directory = tempdir().unwrap();
        fs::write(directory.path().join("b.txt"), "b").unwrap();
        fs::create_dir(directory.path().join("z-dir")).unwrap();
        fs::write(directory.path().join("a.txt"), "a").unwrap();
        let service = WorkspaceService::new(directory.path()).unwrap();
        let nodes = service.list_dir("").unwrap();
        let names: Vec<_> = nodes.iter().map(|node| node.name.as_str()).collect();
        assert_eq!(names, vec!["z-dir", "a.txt", "b.txt"]);
    }

    #[cfg(unix)]
    #[test]
    fn list_dir_preserves_raw_names_when_the_filesystem_stores_them() {
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt as _;
        use std::path::PathBuf;

        let directory = tempdir().unwrap();
        let raw = OsString::from_vec(b"invalid-\xff".to_vec());
        // APFS and some other filesystems reject non-UTF-8 names with EILSEQ,
        // so the raw-name listing contract is only observable where such a
        // name can exist at all.
        if fs::write(directory.path().join(&raw), "text").is_err() {
            eprintln!(
                "skipping the raw-name listing check: this filesystem rejects non-UTF-8 file names"
            );
            return;
        }
        fs::write(directory.path().join("valid.txt"), "text").unwrap();
        let service = WorkspaceService::new(directory.path()).unwrap();
        let nodes = service.list_dir("").unwrap();

        assert_eq!(nodes.len(), 2);
        let valid = nodes
            .iter()
            .find(|node| node.name == "valid.txt")
            .expect("the portable name must be listed");
        assert_eq!(valid.relative_path, PathBuf::from("valid.txt"));
        let raw_node = nodes
            .iter()
            .find(|node| node.relative_path.to_str().is_none())
            .expect("the raw name must be listed");
        assert_eq!(raw_node.relative_path, PathBuf::from(&raw));
        assert_eq!(raw_node.name, raw.to_string_lossy());
        assert!(!raw_node.is_directory);
        assert!(!raw_node.is_symlink);
        assert_eq!(raw_node.size, Some(4));
        assert!(
            WorkspaceFileId::new(&raw_node.relative_path).is_err(),
            "a raw name must still be refused by the file identity layer"
        );
    }

    #[test]
    fn preview_distinguishes_text_binary_oversized_and_missing() {
        let directory = tempdir().unwrap();
        fs::write(directory.path().join("text.txt"), "hello").unwrap();
        fs::write(directory.path().join("binary.bin"), [0xff, 0xfe]).unwrap();
        let oversized = fs::File::create(directory.path().join("large.txt")).unwrap();
        oversized.set_len(MAX_PREVIEW_BYTES + 1).unwrap();
        let service = WorkspaceService::new(directory.path()).unwrap();

        assert!(matches!(
            service.preview("text.txt"),
            PreviewState::Text { .. }
        ));
        assert!(matches!(
            service.preview("binary.bin"),
            PreviewState::Binary { .. }
        ));
        assert!(matches!(
            service.preview("large.txt"),
            PreviewState::Oversized { .. }
        ));
        assert!(matches!(
            service.preview("missing.txt"),
            PreviewState::Missing { .. }
        ));
    }

    #[test]
    fn preview_reader_stops_after_the_oversized_sentinel() {
        assert_eq!(
            read_preview_bytes(std::io::repeat(b'x')).unwrap(),
            PreviewRead::Oversized
        );
    }

    #[test]
    fn editable_reader_stops_after_the_oversized_sentinel() {
        let mut reader = CountingReader { bytes_read: 0 };
        let bytes = read_editable_bytes(&mut reader).unwrap();
        assert_eq!(bytes.len() as u64, MAX_EDITABLE_BYTES + 1);
        assert_eq!(reader.bytes_read, MAX_EDITABLE_BYTES + 1);
    }

    #[test]
    fn portable_directory_sync_policy_is_explicit_for_each_platform_class() {
        assert_eq!(
            portable_directory_sync_policy(true),
            PortableDirectorySyncPolicy::Skip
        );
        assert_eq!(
            portable_directory_sync_policy(false),
            PortableDirectorySyncPolicy::Unsupported
        );
    }

    #[test]
    fn unsupported_portable_write_rejects_save_and_recreate_before_mutation() {
        let directory = tempdir().unwrap();
        let original = directory.path().join("document.txt");
        fs::write(&original, "original").unwrap();
        let stage = directory.path().join(".document.tmp");
        let recreated = directory.path().join("new.txt");
        let mut calls = 0;

        let save = run_portable_write(portable_directory_sync_policy(false), || {
            calls += 1;
            fs::write(&stage, "replacement").unwrap();
            fs::rename(&stage, &original).unwrap();
            Ok(())
        });
        let recreate = run_portable_write(portable_directory_sync_policy(false), || {
            calls += 1;
            fs::write(&recreated, "new").unwrap();
            Ok(())
        });

        let unsupported = FileOperationError::WriteFailed(
            "containing-directory sync is unsupported on this platform".into(),
        );
        assert_eq!(save, Err(unsupported.clone()));
        assert_eq!(recreate, Err(unsupported));
        assert_eq!(calls, 0);
        assert_eq!(fs::read_to_string(&original).unwrap(), "original");
        assert!(!stage.exists());
        assert!(!recreated.exists());
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
        assert_eq!(
            run_portable_write(portable_directory_sync_policy(true), || Ok(42)),
            Ok(42)
        );
    }

    #[test]
    fn editable_text_enforces_utf8_binary_size_and_line_boundaries() {
        let directory = tempdir().unwrap();
        std::fs::write(
            directory.path().join("max-bytes.txt"),
            vec![b'x'; MAX_EDITABLE_BYTES as usize],
        )
        .unwrap();
        let oversized = std::fs::File::create(directory.path().join("oversized.txt")).unwrap();
        oversized.set_len(MAX_EDITABLE_BYTES + 1).unwrap();
        std::fs::write(directory.path().join("binary.txt"), b"text\0data").unwrap();
        std::fs::write(directory.path().join("encoding.txt"), [0xff, 0xfe]).unwrap();
        std::fs::write(
            directory.path().join("max-lines.txt"),
            "\n".repeat(MAX_EDITABLE_LOGICAL_LINES - 1),
        )
        .unwrap();
        std::fs::write(
            directory.path().join("too-many-lines.txt"),
            "\n".repeat(MAX_EDITABLE_LOGICAL_LINES),
        )
        .unwrap();
        let service = WorkspaceService::new(directory.path()).unwrap();
        let workspace_id = service.workspace_id().unwrap();

        let load = |path: &str| {
            service.load_editable_text(&workspace_id, &WorkspaceFileId::new(path).unwrap())
        };
        assert_eq!(
            load("max-bytes.txt").unwrap().text.len() as u64,
            MAX_EDITABLE_BYTES
        );
        assert!(matches!(
            load("oversized.txt"),
            Err(FileOperationError::Oversized { .. })
        ));
        assert_eq!(load("binary.txt"), Err(FileOperationError::Binary));
        assert_eq!(
            load("encoding.txt"),
            Err(FileOperationError::UnsupportedEncoding)
        );
        assert_eq!(
            load("max-lines.txt").unwrap().logical_lines,
            MAX_EDITABLE_LOGICAL_LINES
        );
        assert!(matches!(
            load("too-many-lines.txt"),
            Err(FileOperationError::TooManyLines { .. })
        ));
        assert_eq!(logical_line_count("a\r\nb\rc\n"), 4);
        assert_eq!(logical_line_count(""), 1);
        assert_eq!(logical_line_count("one\n"), 2);
        assert_eq!(logical_line_count("one\r\n"), 2);
        assert_eq!(logical_line_count("one\r"), 2);
    }

    fn encoded(text: &str, line_ending: LineEnding) -> String {
        encode_line_endings(text, line_ending).into_owned()
    }

    #[test]
    fn logical_newlines_are_encoded_to_the_stored_convention() {
        // An LF or convention-free buffer is borrowed, so it costs no copy.
        assert!(matches!(
            encode_line_endings("a\nb", LineEnding::Lf),
            Cow::Borrowed(_)
        ));
        assert!(matches!(
            encode_line_endings("a\nb", LineEnding::None),
            Cow::Borrowed(_)
        ));

        assert_eq!(encoded("a\nb", LineEnding::Lf), "a\nb");
        // A CRLF buffer collapses before it expands, so a typed \n becomes CRLF.
        assert_eq!(encoded("a\r\nb", LineEnding::Lf), "a\nb");
        assert_eq!(encoded("a\nb", LineEnding::CrLf), "a\r\nb");
        assert_eq!(encoded("a\r\nb", LineEnding::CrLf), "a\r\nb");
        assert_eq!(
            encoded("a\r\nb\r\nc", LineEnding::CrLf),
            "a\r\nb\r\nc",
            "an unedited CRLF buffer round-trips byte for byte"
        );
        assert_eq!(encoded("a\nb", LineEnding::Cr), "a\rb");
        assert_eq!(encoded("a\rb", LineEnding::Cr), "a\rb");
        assert_eq!(encoded("a\nb", LineEnding::None), "a\nb");

        // Mixed and convention-free files keep the buffer exactly as it is.
        assert_eq!(
            encoded("a\r\nb\nc", LineEnding::Mixed),
            "a\r\nb\nc",
            "a file that was already mixed is never rewritten to one convention"
        );
    }

    #[test]
    fn the_service_satisfies_the_restore_resolver_contract() {
        let directory = tempdir().unwrap();
        fs::create_dir(directory.path().join("src")).unwrap();
        fs::write(directory.path().join("src/main.rs"), "text").unwrap();
        let service = WorkspaceService::new(directory.path()).unwrap();
        assert_eq!(
            service.workspace_root(),
            directory.path().canonicalize().unwrap()
        );
        assert_eq!(
            service.workspace_identity().unwrap(),
            service.workspace_id().unwrap()
        );

        let file = WorkspaceFileId::new("src/main.rs").unwrap();
        assert_eq!(service.canonical_file_identity(&file).unwrap(), file);
        assert_eq!(
            service.restored_path_status(&file),
            Ok(RestoredPathStatus::File)
        );
        assert_eq!(
            service.restored_path_status(&WorkspaceFileId::new("src/gone.rs").unwrap()),
            Ok(RestoredPathStatus::Missing)
        );
        let directory_id = WorkspaceFileId::new("src").unwrap();
        assert_eq!(
            service.restored_path_status(&directory_id),
            Ok(RestoredPathStatus::Directory)
        );
        assert_eq!(
            service.canonical_file_identity(&directory_id),
            Err(RestorePathError::Unreadable(
                "workspace file path points to a directory".into()
            ))
        );
    }

    #[cfg(unix)]
    #[test]
    fn workspace_identity_resolves_a_symlinked_root() {
        use std::os::unix::fs::symlink;

        let directory = tempdir().unwrap();
        fs::create_dir(directory.path().join("actual")).unwrap();
        symlink(
            directory.path().join("actual"),
            directory.path().join("alias"),
        )
        .unwrap();

        let alias = directory.path().join("alias");
        let expected = crate::domain::workspace::ProjectId::from_canonical_root(
            &directory.path().join("actual"),
        )
        .unwrap();
        assert_eq!(
            crate::domain::workspace::ProjectId::from_canonical_root(&alias).unwrap(),
            expected
        );
        let encoded_alias = serde_json::to_string(alias.to_str().unwrap()).unwrap();
        assert_eq!(
            serde_json::from_str::<crate::domain::workspace::ProjectId>(&encoded_alias)
                .unwrap()
                .as_path(),
            alias.as_path()
        );
    }

    #[test]
    fn save_preserves_line_endings_and_rejects_external_changes() {
        let directory = tempdir().unwrap();
        let path = directory.path().join("document.txt");
        std::fs::write(&path, "first\r\nsecond\r\n").unwrap();
        let service = WorkspaceService::new(directory.path()).unwrap();
        let workspace_id = service.workspace_id().unwrap();
        let file_id = WorkspaceFileId::new("document.txt").unwrap();
        let loaded = service.load_editable_text(&workspace_id, &file_id).unwrap();
        assert_eq!(loaded.line_ending, LineEnding::CrLf);

        let saved = service
            .save_existing_file(&workspace_id, &file_id, &loaded.fingerprint, &loaded.text)
            .unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), loaded.text);

        std::fs::write(&path, "externally changed and longer").unwrap();
        assert!(matches!(
            service.save_existing_file(&workspace_id, &file_id, &saved, "local change"),
            Err(FileOperationError::Conflict(_))
        ));
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "externally changed and longer"
        );
    }

    #[test]
    fn staged_write_failure_preserves_the_original_and_removes_temp() {
        let directory = tempdir().unwrap();
        let path = directory.path().join("document.txt");
        fs::write(&path, "original").unwrap();
        let service = WorkspaceService::new(directory.path()).unwrap();
        let workspace = service.workspace_id().unwrap();
        let id = WorkspaceFileId::new("document.txt").unwrap();
        let baseline = service
            .load_editable_text(&workspace, &id)
            .unwrap()
            .fingerprint;
        assert!(matches!(
            service.save_with_pre_replace(&workspace, &id, &baseline, "replacement", || {
                Err(std::io::Error::other("injected sync failure"))
            }),
            Err(FileOperationError::WriteFailed(_))
        ));
        assert_eq!(fs::read_to_string(&path).unwrap(), "original");
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn temporary_cleanup_works_without_read_permission() {
        use std::os::unix::fs::PermissionsExt as _;
        let directory = tempdir().unwrap();
        let parent = super::unix_file::open_root(directory.path()).unwrap();
        let (temp, guard) = super::unix_file::temporary(&parent).unwrap();
        temp.set_permissions(fs::Permissions::from_mode(0o200))
            .unwrap();
        drop(guard);
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 0);
    }

    #[test]
    fn same_size_same_mtime_rewrite_and_replacement_conflict() {
        let directory = tempdir().unwrap();
        let path = directory.path().join("document.txt");
        fs::write(&path, "first").unwrap();
        let service = WorkspaceService::new(directory.path()).unwrap();
        let workspace = service.workspace_id().unwrap();
        let id = WorkspaceFileId::new("document.txt").unwrap();
        let baseline = service
            .load_editable_text(&workspace, &id)
            .unwrap()
            .fingerprint;
        let modified = fs::metadata(&path).unwrap().modified().unwrap();
        fs::write(&path, "other").unwrap();
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_times(fs::FileTimes::new().set_modified(modified))
            .unwrap();
        assert_eq!(
            service.stat_file(&workspace, &id).unwrap().modified_nanos,
            baseline.modified_nanos
        );
        assert_ne!(
            service.stat_file(&workspace, &id).unwrap().content_digest,
            baseline.content_digest
        );
        assert!(matches!(
            service.save_existing_file(&workspace, &id, &baseline, "local"),
            Err(FileOperationError::Conflict(_))
        ));
        #[cfg(unix)]
        {
            fs::write(directory.path().join("replacement.tmp"), "first").unwrap();
            fs::File::options()
                .write(true)
                .open(directory.path().join("replacement.tmp"))
                .unwrap()
                .set_times(fs::FileTimes::new().set_modified(modified))
                .unwrap();
            fs::rename(directory.path().join("replacement.tmp"), &path).unwrap();
            assert!(matches!(
                service.save_existing_file(&workspace, &id, &baseline, "local"),
                Err(FileOperationError::Conflict(_))
            ));
            assert_eq!(fs::read_to_string(path).unwrap(), "first");
        }
    }

    #[cfg(unix)]
    #[test]
    fn failed_cleanup_setup_creates_no_entry() {
        let directory = tempdir().unwrap();
        let parent = super::unix_file::open_root(directory.path()).unwrap();
        let name = super::unix_file::name(std::ffi::OsStr::new("new.txt")).unwrap();
        assert!(
            super::unix_file::CreatedGuard::prepare_with(&parent, name, || Err(
                std::io::Error::other("injected setup failure")
            ))
            .is_err()
        );
        assert!(
            super::unix_file::temporary_with_setup(&parent, || Err(std::io::Error::other(
                "injected setup failure"
            )))
            .is_err()
        );
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 0);
    }

    #[cfg(not(unix))]
    #[test]
    fn portable_save_rejects_parent_replacement_at_pre_replace_hook() {
        let workspace = tempdir().unwrap();
        fs::create_dir(workspace.path().join("src")).unwrap();
        fs::write(workspace.path().join("src/file.txt"), "original").unwrap();
        let service = WorkspaceService::new(workspace.path()).unwrap();
        let id = service.workspace_id().unwrap();
        let file = WorkspaceFileId::new("src/file.txt").unwrap();
        let baseline = service.load_editable_text(&id, &file).unwrap().fingerprint;
        let result = service.save_with_pre_replace(&id, &file, &baseline, "new", || {
            fs::rename(
                workspace.path().join("src"),
                workspace.path().join("parked"),
            )?;
            fs::create_dir(workspace.path().join("src"))?;
            fs::write(workspace.path().join("src/file.txt"), "outside")?;
            Ok(())
        });
        assert_eq!(result, Err(FileOperationError::ChangedDuringOperation));
        assert_eq!(
            fs::read_to_string(workspace.path().join("parked/file.txt")).unwrap(),
            "original"
        );
        assert_eq!(
            fs::read_to_string(workspace.path().join("src/file.txt")).unwrap(),
            "outside"
        );
    }

    #[cfg(not(unix))]
    #[test]
    fn portable_recreate_rejects_parent_replacement_at_pre_write_hook() {
        let workspace = tempdir().unwrap();
        fs::create_dir(workspace.path().join("src")).unwrap();
        let service = WorkspaceService::new(workspace.path()).unwrap();
        let id = service.workspace_id().unwrap();
        let file = WorkspaceFileId::new("src/new.txt").unwrap();
        let result = service.recreate_with_pre_write(&id, &file, "new", || {
            fs::rename(
                workspace.path().join("src"),
                workspace.path().join("parked"),
            )?;
            fs::create_dir(workspace.path().join("src"))?;
            Ok(())
        });
        assert_eq!(result, Err(FileOperationError::ChangedDuringOperation));
        assert!(!workspace.path().join("src/new.txt").exists());
        assert!(!workspace.path().join("parked/new.txt").exists());
    }

    #[cfg(unix)]
    #[test]
    fn recreate_rejects_parent_substitution_before_any_outside_write() {
        use std::os::unix::fs::symlink;
        let workspace = tempdir().unwrap();
        let outside = tempdir().unwrap();
        fs::create_dir(workspace.path().join("src")).unwrap();
        let service = WorkspaceService::new(workspace.path()).unwrap();
        let id = service.workspace_id().unwrap();
        let file = WorkspaceFileId::new("src/new.txt").unwrap();
        let result = service.recreate_with_pre_write(&id, &file, "secret", || {
            fs::rename(
                workspace.path().join("src"),
                workspace.path().join("parked"),
            )?;
            symlink(outside.path(), workspace.path().join("src"))?;
            Ok(())
        });
        assert!(matches!(result, Err(FileOperationError::Denied)));
        assert!(!outside.path().join("new.txt").exists());
        assert!(!workspace.path().join("parked/new.txt").exists());
    }

    #[cfg(unix)]
    #[test]
    fn staged_save_rejects_parent_substitution_without_outside_replacement() {
        use std::os::unix::fs::symlink;
        let workspace = tempdir().unwrap();
        let outside = tempdir().unwrap();
        fs::create_dir(workspace.path().join("src")).unwrap();
        fs::write(workspace.path().join("src/document.txt"), "original").unwrap();
        fs::write(outside.path().join("document.txt"), "outside!").unwrap();
        let service = WorkspaceService::new(workspace.path()).unwrap();
        let id = service.workspace_id().unwrap();
        let file = WorkspaceFileId::new("src/document.txt").unwrap();
        let baseline = service.load_editable_text(&id, &file).unwrap().fingerprint;
        let result = service.save_with_pre_replace(&id, &file, &baseline, "new text", || {
            fs::rename(
                workspace.path().join("src"),
                workspace.path().join("parked"),
            )?;
            symlink(outside.path(), workspace.path().join("src"))?;
            Ok(())
        });
        assert!(matches!(result, Err(FileOperationError::Denied)));
        assert_eq!(
            fs::read_to_string(outside.path().join("document.txt")).unwrap(),
            "outside!"
        );
        assert_eq!(
            fs::read_to_string(workspace.path().join("parked/document.txt")).unwrap(),
            "original"
        );
        assert_eq!(
            fs::read_dir(workspace.path().join("parked"))
                .unwrap()
                .count(),
            1
        );
    }

    #[test]
    fn deletion_requires_the_explicit_recreate_operation() {
        let directory = tempdir().unwrap();
        let path = directory.path().join("document.txt");
        std::fs::write(&path, "original").unwrap();
        let service = WorkspaceService::new(directory.path()).unwrap();
        let workspace_id = service.workspace_id().unwrap();
        let file_id = WorkspaceFileId::new("document.txt").unwrap();
        let loaded = service.load_editable_text(&workspace_id, &file_id).unwrap();
        std::fs::remove_file(&path).unwrap();

        assert_eq!(
            service.save_existing_file(&workspace_id, &file_id, &loaded.fingerprint, "local"),
            Err(FileOperationError::Missing)
        );
        service
            .recreate_missing_file_confirmed(&workspace_id, &file_id, "local\r\ntext")
            .unwrap();
        assert_eq!(std::fs::read_to_string(path).unwrap(), "local\r\ntext");
    }

    #[test]
    fn editable_operations_reject_a_different_workspace_identity() {
        let workspace = tempdir().unwrap();
        std::fs::write(workspace.path().join("file.txt"), "text").unwrap();
        let service = WorkspaceService::new(workspace.path()).unwrap();
        let other_id = WorkspaceId::new();
        let file_id = WorkspaceFileId::new("file.txt").unwrap();
        assert_eq!(
            service.load_editable_text(&other_id, &file_id),
            Err(FileOperationError::Denied)
        );
        assert_eq!(
            service.stat_file(&other_id, &file_id),
            Err(FileOperationError::Denied)
        );
    }

    #[test]
    fn same_project_worksets_reject_foreign_file_results() {
        let directory = tempdir().unwrap();
        std::fs::write(directory.path().join("file.txt"), "text").unwrap();
        let first_id = WorkspaceId::new();
        let second_id = WorkspaceId::new();
        let first = WorkspaceService::for_workspace(directory.path(), first_id.clone()).unwrap();
        let second = WorkspaceService::for_workspace(directory.path(), second_id.clone()).unwrap();
        let file = WorkspaceFileId::new("file.txt").unwrap();
        assert_eq!(first.root(), second.root());
        assert_eq!(first.workspace_id().unwrap(), first_id);
        assert_eq!(second.workspace_id().unwrap(), second_id);
        let loaded = first.load_editable_text(&first_id, &file).unwrap();
        assert_eq!(
            second.load_editable_text(&first_id, &file),
            Err(FileOperationError::Denied)
        );
        assert_eq!(
            first.stat_file(&second_id, &file),
            Err(FileOperationError::Denied)
        );
        assert_eq!(
            first.save_existing_file(&second_id, &file, &loaded.fingerprint, "foreign write"),
            Err(FileOperationError::Denied)
        );
        assert_eq!(
            first.recreate_missing_file_confirmed(
                &second_id,
                &WorkspaceFileId::new("missing.txt").unwrap(),
                "foreign creation"
            ),
            Err(FileOperationError::Denied)
        );
        assert_eq!(
            fs::read_to_string(directory.path().join("file.txt")).unwrap(),
            "text"
        );
        assert!(!directory.path().join("missing.txt").exists());
        assert_ne!(
            WorkspaceService::new(directory.path())
                .unwrap()
                .workspace_id()
                .unwrap(),
            WorkspaceService::new(directory.path())
                .unwrap()
                .workspace_id()
                .unwrap()
        );
    }

    #[test]
    fn parent_traversal_is_denied() {
        use std::path::Path;

        let directory = tempdir().unwrap();
        let service = WorkspaceService::new(directory.path()).unwrap();
        assert_eq!(
            service.resolve_existing(Path::new("../outside")),
            Err(WorkspaceError::Denied)
        );
    }

    #[test]
    fn file_identity_accepts_missing_contained_paths() {
        use std::path::Path;

        let directory = tempdir().unwrap();
        fs::create_dir(directory.path().join("src")).unwrap();
        let service = WorkspaceService::new(directory.path()).unwrap();
        let id = service.file_id("src/future.rs").unwrap();
        assert_eq!(id.as_path(), Path::new("src/future.rs"));
        assert_eq!(service.classify_path(&id), Ok(RestoredPathStatus::Missing));
    }

    #[cfg(unix)]
    #[test]
    fn symlink_aliases_resolve_to_one_file_identity() {
        use std::os::unix::fs::symlink;

        let directory = tempdir().unwrap();
        fs::create_dir(directory.path().join("actual")).unwrap();
        fs::write(directory.path().join("actual/file.txt"), "text").unwrap();
        symlink(
            directory.path().join("actual"),
            directory.path().join("alias"),
        )
        .unwrap();
        let service = WorkspaceService::new(directory.path()).unwrap();
        assert_eq!(
            service.file_id("alias/file.txt"),
            service.file_id("actual/file.txt")
        );
        assert_eq!(
            service.file_id("alias/future.txt"),
            service.file_id("actual/future.txt")
        );
    }

    #[cfg(unix)]
    #[test]
    fn symlink_escape_is_denied() {
        use std::os::unix::fs::symlink;

        let workspace = tempdir().unwrap();
        let outside = tempdir().unwrap();
        fs::write(outside.path().join("secret.txt"), "secret").unwrap();
        symlink(outside.path(), workspace.path().join("escape")).unwrap();
        let service = WorkspaceService::new(workspace.path()).unwrap();
        assert!(matches!(
            service.preview("escape/secret.txt"),
            PreviewState::Denied { .. }
        ));
        let missing = WorkspaceFileId::new("escape/missing.txt").unwrap();
        assert_eq!(service.classify_path(&missing), Err(WorkspaceError::Denied));

        let workspace_id = service.workspace_id().unwrap();
        let existing = WorkspaceFileId::new("escape/secret.txt").unwrap();
        assert_eq!(
            service.load_editable_text(&workspace_id, &existing),
            Err(FileOperationError::Denied)
        );
        assert_eq!(
            service.stat_file(&workspace_id, &existing),
            Err(FileOperationError::Denied)
        );
        assert_eq!(
            service.recreate_missing_file_confirmed(&workspace_id, &missing, "blocked"),
            Err(FileOperationError::Denied)
        );
        assert_eq!(
            service.save_existing_file(
                &workspace_id,
                &existing,
                &super::FileFingerprint {
                    size: 6,
                    modified_nanos: None,
                    identity: None,
                    content_digest: [0; 32],
                },
                "blocked",
            ),
            Err(FileOperationError::Denied)
        );
        let escape_node = service
            .list_dir("")
            .unwrap()
            .into_iter()
            .find(|node| node.name == "escape")
            .unwrap();
        assert!(escape_node.is_symlink);
        assert!(!escape_node.is_directory);
        assert_eq!(escape_node.size, None);
    }

    #[cfg(unix)]
    #[test]
    fn substituted_directory_never_lists_outside_entries() {
        use std::os::unix::fs::symlink;

        let workspace = tempdir().unwrap();
        let outside = tempdir().unwrap();
        fs::create_dir(workspace.path().join("child")).unwrap();
        fs::write(outside.path().join("secret"), "outside").unwrap();
        let service = WorkspaceService::new(workspace.path()).unwrap();
        let result = service.list_dir_with(std::path::Path::new("child"), || {
            fs::rename(workspace.path().join("child"), workspace.path().join("old")).unwrap();
            symlink(outside.path(), workspace.path().join("child")).unwrap();
        });
        assert!(
            result.is_err(),
            "the substituted directory must not return entries"
        );
    }

    #[cfg(not(unix))]
    #[test]
    fn replaced_directory_does_not_return_entries() {
        let workspace = tempdir().unwrap();
        fs::create_dir(workspace.path().join("child")).unwrap();
        let service = WorkspaceService::new(workspace.path()).unwrap();
        let result = service.list_dir_with(std::path::Path::new("child"), || {
            fs::rename(workspace.path().join("child"), workspace.path().join("old")).unwrap();
            fs::create_dir(workspace.path().join("child")).unwrap();
            fs::write(workspace.path().join("child/secret"), "substitute").unwrap();
        });
        assert!(
            result.is_err(),
            "a replaced directory must not return entries"
        );
    }

    #[cfg(unix)]
    #[test]
    fn substituted_file_never_previews_outside_content() {
        use std::os::unix::fs::symlink;

        let workspace = tempdir().unwrap();
        let outside = tempdir().unwrap();
        fs::create_dir(workspace.path().join("child")).unwrap();
        fs::write(workspace.path().join("child/note"), "inside").unwrap();
        fs::write(outside.path().join("note"), "secret").unwrap();
        let service = WorkspaceService::new(workspace.path()).unwrap();
        let preview = service.preview_with(std::path::Path::new("child/note"), || {
            fs::rename(workspace.path().join("child"), workspace.path().join("old")).unwrap();
            symlink(outside.path(), workspace.path().join("child")).unwrap();
        });
        assert!(!matches!(preview, PreviewState::Text { .. }));

        fs::remove_file(workspace.path().join("child")).unwrap();
        fs::rename(workspace.path().join("old"), workspace.path().join("child")).unwrap();
        let preview = service.preview_with(std::path::Path::new("child/note"), || {
            fs::remove_file(workspace.path().join("child/note")).unwrap();
            symlink(
                outside.path().join("note"),
                workspace.path().join("child/note"),
            )
            .unwrap();
        });
        assert!(!matches!(preview, PreviewState::Text { .. }));
    }

    #[cfg(unix)]
    #[test]
    fn editable_load_rejects_parent_symlink_substitution_without_leaking_a_descriptor() {
        use std::os::unix::fs::symlink;

        let workspace = tempdir().unwrap();
        let outside = tempdir().unwrap();
        fs::create_dir(workspace.path().join("child")).unwrap();
        fs::write(workspace.path().join("child/note"), "inside").unwrap();
        fs::write(outside.path().join("note"), "outside secret").unwrap();
        let service = WorkspaceService::new(workspace.path()).unwrap();
        let workspace_id = service.workspace_id().unwrap();
        let file_id = WorkspaceFileId::new("child/note").unwrap();

        let result = service.load_editable_text_with_pre_open(&workspace_id, &file_id, || {
            fs::rename(workspace.path().join("child"), workspace.path().join("old")).unwrap();
            symlink(outside.path(), workspace.path().join("child")).unwrap();
        });

        assert!(result.is_err(), "outside content must not become editable");
        assert_eq!(
            matching_open_descriptor_count(&fs::metadata(workspace.path().join("old")).unwrap()),
            0,
            "the rejected parent handle must be closed"
        );
    }

    #[cfg(unix)]
    #[test]
    fn stat_rejects_final_symlink_substitution_without_leaking_a_descriptor() {
        use std::os::unix::fs::symlink;

        let workspace = tempdir().unwrap();
        let outside = tempdir().unwrap();
        fs::write(workspace.path().join("note"), "inside").unwrap();
        fs::write(outside.path().join("note"), "outside secret").unwrap();
        let service = WorkspaceService::new(workspace.path()).unwrap();
        let workspace_id = service.workspace_id().unwrap();
        let file_id = WorkspaceFileId::new("note").unwrap();

        let result = service.stat_file_with_pre_open(&workspace_id, &file_id, || {
            fs::remove_file(workspace.path().join("note")).unwrap();
            symlink(outside.path().join("note"), workspace.path().join("note")).unwrap();
        });

        assert!(result.is_err(), "outside content must not be fingerprinted");
        assert_eq!(
            matching_open_descriptor_count(&fs::metadata(outside.path().join("note")).unwrap()),
            0,
            "the rejected outside file must not remain open"
        );
    }

    #[cfg(unix)]
    #[test]
    fn editable_load_rejects_a_fifo_without_blocking_or_leaking_a_descriptor() {
        use std::sync::mpsc;
        use std::time::Duration;

        let workspace = tempdir().unwrap();
        fs::write(workspace.path().join("note"), "inside").unwrap();
        let service = WorkspaceService::new(workspace.path()).unwrap();
        let workspace_id = service.workspace_id().unwrap();
        let file_id = WorkspaceFileId::new("note").unwrap();
        let fifo = workspace.path().join("note");
        let (sender, receiver) = mpsc::channel();

        let worker = std::thread::spawn(move || {
            let result = service.load_editable_text_with_pre_open(&workspace_id, &file_id, || {
                fs::remove_file(&fifo).unwrap();
                create_fifo(&fifo);
            });
            sender.send((result, fs::metadata(&fifo).unwrap())).unwrap();
        });
        let (result, metadata) = receiver
            .recv_timeout(Duration::from_secs(2))
            .expect("opening a substituted FIFO must not block");
        worker.join().unwrap();

        assert_eq!(result, Err(FileOperationError::NotRegularFile));
        assert_eq!(
            matching_open_descriptor_count(&metadata),
            0,
            "the rejected FIFO must be closed"
        );
    }

    #[cfg(unix)]
    #[test]
    fn stat_rejects_a_fifo_without_blocking_or_leaking_a_descriptor() {
        use std::sync::mpsc;
        use std::time::Duration;

        let workspace = tempdir().unwrap();
        fs::write(workspace.path().join("note"), "inside").unwrap();
        let service = WorkspaceService::new(workspace.path()).unwrap();
        let workspace_id = service.workspace_id().unwrap();
        let file_id = WorkspaceFileId::new("note").unwrap();
        let fifo = workspace.path().join("note");
        let (sender, receiver) = mpsc::channel();

        let worker = std::thread::spawn(move || {
            let result = service.stat_file_with_pre_open(&workspace_id, &file_id, || {
                fs::remove_file(&fifo).unwrap();
                create_fifo(&fifo);
            });
            sender.send((result, fs::metadata(&fifo).unwrap())).unwrap();
        });
        let (result, metadata) = receiver
            .recv_timeout(Duration::from_secs(2))
            .expect("statting a substituted FIFO must not block");
        worker.join().unwrap();

        assert_eq!(result, Err(FileOperationError::NotRegularFile));
        assert_eq!(
            matching_open_descriptor_count(&metadata),
            0,
            "the rejected FIFO must be closed"
        );
    }

    #[cfg(unix)]
    #[test]
    fn editable_operations_resolve_contained_symlink_aliases() {
        use std::os::unix::fs::symlink;

        let directory = tempdir().unwrap();
        std::fs::create_dir(directory.path().join("actual")).unwrap();
        std::fs::write(directory.path().join("actual/file.txt"), "text").unwrap();
        symlink(
            directory.path().join("actual"),
            directory.path().join("alias"),
        )
        .unwrap();
        let service = WorkspaceService::new(directory.path()).unwrap();
        let workspace_id = service.workspace_id().unwrap();
        let alias = WorkspaceFileId::new("alias/file.txt").unwrap();
        let loaded = service.load_editable_text(&workspace_id, &alias).unwrap();
        assert_eq!(
            loaded.file_id,
            WorkspaceFileId::new("actual/file.txt").unwrap()
        );
        service
            .save_existing_file(&workspace_id, &alias, &loaded.fingerprint, "changed")
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(directory.path().join("actual/file.txt")).unwrap(),
            "changed"
        );
        let alias_node = service
            .list_dir("")
            .unwrap()
            .into_iter()
            .find(|node| node.name == "alias")
            .unwrap();
        assert!(alias_node.is_symlink);
        assert!(alias_node.is_directory);
    }
}
