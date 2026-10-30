use std::{
    fs::{DirBuilder, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

/// The supervisor and each physical process worker retain this source lease.
#[derive(Debug)]
pub(super) struct LivenessBridge {
    directory: PathBuf,
    extension: PathBuf,
}

impl LivenessBridge {
    pub(super) fn create() -> io::Result<Self> {
        static SEQUENCE: AtomicU64 = AtomicU64::new(0);
        let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let tick = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "minipi-liveness-{}-{tick:x}-{sequence:x}",
            std::process::id()
        ));
        let mut builder = DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt as _;
            builder.mode(0o700);
        }
        builder.create(&directory)?;
        let bridge = Self {
            extension: directory.join(crate::assets::BRIDGE_ENTRY),
            directory,
        };
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(0o600);
        }
        for (name, source) in crate::assets::BRIDGE {
            options
                .open(bridge.directory.join(name))?
                .write_all(source)?;
        }
        Ok(bridge)
    }

    pub(super) fn path(&self) -> &Path {
        &self.extension
    }

    pub(super) fn preload(&self) -> PathBuf {
        self.directory.join(crate::assets::SUBAGENTS_PRELOAD)
    }
}

impl Drop for LivenessBridge {
    fn drop(&mut self) {
        for (name, _) in crate::assets::BRIDGE {
            let _ = std::fs::remove_file(self.directory.join(name));
        }
        let _ = std::fs::remove_dir(&self.directory);
    }
}

#[cfg(test)]
mod tests;
