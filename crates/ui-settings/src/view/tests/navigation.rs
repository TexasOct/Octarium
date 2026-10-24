//! Navigation: search filtering, expansion and the category rail geometry.
use super::support::{Shell, fixture};
use crate::{SettingsPage, SettingsView};
use gpui_kit::component::Root;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, TestAppContext, px, size};
use std::{cell::RefCell, rc::Rc};

#[gpui_kit::test]
async fn navigation_search_expansion_and_responsive_content(cx: &mut TestAppContext) {
    let (view, changes, cx) = fixture(cx);
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-section-2", cx);
        window.render_frame(cx);
        assert_eq!(window.find("settings-section-2").selected(), Some(true));
        window.click("settings-toggle-0", cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-section-2").is_none());
        assert!(window.find("settings-fonts-page").visible());
        window.click("settings-page-0", cx);
        window.render_frame(cx);
        assert!(window.find("settings-section-0").visible());
        assert!(window.find("appearance-page").visible());
        window.click("settings-search", cx);
        window.input("Terminal", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find("settings-section-2").visible());
        assert!(window.try_find("settings-section-0").is_none());
        assert!(window.try_find("settings-page-1").is_none());
        // Search filters navigation, without mutating preferences or the active leaf.
        assert!(window.find("appearance-page").visible());
    });
    cx.simulate_keystrokes("cmd-a");
    cx.update(|window, cx| window.input("no-setting-matches-this", cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("settings-search-empty").label(),
            Some("No matching settings")
        );
    });
    view.update(cx, |view, cx| {
        view.set_locale(minipi_domain::settings::locale::SupportedLocale::ZhCn, cx)
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("settings-search-empty").label(),
            Some("没有匹配的设置")
        );
    });
    cx.simulate_keystrokes("cmd-a");
    cx.update(|window, cx| window.input("代码高亮", cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find("settings-section-1").visible());
        assert!(window.try_find("settings-section-2").is_none());
    });
    cx.simulate_keystrokes("cmd-a backspace");
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find("settings-section-0").visible());
        assert!(window.find("settings-section-2").visible());
        assert!(window.find("settings-language-leaf").visible());
        window.click("settings-language-leaf", cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).page, SettingsPage::Language);
        assert_eq!(window.find("settings-language-leaf").selected(), Some(true));
        assert_eq!(window.find("settings-category-title").label(), Some("语言"));
        window.click("settings-toggle-1", cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-language-leaf").is_none());
        assert_eq!(view.read(cx).page, SettingsPage::Language);
        window.click("settings-page-1", cx);
        window.render_frame(cx);
        assert!(window.find("settings-language-leaf").visible());
    });
    for width in [1200., 600., 599., 390., 320.] {
        cx.simulate_resize(size(px(width), px(1000.)));
        cx.update(|window, cx| {
            window.render_frame(cx);
            let nav = window.find("settings-categories").bounds();
            let content = window.find("settings-content").bounds();
            if width >= 600. {
                assert_eq!(nav.size.width, px(210.));
                assert!(nav.right() <= content.left());
            } else {
                assert!(nav.bottom() <= content.top());
                assert!(content.size.height > px(100.));
            }
        });
    }
    assert!(changes.borrow().is_empty());
}

/// The design's `.settings-tab` starts its icon at the item's 12 px padding and
/// puts the label 12 px after the 18 px icon. Kit's own button content row is
/// centered, so the painted rail must be checked at every viewport: a centered
/// row would move each label by a different, content-dependent amount.
#[gpui_kit::test]
async fn painted_category_menu_starts_every_icon_and_label_at_the_left_edge(
    cx: &mut TestAppContext,
) {
    use gpui_kit::{px, size};
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_reduce_motion(true);
    });
    let slot = Rc::new(RefCell::new(None));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|_| SettingsView::new(|_, _, _| {}));
        *slot.borrow_mut() = Some(view);
        let shell = cx.new(|_| Shell);
        Root::new(shell, window, cx)
    });
    let view = slot.borrow().as_ref().unwrap().clone();
    cx.simulate_resize(size(px(1200.), px(1000.)));
    view.update_in(cx, |view, window, cx| view.open(window, cx));
    // 1200/760 keep the vertical rail; 390/320 switch to the horizontal row.
    for width in [1200., 760., 390., 320.] {
        cx.simulate_resize(size(px(width), px(1000.)));
        cx.update(|window, cx| {
            window.render_frame(cx);
            // The announced names are the catalog's English copy for each tab.
            for (index, name) in [
                (0, "Appearance"),
                (1, "Language"),
            ] {
                // Replacing Kit's own content row keeps the tab's announced
                // name and role: the row is presentation, not the control.
                let snapshot = window.find(format!("settings-page-{index}"));
                assert_eq!(snapshot.role(), Some(gpui_kit::Role::Tab));
                assert_eq!(snapshot.label(), Some(name));
                let tab = snapshot.bounds();
                let content = window
                    .find(format!("settings-page-{index}-content"))
                    .bounds();
                let label = window.find(format!("settings-page-{index}-label")).bounds();
                assert_eq!(
                    content.left() - tab.left(),
                    px(12.),
                    "at {width} px the category content row starts at the item padding"
                );
                assert_eq!(
                    content.size.width,
                    tab.size.width - px(24.),
                    "at {width} px the content row fills the item instead of hugging its text"
                );
                assert_eq!(
                    label.left() - tab.left(),
                    px(42.),
                    "at {width} px the label follows the 18 px icon and 12 px gap from the left edge"
                );
                assert!(
                    label.right() <= tab.right() - px(11.),
                    "at {width} px the label stays inside the item's right padding"
                );
            }
        });
    }
}
