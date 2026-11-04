//! SDK-launched process ownership with an observed wait/reap barrier.
use async_process::Child;

pub(crate) struct Process {
    child: Child,
    reaped: bool,
}

impl Process {
    pub fn new(child: Child) -> Self {
        Self {
            child,
            reaped: false,
        }
    }
    pub fn terminate(&mut self) {
        if self.reaped {
            return;
        }
        #[cfg(unix)]
        if let Some(pid) = rustix::process::Pid::from_raw(self.child.id().cast_signed()) {
            let _ = rustix::process::kill_process_group(pid, rustix::process::Signal::KILL);
        }
        let _ = self.child.kill();
    }

    pub async fn reap(&mut self) -> std::io::Result<std::process::ExitStatus> {
        self.terminate();
        let status = self.child.status().await?;
        self.reaped = true;
        Ok(status)
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        self.terminate();
    }
}
