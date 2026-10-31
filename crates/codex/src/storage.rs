//! MiniPi-owned descriptors, not Codex private rollout files. Native persistence
//! and hydration use public App Server methods; this cache grants no execution.
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use minipi_agent_protocol::{AgentCatalogError, NativeSessionRef};
use minipi_domain::SessionId;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const MAX_DESCRIPTOR: u64 = 16 * 1024 * 1024;
pub(crate) const KIND: &str = "minipi.codex.session";

#[derive(Clone)]
pub(crate) struct Descriptor {
    pub(crate) path: PathBuf,
    pub(crate) header: Value,
    pub(crate) snapshot: Value,
}
fn io(error: impl ToString) -> AgentCatalogError {
    AgentCatalogError::Io {
        detail: error.to_string(),
    }
}
fn corrupt(error: impl ToString) -> AgentCatalogError {
    AgentCatalogError::Corrupt {
        detail: error.to_string(),
    }
}

pub(crate) fn path(root: &Path, id: &SessionId) -> Result<PathBuf, String> {
    if id.0.is_empty()
        || id.0.len() > 256
        || !id
            .0
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
    {
        return Err("Codex local session identity cannot form a descriptor filename".into());
    }
    Ok(root.join(format!("{}.codex.jsonl", id.0)))
}
pub(crate) fn read(
    path: &Path,
    workspace: &Path,
    expected: &SessionId,
) -> Result<Descriptor, AgentCatalogError> {
    let metadata = fs::symlink_metadata(path).map_err(io)?;
    if metadata.file_type().is_symlink() || !metadata.is_file() || metadata.len() > MAX_DESCRIPTOR {
        return Err(corrupt("Codex descriptor must be a bounded regular file"));
    }
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options.open(path).map_err(io)?;
    let opened = file.metadata().map_err(io)?;
    if !opened.is_file() || opened.len() > MAX_DESCRIPTOR {
        return Err(corrupt(
            "Codex descriptor handle is not a bounded regular file",
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if opened.dev() != metadata.dev() || opened.ino() != metadata.ino() {
            return Err(corrupt("Codex descriptor changed during capture"));
        }
    }
    let mut bytes = Vec::new();
    file.take(MAX_DESCRIPTOR + 1)
        .read_to_end(&mut bytes)
        .map_err(io)?;
    decode(path, workspace, expected, &bytes)
}
pub(crate) fn decode(
    path: &Path,
    workspace: &Path,
    expected: &SessionId,
    bytes: &[u8],
) -> Result<Descriptor, AgentCatalogError> {
    if bytes.len() as u64 > MAX_DESCRIPTOR || !bytes.ends_with(b"\n") {
        return Err(corrupt("Codex descriptor is overbound or incomplete"));
    }
    let mut lines = bytes.split(|byte| *byte == b'\n');
    let header: Value =
        serde_json::from_slice(lines.next().unwrap_or_default()).map_err(corrupt)?;
    validate_header(&header, workspace, expected)?;
    let snapshot: Value =
        serde_json::from_slice(lines.next().unwrap_or_default()).map_err(corrupt)?;
    if lines.any(|line| !line.is_empty()) || !snapshot.is_object() {
        return Err(corrupt("Invalid Codex snapshot envelope"));
    }
    Ok(Descriptor {
        path: path.into(),
        header,
        snapshot,
    })
}
pub(crate) fn validate_header(
    header: &Value,
    workspace: &Path,
    expected: &SessionId,
) -> Result<(), AgentCatalogError> {
    if header["type"] != KIND
        || header["version"] != 1
        || header["id"].as_str() != Some(&expected.0)
        || crate::protocol::token(&header["threadId"]).is_none()
        || !header["codexHome"].is_string()
    {
        return Err(corrupt("Codex descriptor identity/version is invalid"));
    }
    let cwd = header["cwd"]
        .as_str()
        .ok_or_else(|| corrupt("Codex descriptor has no cwd"))?;
    if fs::canonicalize(cwd).map_err(io)? != fs::canonicalize(workspace).map_err(io)? {
        return Err(AgentCatalogError::Denied {
            detail: "Codex descriptor belongs to a different workspace".into(),
        });
    }
    Ok(())
}
/// OS lock lifetime is independent of mutable descriptor inodes. Both fresh
/// descriptor claims and native authority/thread claims survive atomic writes.
pub(crate) struct Claim(std::fs::File);
impl Claim {
    #[cfg(unix)]
    pub(crate) fn acquire(identity: &[u8]) -> Result<Self, String> {
        use std::os::unix::{
            fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
            io::AsRawFd,
        };
        let root = Path::new("/tmp").join(format!("minipi-codex-claims-{}", unsafe {
            libc::geteuid()
        }));
        match std::fs::DirBuilder::new().mode(0o700).create(&root) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.to_string()),
        }
        let meta = fs::symlink_metadata(&root).map_err(|e| e.to_string())?;
        if !meta.is_dir()
            || meta.file_type().is_symlink()
            || meta.uid() != unsafe { libc::geteuid() }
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
        if !meta.is_file() || meta.uid() != unsafe { libc::geteuid() } || meta.mode() & 0o077 != 0 {
            return Err("Codex claim file is not private".into());
        }
        if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
            return Err("Codex native session is already owned by another runtime".into());
        }
        Ok(Self(file))
    }
}
impl Drop for Claim {
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            use std::os::unix::io::AsRawFd;
            unsafe { libc::flock(self.0.as_raw_fd(), libc::LOCK_UN) };
        }
    }
}

pub(crate) fn create(
    path: PathBuf,
    workspace: &Path,
    id: &SessionId,
    thread: &str,
    home: &str,
) -> Result<Descriptor, String> {
    if path.exists() {
        return Err("Codex descriptor already exists; explicit resume is required".into());
    }
    let descriptor = Descriptor {
        path,
        header: json!({"type":KIND,"version":1,"id":id.0,
        "cwd":fs::canonicalize(workspace).map_err(|e|e.to_string())?,"threadId":thread,"codexHome":home}),
        snapshot: json!({"items":[],"selection":{},"updatedAt":0}),
    };
    descriptor.write()?;
    Ok(descriptor)
}
impl Descriptor {
    pub(crate) fn native(&self) -> NativeSessionRef {
        NativeSessionRef::file(&self.path)
    }
    pub(crate) fn thread(&self) -> &str {
        self.header["threadId"]
            .as_str()
            .expect("validated descriptor")
    }
    pub(crate) fn home(&self) -> &str {
        self.header["codexHome"]
            .as_str()
            .expect("validated descriptor")
    }
    pub(crate) fn write(&self) -> Result<(), String> {
        static SEQUENCE: AtomicU64 = AtomicU64::new(0);
        let parent = self.path.parent().ok_or("Codex descriptor has no parent")?;
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        let temp = parent.join(format!(
            ".codex-{}-{}.tmp",
            std::process::id(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let result = (|| {
            let mut file = options.open(&temp).map_err(|e| e.to_string())?;
            let mut total = 0;
            for value in [&self.header, &self.snapshot] {
                let bytes = serde_json::to_vec(value).map_err(|e| e.to_string())?;
                total += bytes.len() + 1;
                if total as u64 > MAX_DESCRIPTOR {
                    return Err("Codex descriptor exceeds bound".into());
                }
                file.write_all(&bytes)
                    .and_then(|_| file.write_all(b"\n"))
                    .map_err(|e| e.to_string())?;
            }
            file.sync_all().map_err(|e| e.to_string())?;
            fs::rename(&temp, &self.path).map_err(|e| e.to_string())?;
            std::fs::File::open(parent)
                .and_then(|directory| directory.sync_all())
                .map_err(|e| e.to_string())
        })();
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        result
    }
}

#[cfg(test)]
mod tests;
