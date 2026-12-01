//! Chunked daemon image transfer over `files.access` with SHA-256 verification.
use std::sync::Arc;

use octarium_domain::workspace::WorkspaceFileId;
use octarium_store::files::{
    FileImage, FileImageSnapshotExt as _, FileOperationError, MAX_IMAGE_BYTES,
};
use octarium_wire::files::{WireFileOperation, WireFileValue};
use tokio::sync::Semaphore;

use super::{
    RemoteFiles,
    source::{failure, path as wire_path, unexpected},
};

/// Daemon `FileService` reserves `MAX_IMAGE_BYTES` (32 MiB) per in-flight open
/// against a 64 MiB daemon memory budget. Bounding client-side concurrency to
/// 2 keeps multi-image messages from tripping daemon admission limits.
static IMAGE_LOAD_SLOTS: Semaphore = Semaphore::const_new(2);

struct CloseGuard {
    files: RemoteFiles,
    image: Option<u64>,
}

impl CloseGuard {
    fn disarm(&mut self) -> Option<u64> {
        self.image.take()
    }
}

impl Drop for CloseGuard {
    fn drop(&mut self) {
        if let Some(image) = self.image.take() {
            let files = self.files.clone();
            crate::async_runtime::spawn(async move {
                let _ = files
                    .execute_async(WireFileOperation::ImageClose { image })
                    .await;
            });
        }
    }
}

impl RemoteFiles {
    pub(crate) async fn load_image_async(
        &self,
        file: &WorkspaceFileId,
    ) -> Result<FileImage, FileOperationError> {
        let _permit = IMAGE_LOAD_SLOTS
            .acquire()
            .await
            .map_err(|_| FileOperationError::ReadFailed("image loader closed".into()))?;
        let path = wire_path(file)?;
        let opened = call_async(self, WireFileOperation::ImageOpen { path }).await?;
        let WireFileValue::Image {
            image,
            path: canonical,
            fingerprint,
            size,
        } = opened
        else {
            return Err(unexpected());
        };
        let mut guard = CloseGuard {
            files: self.clone(),
            image: Some(image),
        };
        if size > MAX_IMAGE_BYTES {
            return Err(FileOperationError::Oversized {
                size,
                limit: MAX_IMAGE_BYTES,
            });
        }
        let expected_len = usize::try_from(size).map_err(|_| FileOperationError::Oversized {
            size,
            limit: MAX_IMAGE_BYTES,
        })?;
        let mut bytes = Vec::with_capacity(expected_len);
        while bytes.len() < expected_len {
            let offset = bytes.len() as u64;
            let value = call_async(self, WireFileOperation::ImageRead { image, offset }).await?;
            let WireFileValue::ImageChunk {
                image: chunk_image,
                offset: chunk_offset,
                bytes: chunk,
            } = value
            else {
                return Err(unexpected());
            };
            if chunk_image != image
                || chunk_offset != offset
                || chunk.is_empty()
                || bytes.len().saturating_add(chunk.len()) > expected_len
            {
                return Err(FileOperationError::ChangedDuringOperation);
            }
            bytes.extend_from_slice(&chunk);
        }
        if let Some(image) = guard.disarm() {
            let _ = self
                .execute_async(WireFileOperation::ImageClose { image })
                .await;
        }
        let canonical = canonical.to_path_buf();
        let file_id = if canonical.is_absolute() {
            WorkspaceFileId::from_absolute_path(canonical)
        } else {
            WorkspaceFileId::new(canonical)
        }
        .map_err(|_| FileOperationError::Denied)?;
        FileImage::from_snapshot(file_id, Arc::from(bytes), (&fingerprint).into())
    }
}

async fn call_async(
    files: &RemoteFiles,
    operation: WireFileOperation,
) -> Result<WireFileValue, FileOperationError> {
    files
        .execute_async(operation)
        .await
        .map_err(|error| FileOperationError::ReadFailed(error.to_string()))?
        .map_err(failure)
}
