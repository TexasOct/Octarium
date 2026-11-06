use std::rc::Rc;

use octarium_i18n::{
    I18n,
    message::{MessageId, UiValue},
};
#[derive(Clone, Debug)]
pub enum FilesText {
    PanelHeading,
    EmptyFolder,
    Loading,
    FolderNotLoaded,
    LoadingFolder,
    UnsupportedFilename,
    UnsupportedFilenames(usize),
    FilenameNotUtf8,
    SymbolicLink,
    Folder,
    OpenFile,
    AccessDenied,
    FolderNotFound,
    FolderUnreadable(String),
    MonitoringUnavailable(String),
}
pub type FilesCopy = Rc<dyn Fn(FilesText) -> String>;
pub fn english_copy() -> FilesCopy {
    Rc::new(|text| {
        let mut i18n = I18n::new(octarium_domain::settings::locale::SupportedLocale::EnUs);
        translate(&mut i18n, text)
    })
}
/// Copy bound to one resolved language. Callers replace the retained direction
/// with [`crate::surface::FilesSurface::set_locale`] instead of rebuilding views.
pub fn localized_copy(locale: octarium_domain::settings::locale::SupportedLocale) -> FilesCopy {
    Rc::new(move |text| translate(&mut I18n::new(locale), text))
}
pub fn translate(i18n: &mut I18n, text: FilesText) -> String {
    use FilesText as F;
    let (id, args): (MessageId, Vec<(&'static str, UiValue)>) = match text {
        F::EmptyFolder => (MessageId::FileEmptyFolder, vec![]),
        F::Loading => (MessageId::FileLoading, vec![]),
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
        F::MonitoringUnavailable(reason) => (
            MessageId::FileMonitoringUnavailable,
            vec![("reason", UiValue::Text(reason))],
        ),
        F::FolderUnreadable(reason) => (
            MessageId::FileFolderUnreadable,
            vec![("reason", UiValue::Text(reason))],
        ),
    };
    i18n.tr(id, &args)
}
