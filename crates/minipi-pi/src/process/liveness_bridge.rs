use std::fs::{DirBuilder, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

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
            extension: directory.join("app-bridge.ts"),
            directory,
        };
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(0o600);
        }
        for (name, source) in [
            ("liveness.ts", include_bytes!("liveness.ts").as_slice()),
            ("subagents_bridge.ts", include_bytes!("subagents_bridge.ts").as_slice()),
            ("app-bridge.ts", b"import liveness from './liveness.ts';\nimport subagents from './subagents_bridge.ts';\nexport default function(pi) { liveness(pi); subagents(pi); }\n".as_slice()),
        ] {
            options.open(bridge.directory.join(name))?.write_all(source)?;
        }
        Ok(bridge)
    }

    pub(super) fn path(&self) -> &Path {
        &self.extension
    }
}

impl Drop for LivenessBridge {
    fn drop(&mut self) {
        for name in ["app-bridge.ts", "liveness.ts", "subagents_bridge.ts"] {
            let _ = std::fs::remove_file(self.directory.join(name));
        }
        let _ = std::fs::remove_dir(&self.directory);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn bridge_source_is_private_and_owned_until_the_last_process_lease() {
        let bridge = Arc::new(LivenessBridge::create().unwrap());
        let extension = bridge.path().to_path_buf();
        let directory = bridge.directory.clone();
        assert!(extension.is_file());
        assert!(directory.join("liveness.ts").is_file());
        assert!(directory.join("subagents_bridge.ts").is_file());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            assert_eq!(
                std::fs::metadata(&directory).unwrap().permissions().mode() & 0o777,
                0o700
            );
            assert_eq!(
                std::fs::metadata(&extension).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        let process_lease = Arc::clone(&bridge);
        drop(bridge);
        assert!(extension.is_file());
        drop(process_lease);
        assert!(!extension.exists());
        assert!(!directory.exists());
    }
}
