//! Encoded raster snapshots: only verified bytes cross the presentation boundary.
use std::sync::Arc;

use super::{
    read::map_file_read_error,
    snapshot::{fingerprint, same_file, same_snapshot},
    *,
};

pub const MAX_IMAGE_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FileImage {
    file_id: WorkspaceFileId,
    bytes: Arc<[u8]>,
    fingerprint: FileFingerprint,
}
impl FileImage {
    /// Reconstructs a daemon-provided immutable snapshot without touching the
    /// client filesystem. Size and digest must describe the exact received bytes.
    pub fn from_snapshot(
        file_id: WorkspaceFileId,
        bytes: Arc<[u8]>,
        fingerprint: FileFingerprint,
    ) -> Result<Self, FileOperationError> {
        if bytes.len() as u64 > MAX_IMAGE_BYTES {
            return Err(FileOperationError::Oversized {
                size: bytes.len() as u64,
                limit: MAX_IMAGE_BYTES,
            });
        }
        let digest: [u8; 32] = Sha256::digest(&bytes).into();
        if fingerprint.size != bytes.len() as u64 || fingerprint.content_digest != digest {
            return Err(FileOperationError::ChangedDuringOperation);
        }
        Ok(Self {
            file_id,
            bytes,
            fingerprint,
        })
    }
    pub fn file_id(&self) -> &WorkspaceFileId {
        &self.file_id
    }
    pub fn bytes(&self) -> Arc<[u8]> {
        self.bytes.clone()
    }
    pub fn fingerprint(&self) -> &FileFingerprint {
        &self.fingerprint
    }
}

pub fn is_image_path(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            ["png", "jpg", "jpeg", "webp", "gif", "bmp", "tif", "tiff"]
                .iter()
                .any(|candidate| ext.eq_ignore_ascii_case(candidate))
        })
}

impl WorkspaceService {
    /// Background-only image read. Explicit external targets use the same
    /// parent-scoped authority as text editors; relative targets stay contained.
    pub fn load_image(
        &self,
        workspace: &WorkspaceId,
        file: &WorkspaceFileId,
    ) -> Result<FileImage, FileOperationError> {
        self.validate_workspace(workspace)?;
        if file.as_path().is_absolute() {
            let (service, relative) = self.external_file_service(file)?;
            let mut loaded = service.load_image(workspace, &relative)?;
            loaded.file_id = file.clone();
            return Ok(loaded);
        }
        self.load_image_with(workspace, file, || {})
    }

    fn load_image_with(
        &self,
        workspace: &WorkspaceId,
        file: &WorkspaceFileId,
        before_open: impl FnOnce(),
    ) -> Result<FileImage, FileOperationError> {
        let file_id = self.resolve_file_operation(workspace, file)?;
        let (path, mut handle) =
            self.verified_read_handle(file_id.as_path(), false, before_open)?;
        let before = handle.metadata().map_err(map_file_read_error)?;
        if !before.is_file() {
            return Err(FileOperationError::NotRegularFile);
        }
        if before.len() > MAX_IMAGE_BYTES {
            return Err(FileOperationError::Oversized {
                size: before.len(),
                limit: MAX_IMAGE_BYTES,
            });
        }
        let bytes = read_image_bytes(&mut handle).map_err(map_file_read_error)?;
        let after = handle.metadata().map_err(map_file_read_error)?;
        self.revalidate_read_handle(file_id.as_path(), &path, &handle)?;
        if bytes.len() as u64 > MAX_IMAGE_BYTES || after.len() > MAX_IMAGE_BYTES {
            return Err(FileOperationError::Oversized {
                size: after.len().max(bytes.len() as u64),
                limit: MAX_IMAGE_BYTES,
            });
        }
        if !same_snapshot(&before, &after) || !same_file(&before, &after) {
            return Err(FileOperationError::ChangedDuringOperation);
        }
        Ok(FileImage {
            file_id,
            fingerprint: fingerprint(&after, &bytes),
            bytes: bytes.into(),
        })
    }
}

fn read_image_bytes(reader: impl Read) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader.take(MAX_IMAGE_BYTES + 1).read_to_end(&mut bytes)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests;
