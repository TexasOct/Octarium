//! Navigator copy follows the host's resolved language.
use crate::navigation::NavigationLabels;

#[test]
fn localized_navigation_labels_follow_the_resolved_language() {
    use minipi_domain::settings::locale::SupportedLocale;
    let zh = NavigationLabels::localized(SupportedLocale::ZhCn);
    assert_eq!(zh.projects, "工作空间");
    assert_eq!(zh.add_project, "添加项目");
    assert_eq!(zh.rename, "重命名");
    let en = NavigationLabels::localized(SupportedLocale::EnUs);
    assert_eq!(en.projects, "Workspaces");
    assert_eq!(en.add_project, "Add project");
}

#[gpui_kit::test]
fn navigation_group_spacing_and_scroll_owner_scale_with_long_names(
    cx: &mut gpui_kit::TestAppContext,
) {
    use gpui_kit::{
        AppContext as _,
        component::{Root, Theme},
        px, size,
        test::TestWindowExt as _,
    };
    use minipi_domain::workspace::{ProjectId, WorkspaceId};

    use crate::navigation::{Navigator, ProjectRow, WorkspaceRow};
    cx.update(|cx| {
        gpui_kit::init(cx);
        minipi_ui_theme::register_themes(cx);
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
    for (rem, appearance) in [
        (16., minipi_ui_theme::AppearancePreference::Light),
        (20., minipi_ui_theme::AppearancePreference::Dark),
    ] {
        cx.update(|window, cx| {
            minipi_ui_theme::apply_theme(
                minipi_ui_theme::ThemePreset::Teal,
                appearance,
                window,
                cx,
            );
            Theme::update(cx, |theme| theme.font_size = px(rem));
            window.render_frame(cx);
            window.render_frame(cx);
            let heading = window.find("navigator-heading").bounds();
            let scroll = window.find("navigator-projects").bounds();
            assert_eq!(heading.bottom(), scroll.top());
            assert_eq!(scroll.bottom(), px(600.));
            let project = window
                .find(format!("project-row-{}", first.as_str()))
                .bounds();
            let workspace = window.find("spacing-0-0").bounds();
            let sibling = window.find("spacing-0-1").bounds();
            let group = window
                .find(format!("project-group-{}", first.as_str()))
                .bounds();
            let next = window
                .find(format!("project-group-{}", second.as_str()))
                .bounds();
            assert_eq!(project.top() - heading.bottom(), px(rem * 0.625));
            assert_eq!(workspace.top() - project.bottom(), px(rem * 0.25));
            assert_eq!(sibling.top(), workspace.bottom());
            assert_eq!(next.top() - group.bottom(), px(rem * 1.125));
            let icon = window.find("workspace-icon-spacing-0-0").bounds();
            let label = window.find("workspace-label-spacing-0-0");
            assert_eq!(label.label(), Some(name));
            assert_eq!(label.bounds().size.height, px(rem * 20. / 16.));
            assert_eq!(label.bounds().left() - icon.right(), px(rem * 0.5));
            assert_eq!(icon.left() - workspace.left(), px(rem * 0.5));
            assert_eq!(project.left(), px(rem * 0.75));
            assert_eq!(project.right(), px(280.) - px(rem * 0.75));
            assert_eq!(workspace.left() - project.left(), px(rem));
            assert_eq!(workspace.right(), project.right());
            let heading_label = window.find("navigator-heading-label").bounds();
            assert_eq!(heading_label.left(), project.left() + px(rem * 0.5));
            assert_eq!(window.find("add-project").bounds().right(), project.right());
            let project_icon = window
                .find(format!("project-icon-{}", first.as_str()))
                .bounds();
            assert_eq!(icon.left() - project_icon.left(), px(rem));
            let actions = window
                .find(format!("project-actions-{}", first.as_str()))
                .bounds();
            assert_eq!(actions.size.width, px(rem * 5.25));
            assert!(
                window
                    .find(format!("project-label-{}", first.as_str()))
                    .bounds()
                    .right()
                    <= actions.left()
            );
            assert_eq!(
                window
                    .find(format!("project-menu-{}", first.as_str()))
                    .bounds()
                    .right(),
                window.find("workspace-menu-spacing-0-0").bounds().right()
            );
            assert_eq!(icon.center().y, workspace.center().y);
            window.scroll(
                "navigator-projects",
                gpui_kit::ScrollDelta::Pixels(gpui_kit::point(px(0.), px(-200.))),
                cx,
            );
            assert_eq!(window.find("navigator-heading").bounds(), heading);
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

#[gpui_kit::test]
fn navigation_heading_has_no_horizontal_chrome_and_parent_fill_is_neutral(
    cx: &mut gpui_kit::TestAppContext,
) {
    use gpui_kit::{AppContext as _, Styled as _};
    use minipi_ui_theme::{self as theme, AppearancePreference, MaterialTokens, ThemePreset};

    use crate::navigation::{Navigator, project_selection_color, workspace_selection_colors};
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::register_themes(cx);
    });
    let mut navigator = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|_| Navigator::new(Vec::new(), None));
        navigator = Some(view.clone());
        gpui_kit::component::Root::new(view, window, cx)
    });
    let navigator = navigator.unwrap();
    for appearance in [AppearancePreference::Light, AppearancePreference::Dark] {
        cx.update(|window, cx| theme::apply_theme(ThemePreset::Teal, appearance, window, cx));
        navigator.update(cx, |view, cx| {
            let tokens = MaterialTokens::current(cx);
            let mut heading = view.render_heading(tokens, cx);
            assert_eq!(heading.style().border_widths, Default::default());
            assert_eq!(
                project_selection_color(&tokens, true),
                tokens.surface_container
            );
            assert_eq!(
                project_selection_color(&tokens, false),
                tokens.surface_container_low
            );
            assert_ne!(
                project_selection_color(&tokens, true),
                workspace_selection_colors(&tokens, true).0
            );
        });
    }
}
