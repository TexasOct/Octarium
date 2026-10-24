use crate::editor::FilesPanelCopy;
use crate::surface::FilesLanguageCopy;
use minipi_domain::settings::locale::SupportedLocale;

#[test]
fn localized_copy_tracks_the_resolved_language() {
    let language = FilesLanguageCopy::localized(SupportedLocale::ZhCn);
    assert_eq!(language.label, "文件语言");
    assert_eq!(language.automatic, "自动识别");
    assert_eq!(language.plain, "纯文本");
    let panel = FilesPanelCopy::localized(SupportedLocale::ZhCn);
    assert_eq!(panel.save, "保存文件");
    assert_eq!(
        (panel.status)(&crate::client::EditorStatus::Loading),
        "正在加载"
    );
    let english = FilesPanelCopy::localized(SupportedLocale::EnUs);
    assert_eq!(english.save, "Save file");
}
