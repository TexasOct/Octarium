//! Native authority/thread locators and process-lifetime claims. No transcript
//! descriptors or snapshots are written by Octarium.
use std::{
    fs::{self, OpenOptions},
    path::{Path, PathBuf},
};

use octarium_agent_protocol::{NativeSessionIdentity, NativeSessionRef};
use octarium_domain::SessionId;
use sha2::{Digest, Sha256};

pub(crate) const NAMESPACE: &str = "codex-app-server";

pub(crate) fn identity(home: &Path, thread: &str) -> Result<NativeSessionIdentity, String> {
    if !home.is_absolute()
        || home.components().any(|component| {
            matches!(
                component,
                std::path::Component::ParentDir | std::path::Component::CurDir
            )
        })
        || home.as_os_str().as_encoded_bytes().contains(&0)
        || crate::protocol::token(&serde_json::json!(thread)).is_none()
    {
        return Err("Invalid Codex native authority/thread identity".into());
    }
    let value = serde_json::to_string(&(home, thread)).map_err(|error| error.to_string())?;
    Ok(NativeSessionIdentity::new(
        SessionId::new(thread),
        NativeSessionRef::opaque(NAMESPACE, value),
    )
    .with_authority(home.to_path_buf()))
}
pub(crate) fn decode(native: &NativeSessionRef) -> Result<NativeSessionIdentity, String> {
    let NativeSessionRef::Opaque { namespace, value } = native else {
        return Err("Codex requires a native authority/thread locator".into());
    };
    if namespace != NAMESPACE || value.len() > 16384 {
        return Err("Invalid Codex native locator".into());
    }
    let (home, thread): (PathBuf, String) =
        serde_json::from_str(value).map_err(|error| error.to_string())?;
    let identity = identity(&home, &thread)?;
    if identity.locator != *native {
        return Err("Non-canonical Codex native locator".into());
    }
    Ok(identity)
}
pub(crate) fn claim_key(native: &NativeSessionIdentity) -> &[u8] {
    let NativeSessionRef::Opaque { value, .. } = &native.locator else {
        unreachable!("validated Codex locator")
    };
    value.as_bytes()
}
/// Native (CODEX_HOME, threadId) exclusion, independent of transcript inodes.
pub(crate) struct Claim(std::fs::File);
impl Claim {
    #[cfg(unix)]
    pub(crate) fn acquire(identity: &[u8]) -> Result<Self, String> {
        use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
        let root = Path::new("/tmp").join(format!(
            "octarium-codex-claims-{}",
            nix::unistd::geteuid().as_raw()
        ));
        match std::fs::DirBuilder::new().mode(0o700).create(&root) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.to_string()),
        }
        let meta = fs::symlink_metadata(&root).map_err(|e| e.to_string())?;
        if !meta.is_dir()
            || meta.file_type().is_symlink()
            || meta.uid() != nix::unistd::geteuid().as_raw()
            || meta.mode() & 0o077 != 0
        {
            return Err("Codex claim directory is not private".into());
        }
        let digest = Sha256::digest(identity)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(root.join(digest))
            .map_err(|e| e.to_string())?;
        let meta = file.metadata().map_err(|e| e.to_string())?;
        if !meta.is_file()
            || meta.uid() != nix::unistd::geteuid().as_raw()
            || meta.mode() & 0o077 != 0
        {
            return Err("Codex claim file is not private".into());
        }
        match file.try_lock() {
            Ok(()) => {}
            Err(std::fs::TryLockError::WouldBlock) => {
                return Err("Codex native session is already owned by another runtime".into());
            }
            Err(std::fs::TryLockError::Error(error)) => return Err(error.to_string()),
        }
        Ok(Self(file))
    }
}
impl Drop for Claim {
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            let _ = self.0.unlock();
        }
    }
}

#[cfg(test)]
mod tests;
