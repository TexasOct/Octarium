//! Process ownership for real-daemon migration tests.
//!
//! A failed assertion must not leave a daemon behind. This guard kills and
//! reaps the exact child it spawned on every exit path; successful tests may
//! still stop the child explicitly through `Deref`.
use std::{
    io::Read,
    ops::{Deref, DerefMut},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

/// Keeps only the tail of a daemon's stderr, so a noisy child cannot grow test
/// memory and a blocked pipe cannot deadlock the child.
const STDERR_TAIL_BYTES: usize = 16 * 1024;

pub struct TestDaemon {
    child: Child,
    stderr: Arc<Mutex<Vec<u8>>>,
    reader: Option<JoinHandle<()>>,
}

impl TestDaemon {
    /// Spawn with stdout discarded and stderr drained on a bounded background
    /// reader. The returned guard owns only this child.
    pub fn spawn(mut command: Command) -> Self {
        command.stdout(Stdio::null()).stderr(Stdio::piped());
        let mut child = command.spawn().expect("the daemon process");
        let mut pipe = child.stderr.take().expect("a piped daemon stderr");
        let stderr = Arc::new(Mutex::new(Vec::new()));
        let captured = Arc::clone(&stderr);
        let reader = thread::Builder::new()
            .name("octarium-daemon-test-stderr".to_owned())
            .spawn(move || {
                let mut chunk = [0u8; 4096];
                loop {
                    let read = match pipe.read(&mut chunk) {
                        Ok(0) | Err(_) => break,
                        Ok(read) => read,
                    };
                    let mut captured = captured
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    captured.extend_from_slice(&chunk[..read]);
                    if captured.len() > STDERR_TAIL_BYTES {
                        let excess = captured.len() - STDERR_TAIL_BYTES;
                        captured.drain(..excess);
                    }
                }
            })
            .expect("the daemon stderr reader");
        Self {
            child,
            stderr,
            reader: Some(reader),
        }
    }

    /// Join the reader after the child exited, then return bounded diagnostics.
    pub fn diagnostics(&mut self) -> String {
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
        String::from_utf8_lossy(
            &self
                .stderr
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        )
        .into_owned()
    }
}

impl Deref for TestDaemon {
    type Target = Child;

    fn deref(&self) -> &Self::Target {
        &self.child
    }
}

impl DerefMut for TestDaemon {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.child
    }
}

impl Drop for TestDaemon {
    fn drop(&mut self) {
        if self.child.try_wait().ok().flatten().is_none() {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

/// Independent cleanup for a daemon started through `LocalDaemon`.
///
/// Production `LocalDaemon::drop` intentionally detaches a live daemon so
/// execution survives its starter. Tests still must not leak that process when
/// an assertion unwinds, so this guard owns only the PID the test just spawned
/// and shuts it down unless explicitly disarmed.
#[allow(dead_code)] // Used by lifecycle.rs; the other test crates share this module.
pub struct SpawnedDaemonGuard {
    pid: Option<i32>,
}

#[allow(dead_code)]
impl SpawnedDaemonGuard {
    pub fn new(pid: u32) -> Self {
        Self {
            pid: Some(pid as i32),
        }
    }

    pub fn disarm(&mut self) {
        self.pid = None;
    }

    fn alive(pid: i32) -> bool {
        unsafe { libc::kill(pid, 0) == 0 }
    }

    fn wait_for_exit(pid: i32, grace: Duration) -> bool {
        let deadline = Instant::now() + grace;
        while Self::alive(pid) {
            if Instant::now() >= deadline {
                return false;
            }
            thread::sleep(Duration::from_millis(20));
        }
        true
    }
}

impl Drop for SpawnedDaemonGuard {
    fn drop(&mut self) {
        let Some(pid) = self.pid.take() else {
            return;
        };
        if !Self::alive(pid) {
            return;
        }
        unsafe {
            libc::kill(pid, libc::SIGTERM);
        }
        if Self::wait_for_exit(pid, Duration::from_secs(5)) {
            return;
        }
        unsafe {
            libc::kill(pid, libc::SIGKILL);
        }
        if !Self::wait_for_exit(pid, Duration::from_secs(2)) {
            eprintln!("test daemon {pid} did not exit after cleanup");
        }
    }
}
