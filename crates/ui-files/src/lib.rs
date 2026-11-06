//! Retained Files navigator.
pub mod client;
pub use octarium_ui_text::image::ImageLoader;
pub mod copy;
pub mod editor;
pub mod git;
pub mod host;
mod panel;
pub use panel::FilePanel;
mod navigator;
mod ports;
mod save;
mod surface;
mod wake;
pub use navigator::*;
pub use ports::*;
pub use save::SaveActiveFile;
/// Compatibility entry point. Shared UI installs keys; focused Files views
/// continue to own save eligibility, effects and feedback.
pub fn init_file_editor_keybindings(cx: &mut gpui_kit::App) {
    octarium_component::shortcuts::init(cx);
}
pub use surface::{
    FileSeed, FilesCapture, FilesChange, FilesEvent, FilesEventSink, FilesLanguageCopy,
    FilesResourceIdentity, FilesSeed, FilesSurface,
};
