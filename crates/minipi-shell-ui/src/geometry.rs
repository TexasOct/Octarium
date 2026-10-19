#[derive(Clone, Copy, Debug)]
pub struct ShellPanelPreferences {
    pub session_width: f32,
    pub workspace_width: f32,
    pub session_visible: bool,
    pub workspace_visible: bool,
}

impl Default for ShellPanelPreferences {
    fn default() -> Self {
        Self {
            session_width: 240.0,
            workspace_width: 320.0,
            session_visible: true,
            workspace_visible: false,
        }
    }
}
