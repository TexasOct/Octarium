//! Application-owned Files copy and its catalog-backed presentation adapter.

use std::rc::Rc;

use crate::files::FileResourceActionError;
use crate::files::{FileOperationError, WorkspaceError};
use crate::i18n::{
    I18n,
    message::{MessageId, UiValue},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FilesText {
    Language,
    AutomaticLanguage,
    PlainText,
    Draft,
    EmptyFolder,
    Loading,
    FolderNotLoaded,
    LoadingFolder,
    UnsupportedFilename,
    UnsupportedFilenames(usize),
    FilenameNotUtf8,
    SymbolicLink,
    Folder,
    PanelHeading,
    OpenFile,
    AccessDenied,
    FolderNotFound,
    FolderUnreadable(String),
    CannotOpen { path: String, error: WorkspaceError },
    OperationError(FileOperationError),
    ActionError(FileResourceActionError),
    SaveFile,
    CloseFile,
    StatusLoading,
    StatusSaved,
    StatusDirty,
    StatusSaving,
    StatusConflict,
    StatusDeleted,
    StatusUnsupported,
    StatusFailed,
    ClosePrompt,
    ConflictPrompt,
    DeletedPrompt,
    WaitingForWrite,
    Save,
    Discard,
    Cancel,
    Reload,
    Overwrite,
    DiscardAndClose,
    Recreate,
}

pub(crate) type FilesCopy = Rc<dyn Fn(FilesText) -> String>;

pub(in crate::ui) fn translate(i18n: &mut I18n, text: FilesText) -> String {
    use FilesText as F;
    let (id, args): (MessageId, Vec<(&'static str, UiValue)>) = match text {
        F::Language => (MessageId::SyntaxLanguage, vec![]),
        F::AutomaticLanguage => (MessageId::SyntaxAutomatic, vec![]),
        F::PlainText => (MessageId::SyntaxPlainText, vec![]),
        F::Draft => (MessageId::FileDraft, vec![]),
        F::EmptyFolder => (MessageId::FileEmptyFolder, vec![]),
        F::Loading | F::StatusLoading => (MessageId::FileLoading, vec![]),
        F::FolderNotLoaded => (MessageId::FileFolderNotLoaded, vec![]),
        F::LoadingFolder => (MessageId::FileLoadingFolder, vec![]),
        F::UnsupportedFilename => (MessageId::FileUnsupportedFilename, vec![]),
        F::UnsupportedFilenames(count) => (
            MessageId::FileUnsupportedFilenames,
            vec![("count", UiValue::Unsigned(count as u64))],
        ),
        F::FilenameNotUtf8 => (MessageId::FileFilenameNotUtf8, vec![]),
        F::SymbolicLink => (MessageId::FileSymbolicLink, vec![]),
        F::Folder => (MessageId::FileFolder, vec![]),
        F::PanelHeading => (MessageId::FilePanelHeading, vec![]),
        F::OpenFile => (MessageId::FileOpenFile, vec![]),
        F::AccessDenied => (MessageId::FileAccessDenied, vec![]),
        F::FolderNotFound => (MessageId::FileFolderNotFound, vec![]),
        F::FolderUnreadable(reason) => (
            MessageId::FileFolderUnreadable,
            vec![("reason", UiValue::Text(reason))],
        ),
        F::CannotOpen { path, error } => (
            MessageId::FileCannotOpen,
            vec![
                ("path", UiValue::Text(path)),
                ("reason", UiValue::Text(workspace_error(i18n, error))),
            ],
        ),
        F::OperationError(error) => (
            MessageId::FileOperationFailed,
            vec![("reason", UiValue::Text(error.to_string()))],
        ),
        F::ActionError(error) => (
            MessageId::FileActionFailed,
            vec![("reason", UiValue::Text(error.to_string()))],
        ),
        F::SaveFile => (MessageId::FileSave, vec![]),
        F::CloseFile => (MessageId::FileClose, vec![]),
        F::StatusSaved => (MessageId::FileStatusSaved, vec![]),
        F::StatusDirty => (MessageId::FileStatusDirty, vec![]),
        F::StatusSaving => (MessageId::FileStatusSaving, vec![]),
        F::StatusConflict => (MessageId::FileStatusConflict, vec![]),
        F::StatusDeleted => (MessageId::FileStatusDeleted, vec![]),
        F::StatusUnsupported => (MessageId::FileStatusUnsupported, vec![]),
        F::StatusFailed => (MessageId::FileStatusFailed, vec![]),
        F::ClosePrompt => (MessageId::FileClosePrompt, vec![]),
        F::ConflictPrompt => (MessageId::FileConflictPrompt, vec![]),
        F::DeletedPrompt => (MessageId::FileDeletedPrompt, vec![]),
        F::WaitingForWrite => (MessageId::FileWaitingForWrite, vec![]),
        F::Save => (MessageId::FileSaveAction, vec![]),
        F::Discard => (MessageId::FileDiscard, vec![]),
        F::Cancel => (MessageId::FileCancel, vec![]),
        F::Reload => (MessageId::FileReload, vec![]),
        F::Overwrite => (MessageId::FileOverwrite, vec![]),
        F::DiscardAndClose => (MessageId::FileDiscardAndClose, vec![]),
        F::Recreate => (MessageId::FileRecreate, vec![]),
    };
    i18n.tr(id, &args)
}

fn workspace_error(i18n: &mut I18n, error: WorkspaceError) -> String {
    match error {
        WorkspaceError::Denied => i18n.tr(MessageId::FileAccessDenied, &[]),
        WorkspaceError::Missing => i18n.tr(MessageId::FileNotFound, &[]),
        WorkspaceError::Unreadable(detail) => detail,
    }
}

pub(crate) fn english_copy() -> FilesCopy {
    Rc::new(|text| {
        let mut i18n = I18n::new(crate::domain::settings::locale::SupportedLocale::EnUs);
        translate(&mut i18n, text)
    })
}

#[cfg(test)]
mod tests {
    use super::{FilesText, translate, workspace_error};
    use crate::domain::settings::locale::SupportedLocale;
    use crate::files::WorkspaceError;
    use crate::i18n::I18n;

    #[test]
    fn draft_and_workspace_errors_localize_in_both_locales() {
        let mut en = I18n::new(SupportedLocale::EnUs);
        assert_eq!(translate(&mut en, FilesText::Draft), "Draft");
        assert_eq!(
            translate(
                &mut en,
                FilesText::CannotOpen {
                    path: "a.md".into(),
                    error: WorkspaceError::Missing
                }
            ),
            "Cannot open a.md: File not found"
        );
        assert_eq!(
            translate(
                &mut en,
                FilesText::CannotOpen {
                    path: "a.md".into(),
                    error: WorkspaceError::Denied
                }
            ),
            "Cannot open a.md: Access denied"
        );

        let mut zh = I18n::new(SupportedLocale::ZhCn);
        assert_eq!(translate(&mut zh, FilesText::Draft), "草稿");
        assert_eq!(
            translate(
                &mut zh,
                FilesText::CannotOpen {
                    path: "a.md".into(),
                    error: WorkspaceError::Missing
                }
            ),
            "无法打开 a.md：文件不存在"
        );
        assert_eq!(
            translate(
                &mut zh,
                FilesText::CannotOpen {
                    path: "a.md".into(),
                    error: WorkspaceError::Denied
                }
            ),
            "无法打开 a.md：访问被拒绝"
        );
    }

    #[test]
    fn unreadable_workspace_error_preserves_external_detail() {
        let mut i18n = I18n::new(SupportedLocale::ZhCn);
        assert_eq!(
            workspace_error(&mut i18n, WorkspaceError::Unreadable("/raw/detail".into())),
            "/raw/detail"
        );
    }
}
