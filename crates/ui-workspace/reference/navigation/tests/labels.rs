//! Quiet navigator hierarchy, spacing and localized copy.
use crate::navigation::NavigationLabels;

#[test]
fn localized_navigation_labels_follow_the_resolved_language() {
    use octarium_domain::settings::locale::SupportedLocale;
    let zh = NavigationLabels::localized(SupportedLocale::ZhCn);
    assert_eq!(zh.projects, "工作空间");
    assert_eq!(zh.search, "搜索会话");
    assert_eq!(zh.add_project, "添加项目");
    let en = NavigationLabels::localized(SupportedLocale::EnUs);
    assert_eq!(en.projects, "Workspaces");
    assert_eq!(en.search, "Search sessions");
}

#[gpui_kit::test]
fn quiet_navigation_shares_edges_and_preserves_hierarchy_at_zoom(
    cx: &mut gpui_kit::TestAppContext,
) {
    use gpui_kit::{
        AppContext as _,
        component::{Root, Theme},
        px, size,
        test::TestWindowExt as _,
    };
    use octarium_domain::workspace::{ProjectId, WorkspaceId};
    use octarium_ui_theme::{self as theme, AppearancePreference, MaterialTokens, ThemePreset};

    use crate::navigation::{Navigator, ProjectRow, WorkspaceRow};
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::register_themes(cx);
    });
    let name = "很长的项目与工作区名称必须保留可访问的完整文本";
    let projects: Vec<_> = (0..5)
        .map(|ix| ProjectRow {
            id: ProjectId::from_persisted_path(std::path::Path::new(&format!("/tmp/spacing-{ix}")))
                .unwrap(),
            display_name: name.into(),
            workspaces: (0..3)
                .map(|n| WorkspaceRow {
                    id: WorkspaceId::parse(format!("spacing-{ix}-{n}")).unwrap(),
                    name: name.into(),
                })
                .collect(),
        })
        .collect();
    let first = projects[0].id.clone();
    let second = projects[1].id.clone();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let nav =
            cx.new(|_| Navigator::new(projects, Some(WorkspaceId::parse("spacing-0-0").unwrap())));
        Root::new(nav, window, cx)
    });
    cx.simulate_resize(size(px(280.), px(600.)));
    for rem in [14., 16., 20.] {
        for appearance in [AppearancePreference::Light, AppearancePreference::Dark] {
            cx.update(|window, cx| {
                theme::apply_theme(ThemePreset::Teal, appearance, window, cx);
                Theme::update(cx, |theme| theme.font_size = px(rem));
                window.render_frame(cx);
                window.render_frame(cx);
                let heading = window.find("navigator-heading").bounds();
                let search_region = window.find("navigator-search-region").bounds();
                let search = window.find("navigator-search").bounds();
                let scroll = window.find("navigator-projects").bounds();
                assert_eq!(heading.bottom(), search_region.top());
                assert_eq!(search_region.bottom(), scroll.top());
                assert_eq!(scroll.bottom(), px(600.));
                let project = window
                    .find(format!("project-row-{}", first.as_str()))
                    .bounds();
                let workspace = window.find("spacing-0-0").bounds();
                assert_eq!(project.size.height, px(rem * 2.5));
                assert_eq!(workspace.size.height, px(rem * 2.5));
                assert_eq!(project.top(), scroll.top());
                // Rows sit flush: each item's own padding is the only
                // separation, with no inter-row or inter-group margins.
                assert_eq!(workspace.top(), project.bottom());
                assert_eq!(
                    window.find("spacing-0-1").bounds().top(),
                    workspace.bottom()
                );
                assert_eq!(project.left(), search.left());
                assert_eq!(workspace.left(), search.left());
                assert_eq!(workspace.right(), search.right());
                let icon = window.find("workspace-icon-spacing-0-0").bounds();
                assert_eq!(icon.size.width, px(rem));
                assert_eq!(icon.left() - workspace.left(), px(rem * 1.25));
                let label = window.find("workspace-label-spacing-0-0");
                assert_eq!(label.label(), Some(name));
                assert_eq!(label.bounds().left() - icon.right(), px(rem * 0.5));
                assert_eq!(icon.center().y, workspace.center().y);
                let next = window
                    .find(format!("project-group-{}", second.as_str()))
                    .bounds();
                assert_eq!(next.top(), window.find("spacing-0-2").bounds().bottom());
                assert!(
                    window
                        .try_find(format!("project-workspace-count-{}", first.as_str()))
                        .is_none()
                );
                let tokens = MaterialTokens::current(cx);
                // Only a workspace paints the persistent accent; its parent
                // has no selected/card fill, even when it owns that workspace.
                assert!(
                    window
                        .painted_quads()
                        .iter()
                        .any(|quad| quad.background.as_solid() == Some(tokens.primary_container))
                );
                window.scroll(
                    "navigator-projects",
                    gpui_kit::ScrollDelta::Pixels(gpui_kit::point(px(0.), px(-200.))),
                    cx,
                );
                assert_eq!(window.find("navigator-heading").bounds(), heading);
                assert_eq!(window.find("navigator-search").bounds(), search);
                assert!(
                    window
                        .find(format!("project-row-{}", first.as_str()))
                        .bounds()
                        .top()
                        < project.top()
                );
                window.scroll(
                    "navigator-projects",
                    gpui_kit::ScrollDelta::Pixels(gpui_kit::point(px(0.), px(1000.))),
                    cx,
                );
            });
        }
    }
}
