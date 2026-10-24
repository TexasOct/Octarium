//! Navigator copy follows the host's resolved language.
use crate::navigation::NavigationLabels;

#[test]
fn localized_navigation_labels_follow_the_resolved_language() {
    use minipi_domain::settings::locale::SupportedLocale;
    let zh = NavigationLabels::localized(SupportedLocale::ZhCn);
    assert_eq!(zh.projects, "项目");
    assert_eq!(zh.add_project, "添加项目");
    assert_eq!(zh.rename, "重命名");
    let en = NavigationLabels::localized(SupportedLocale::EnUs);
    assert_eq!(en.projects, "Projects");
    assert_eq!(en.add_project, "Add project");
}
