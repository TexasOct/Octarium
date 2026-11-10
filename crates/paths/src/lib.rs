//! One default home for Octarium-owned data, independent of UI and adapters.
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

/// Per-user owned paths. Native agent configuration and credentials are not
/// relocated here. Explicit data/session overrides retain their old meaning.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserPaths {
    root: PathBuf,
    data: PathBuf,
    sessions: PathBuf,
    client: PathBuf,
}

impl UserPaths {
    pub fn discover() -> Self {
        Self::from_environment(|name| std::env::var_os(name))
    }

    /// Capture a supplied environment without mutating process globals.
    pub fn from_environment(get: impl Fn(&str) -> Option<OsString>) -> Self {
        let home = get("HOME")
            .filter(|value| !value.is_empty())
            .or_else(|| get("USERPROFILE").filter(|value| !value.is_empty()))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        let root = home.join(".octarium");
        let data = get("OCTARIUM_UI_DATA_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| root.clone());
        let sessions = get("OCTARIUM_SESSION_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| data.join("sessions"));
        let client = get("OCTARIUM_CLIENT_DATA_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| data.join("client"));
        Self {
            root,
            data,
            sessions,
            client,
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn data(&self) -> &Path {
        &self.data
    }
    pub fn metadata(&self) -> PathBuf {
        self.data.join("ui-metadata.json")
    }
    pub fn sessions(&self) -> &Path {
        &self.sessions
    }
    pub fn client(&self) -> &Path {
        &self.client
    }
    pub fn runtime(&self) -> PathBuf {
        self.data.join("run")
    }
    pub fn logs(&self) -> PathBuf {
        self.root.join("logs")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_share_one_home_not_platform_xdg_or_temporary_roots() {
        let paths = UserPaths::from_environment(|name| match name {
            "HOME" => Some("/users/example".into()),
            "XDG_DATA_HOME" | "XDG_RUNTIME_DIR" | "XDG_STATE_HOME" => Some("/elsewhere".into()),
            _ => None,
        });
        assert_eq!(paths.root(), Path::new("/users/example/.octarium"));
        assert_eq!(
            paths.metadata(),
            Path::new("/users/example/.octarium/ui-metadata.json")
        );
        assert_eq!(
            paths.sessions(),
            Path::new("/users/example/.octarium/sessions")
        );
        assert_eq!(paths.client(), Path::new("/users/example/.octarium/client"));
        assert_eq!(paths.runtime(), Path::new("/users/example/.octarium/run"));
        assert_eq!(paths.logs(), Path::new("/users/example/.octarium/logs"));
    }

    #[test]
    fn explicit_client_root_overrides_data_client() {
        let paths = UserPaths::from_environment(|name| match name {
            "HOME" => Some("/users/example".into()),
            "OCTARIUM_UI_DATA_DIR" => Some("/isolated/data".into()),
            "OCTARIUM_CLIENT_DATA_DIR" => Some("/isolated/client".into()),
            _ => None,
        });
        assert_eq!(paths.data(), Path::new("/isolated/data"));
        assert_eq!(paths.client(), Path::new("/isolated/client"));
    }

    #[test]
    fn empty_home_still_uses_a_nonempty_user_profile() {
        let paths = UserPaths::from_environment(|name| match name {
            "HOME" => Some(OsString::new()),
            "USERPROFILE" => Some("/users/windows".into()),
            _ => None,
        });
        assert_eq!(paths.root(), Path::new("/users/windows/.octarium"));
    }

    #[test]
    fn explicit_data_and_session_roots_remain_authoritative() {
        let paths = UserPaths::from_environment(|name| match name {
            "HOME" => Some("/users/example".into()),
            "OCTARIUM_UI_DATA_DIR" => Some("/isolated/data".into()),
            "OCTARIUM_SESSION_DIR" => Some("/isolated/history".into()),
            _ => None,
        });
        assert_eq!(
            paths.metadata(),
            Path::new("/isolated/data/ui-metadata.json")
        );
        assert_eq!(paths.sessions(), Path::new("/isolated/history"));
        assert_eq!(paths.client(), Path::new("/isolated/data/client"));
        assert_eq!(paths.runtime(), Path::new("/isolated/data/run"));
        let paths = UserPaths::from_environment(|name| match name {
            "USERPROFILE" => Some("/users/windows".into()),
            _ => None,
        });
        assert_eq!(
            paths.sessions(),
            Path::new("/users/windows/.octarium/sessions")
        );
    }
}
