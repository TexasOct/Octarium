//! Shared settings action identity and platform shortcut; hosts own the dialog.
gpui_kit::actions!(settings, [OpenSettings]);

pub fn init(cx: &mut gpui_kit::App) {
    #[cfg(target_os = "macos")]
    let shortcut = "cmd-,";
    #[cfg(not(target_os = "macos"))]
    let shortcut = "ctrl-,";
    cx.bind_keys([gpui_kit::KeyBinding::new(shortcut, OpenSettings, None)]);
}
