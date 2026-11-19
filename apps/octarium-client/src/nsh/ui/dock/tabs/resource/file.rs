//! Dock presentation for a workspace file.
use octarium_domain::workspace::WorkspaceFileId;

use super::{Context, DockTab, Mark, Menu, MessageId, Presentation, UiValue};

pub(super) struct FileTab<'a>(pub(super) &'a WorkspaceFileId);

impl DockTab for FileTab<'_> {
    fn project(self, cx: &Context<'_>) -> (Presentation, Menu) {
        let file = self.0;
        let path = file.as_path();
        let name = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy()
            .into_owned();
        let label = cx
            .file_label
            .filter(|_| cx.model.active_file.as_ref() == Some(file));
        let title = label.map_or_else(|| name.clone(), |label| label.name.clone());
        let dirty = label.is_some_and(|label| label.dirty);
        let qualified = match label {
            Some(label) if !label.directory.is_empty() => format!("{title} · {}", label.directory),
            _ => title.clone(),
        };
        let (message, argument) = if dirty {
            (MessageId::FileTabDirty, "name")
        } else {
            (MessageId::ShellSelectFile, "title")
        };
        let accessibility = cx.copy.with(|i18n| {
            i18n.borrow_mut()
                .tr(message, &[(argument, UiValue::Text(qualified))])
        });
        (
            Presentation {
                close_title: title.clone(),
                title,
                accessibility,
                mark: Mark::File(name),
                dirty,
            },
            Menu::File,
        )
    }
}
