//! Retained Files navigator.
pub mod client;
pub mod copy;
pub mod editor;
pub mod host;
mod panel;
pub use panel::FilePanel;
mod navigator;
mod ports;
mod save;
mod surface;
pub use navigator::*;
pub use ports::*;
pub use save::SaveActiveFile;
struct FileKeysInitialized;
impl gpui_kit::Global for FileKeysInitialized {}
/// Call once at application initialization. Handling stays on focused Files views.
pub fn init_file_editor_keybindings(cx: &mut gpui_kit::App) {
    if cx.has_global::<FileKeysInitialized>() {
        return;
    }
    cx.set_global(FileKeysInitialized);
    #[cfg(target_os = "macos")]
    let key = "cmd-s";
    #[cfg(not(target_os = "macos"))]
    let key = "ctrl-s";
    cx.bind_keys([gpui_kit::KeyBinding::new(key, SaveActiveFile, None)]);
}
pub use surface::{
    FileSeed, FilesCapture, FilesChange, FilesEvent, FilesEventSink, FilesLanguageCopy,
    FilesResourceIdentity, FilesSeed, FilesSurface,
};
