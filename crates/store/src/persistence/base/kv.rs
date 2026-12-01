//! Pooled embedded key-value databases backed by `redb`.
//!
//! `redb` acquires an exclusive lock per database file, so independent callers
//! in the same process that open the same path share one `Arc<Database>` via a
//! weak-reference table and release the file lock as soon as the last owner drops.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock, Weak},
};

use anyhow::{Context as _, Result, bail};
use redb::Database;

static DATABASES: OnceLock<Mutex<HashMap<PathBuf, Weak<Database>>>> = OnceLock::new();

fn registry() -> &'static Mutex<HashMap<PathBuf, Weak<Database>>> {
    DATABASES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn normalized_key(path: &Path, create_parent: bool) -> Result<PathBuf> {
    let file_name = path.file_name().context("database path has no file name")?;
    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    if create_parent {
        fs::create_dir_all(parent)?;
    }
    let canonical_parent = match fs::canonicalize(parent) {
        Ok(canonical) => canonical,
        Err(_) if !create_parent => parent.to_path_buf(),
        Err(error) => return Err(error.into()),
    };
    Ok(canonical_parent.join(file_name))
}

/// Open an existing `redb` database or create it if missing.
pub(crate) fn open_or_create(path: &Path) -> Result<Arc<Database>> {
    let key = normalized_key(path, true)?;
    let mut guard = registry()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.retain(|_, weak| weak.strong_count() > 0);
    if let Some(existing) = guard.get(&key).and_then(Weak::upgrade) {
        return Ok(existing);
    }
    let db = Arc::new(Database::create(&key).with_context(|| {
        format!(
            "failed to open or create redb database at {}",
            key.display()
        )
    })?);
    guard.insert(key, Arc::downgrade(&db));
    Ok(db)
}

/// Open an existing `redb` database without creating a new file on disk.
pub(crate) fn open_existing(path: &Path) -> Result<Option<Arc<Database>>> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            if !metadata.is_file() {
                bail!("database path is not a regular file: {}", path.display());
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    }
    let key = normalized_key(path, false)?;
    let mut guard = registry()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.retain(|_, weak| weak.strong_count() > 0);
    if let Some(existing) = guard.get(&key).and_then(Weak::upgrade) {
        return Ok(Some(existing));
    }
    match fs::symlink_metadata(&key) {
        Ok(metadata) if metadata.is_file() => {}
        Ok(_) => bail!("database path is not a regular file: {}", key.display()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    }
    let db = Arc::new(
        Database::open(&key)
            .with_context(|| format!("failed to open redb database at {}", key.display()))?,
    );
    guard.insert(key, Arc::downgrade(&db));
    Ok(Some(db))
}
