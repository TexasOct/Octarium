//! Dock presentation for a workspace file.
use octarium_domain::workspace::WorkspaceFileId;
use octarium_ui_surface::window::tab::Tab;

use super::{Context, DockTab, Mark, Menu, Presentation};

pub(super) struct FileTab<'a>(pub(super) &'a WorkspaceFileId);

impl DockTab for FileTab<'_> {
    fn project(self, cx: &Context<'_>) -> (Presentation, Menu) {
        let file = self.0;
        let label = cx
            .file_label
            .filter(|_| cx.model.active_file.as_ref() == Some(file));
        let tab = octarium_ui_files::view::files::FileTab {
            file,
            label,
            connected: cx.model.connected,
            copy: cx.copy,
            commit_rename: None,
        };
        let name = tab.entry_name();
        (
            Presentation {
                title: tab.title(),
                close_title: tab.close_title(),
                accessibility: tab.accessibility(),
                mark: Mark::File(name),
                dirty: tab.dirty(),
            },
            Menu::File,
        )
    }
}
