use std::{
    ffi::{CStr, OsString},
    path::{Path, PathBuf},
};

use portable_pty::CommandBuilder;

/// Resolve the account database rather than trusting a GUI launch's stale SHELL.
#[derive(Debug, Clone)]
pub struct LoginEnvironment {
    pub shell: PathBuf,
    pub home: PathBuf,
    pub user: OsString,
}

#[cfg(unix)]
fn check_account_result(code: libc::c_int, found: bool) -> anyhow::Result<()> {
    if code != 0 || !found {
        return Err(super::start_failure_reason(
            anyhow::anyhow!("Could not resolve the current login account ({code})"),
            "account_lookup",
            if code == libc::EACCES {
                "denied"
            } else if code != 0 {
                "io"
            } else {
                "missing"
            },
        ));
    }
    Ok(())
}
impl LoginEnvironment {
    #[cfg(unix)]
    pub fn current() -> anyhow::Result<Self> {
        use std::os::unix::ffi::OsStrExt;
        let mut bytes = vec![0u8; 16384];
        loop {
            let mut account: libc::passwd = unsafe { std::mem::zeroed() };
            let mut result = std::ptr::null_mut();
            // Every returned string is copied before the scratch storage is released.
            let code = unsafe {
                libc::getpwuid_r(
                    libc::geteuid(),
                    &mut account,
                    bytes.as_mut_ptr().cast(),
                    bytes.len(),
                    &mut result,
                )
            };
            if code == libc::ERANGE && bytes.len() < 1024 * 1024 {
                bytes.resize(bytes.len() * 2, 0);
                continue;
            }
            check_account_result(code, !result.is_null())?;
            let copy = |ptr: *const libc::c_char| -> OsString {
                if ptr.is_null() {
                    return OsString::new();
                }
                std::ffi::OsStr::from_bytes(unsafe { CStr::from_ptr(ptr) }.to_bytes()).to_owned()
            };
            let shell = copy(account.pw_shell);
            let environment = Self {
                shell: if shell.is_empty() {
                    PathBuf::from("/bin/sh")
                } else {
                    PathBuf::from(shell)
                },
                home: PathBuf::from(copy(account.pw_dir)),
                user: copy(account.pw_name),
            };
            environment.validate()?;
            return Ok(environment);
        }
    }

    #[cfg(not(unix))]
    pub fn current() -> anyhow::Result<Self> {
        Err(super::start_failure_reason(
            anyhow::anyhow!("Login-shell terminals currently require a Unix host"),
            "environment",
            "unsupported",
        ))
    }

    fn validate(&self) -> anyhow::Result<()> {
        if !(self.shell.is_absolute() && self.home.is_absolute() && !self.user.is_empty()) {
            return Err(super::start_failure_reason(
                anyhow::anyhow!("The login account has no valid shell, home or user name"),
                "environment",
                "invalid",
            ));
        }
        Ok(())
    }
    pub fn command(&self, root: &Path) -> CommandBuilder {
        // portable-pty's default-program path prefixes argv[0] with '-', like login(1).
        // A controlling PTY makes the shell interactive and loads its login/rc files.
        // CommandBuilder snapshots the complete parent environment before overrides.
        let mut command = CommandBuilder::new_default_prog();
        command.env("SHELL", &self.shell);
        command.env("HOME", &self.home);
        command.env("USER", &self.user);
        command.env("LOGNAME", &self.user);
        command.env("PWD", root);
        command.env("TERM", "xterm-256color");
        command.env("COLORTERM", "truecolor");
        command.env("TERM_PROGRAM", "Octarium");
        command.env("TERM_PROGRAM_VERSION", env!("CARGO_PKG_VERSION"));
        command.cwd(root);
        command
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn account_and_environment_categories_precede_text_and_keep_display() {
        for (code, found, reason) in [
            (libc::EACCES, false, "denied"),
            (libc::EIO, false, "io"),
            (0, false, "missing"),
        ] {
            let error = check_account_result(code, found).unwrap_err();
            let typed = error
                .downcast_ref::<crate::workspaces::terminal::TerminalStartFailure>()
                .unwrap();
            assert_eq!(typed.stage, "account_lookup");
            assert_eq!(typed.reason, reason);
            assert_eq!(
                error.to_string(),
                format!("Could not resolve the current login account ({code})")
            );
        }
        check_account_result(0, true).unwrap();
        let environment = LoginEnvironment {
            shell: "PRIVATE_RELATIVE".into(),
            home: "/".into(),
            user: "PRIVATE_USER".into(),
        };
        let error = environment.validate().unwrap_err();
        let typed = error
            .downcast_ref::<crate::workspaces::terminal::TerminalStartFailure>()
            .unwrap();
        assert_eq!(typed.stage, "environment");
        assert_eq!(typed.reason, "invalid");
        assert_eq!(
            error.to_string(),
            "The login account has no valid shell, home or user name"
        );
    }
}
