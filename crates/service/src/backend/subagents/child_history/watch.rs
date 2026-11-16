//! Bounded native invalidation, independent of the history reader and backend tick rate.
use std::{
    path::Path,
    sync::{Arc, Mutex},
};

use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use octarium_sync::PoisonExt;

#[derive(Default)]
struct Signals {
    dirty: bool,
    failure: Option<String>,
    closed: bool,
}

pub(in crate::backend) struct HistoryWatch {
    native: Option<RecommendedWatcher>,
    signals: Arc<Mutex<Signals>>,
    loading: bool,
}

impl HistoryWatch {
    pub(in crate::backend) fn new(path: &Path) -> Self {
        let mut watch = Self::pending();
        // Register the exact parent rather than the file inode, so atomic replacement,
        // temporary absence and a final commit after a terminal receipt are observed.
        // Canonicalization is for matching native event paths only, never read authority.
        let registered = (|| {
            if matches!(
                RecommendedWatcher::kind(),
                notify::WatcherKind::PollWatcher | notify::WatcherKind::NullWatcher
            ) {
                return Err("native child history monitoring is unsupported".to_owned());
            }
            let parent = path
                .parent()
                .ok_or("child history has no parent directory")?
                .canonicalize()
                .map_err(|error| error.to_string())?;
            let target = parent.join(path.file_name().ok_or("child history has no filename")?);
            let signals = watch.signals.clone();
            let watched_parent = parent.clone();
            let mut native = notify::recommended_watcher(move |event| {
                signal(&signals, &target, &watched_parent, event);
            })
            .map_err(|error| error.to_string())?;
            native
                .watch(&parent, RecursiveMode::NonRecursive)
                .map_err(|error| error.to_string())?;
            Ok(native)
        })();
        match registered {
            Ok(native) => watch.native = Some(native),
            Err(error) => watch.signals.lock_or_recover().failure = Some(diagnostic(&error)),
        }
        watch
    }

    fn pending() -> Self {
        Self {
            native: None,
            signals: Arc::new(Mutex::new(Signals {
                // The first snapshot is scheduled only after registration returns.
                dirty: true,
                ..Default::default()
            })),
            loading: false,
        }
    }

    pub(in crate::backend) fn begin_read(&mut self) -> bool {
        let mut signals = self.signals.lock_or_recover();
        if self.loading || !signals.dirty || signals.closed {
            return false;
        }
        signals.dirty = false;
        self.loading = true;
        let failed = signals.failure.is_some();
        drop(signals);
        if failed {
            // A failing watcher gets one reconciliation and then manual Refresh;
            // it must not become a retry loop or a silently degraded polling source.
            self.native.take();
        }
        true
    }

    pub(in crate::backend) fn finish_read(&mut self) {
        self.loading = false;
        // Do not clear dirty here: a notification may have arrived during the read.
    }

    pub(in crate::backend) fn failure(&self) -> Option<String> {
        self.signals.lock_or_recover().failure.clone()
    }
}

fn diagnostic(error: &str) -> String {
    format!(
        "Child history monitoring unavailable: {}. Use Refresh to retry.",
        error.chars().take(1024).collect::<String>()
    )
}

fn signal(signals: &Mutex<Signals>, target: &Path, parent: &Path, event: notify::Result<Event>) {
    let mut signals = signals.lock_or_recover();
    if signals.closed || signals.failure.is_some() {
        return;
    }
    match event {
        Err(error) => {
            signals.failure = Some(diagnostic(&error.to_string()));
            signals.dirty = true;
        }
        Ok(event) => {
            // Reads themselves generate Access events on some backends. Ignore them
            // to avoid a read -> notification -> read feedback loop.
            if event.kind.is_access() {
                return;
            }
            let parent_removed = event.paths.iter().any(|path| path == parent)
                && (event.kind.is_remove()
                    || matches!(
                        event.kind,
                        notify::EventKind::Modify(notify::event::ModifyKind::Name(_))
                    ));
            if parent_removed {
                signals.failure = Some(diagnostic(
                    "watched parent directory was removed or renamed",
                ));
            }
            if parent_removed
                || event.need_rescan()
                || event.paths.is_empty()
                || event
                    .paths
                    .iter()
                    .any(|path| path == target || path == parent)
            {
                // One bit regardless of burst size, including while a read is in flight.
                signals.dirty = true;
            }
        }
    }
}

impl Drop for HistoryWatch {
    fn drop(&mut self) {
        self.signals.lock_or_recover().closed = true;
        // Native Drop unsubscribes/stops the platform watcher. The callback's closed
        // latch also rejects a racing delivery while the native thread is shutting down.
        self.native.take();
    }
}

#[cfg(test)]
mod tests;
