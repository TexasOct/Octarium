//! Durable setup and validation for application-private directories.
use std::{fs, path::Path};

pub(super) fn private_directory(path: &Path) -> std::io::Result<()> {
    private_directory_with_sync(path, &mut sync_directory)?;
    verify_private_directory(path)
}

// Verify only the caller's dedicated draft directory, not shared ancestors
// such as /tmp or the user's home. Refuse a public root instead of silently
// chmod-ing an arbitrary caller-supplied existing directory.
pub(super) fn verify_private_directory(path: &Path) -> std::io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "client draft root must be a private directory, not a symlink",
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        // SAFETY: geteuid has no arguments or memory/lifetime requirements.
        let owned = metadata.uid() == unsafe { libc::geteuid() };
        if !owned || metadata.mode() & 0o077 != 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "client draft root must be owned by the current user with private permissions",
            ));
        }
    }
    Ok(())
}

pub(super) fn private_directory_with_sync(
    path: &Path,
    sync: &mut impl FnMut(&Path) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty());
    if let Some(parent) = parent {
        private_directory_with_sync(parent, sync)?;
    }
    if !path.is_dir() {
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        match builder.create(path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists && path.is_dir() => {}
            Err(error) => return Err(error),
        }
    }
    // Existence is not evidence that an earlier directory fsync succeeded.
    sync(path)?;
    if let Some(parent) = parent {
        sync(parent)?;
    }
    Ok(())
}

pub(super) fn sync_directory(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    fs::File::open(path)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}
