use crate::SettingsView;
use gpui_kit::component::{Root, WindowExt};
use gpui_kit::test::TestWindowExt;
use gpui_kit::{AppContext, TestAppContext};
use std::{cell::RefCell, rc::Rc};

struct Shell;

#[gpui_kit::test]
async fn fonts_controls_apply_inheritance_and_reset_through_host_theme(cx: &mut TestAppContext) {
    use minipi_domain::settings::fonts::FontTarget;
    use minipi_ui::theme::fonts::{apply, family};
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_reduce_motion(true);
    });
    let slot = Rc::new(RefCell::new(None));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|_| {
            SettingsView::new(|change, window, cx| {
                apply(change.preferences.fonts, cx);
                window.refresh();
            })
        });
        *slot.borrow_mut() = Some(view);
        let shell = cx.new(|_| Shell);
        Root::new(shell, window, cx)
    });
    let view = slot.borrow().as_ref().unwrap().clone();
    let defaults = cx.update(|_, cx| [family(FontTarget::Ui, cx), family(FontTarget::File, cx)]);
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(1000.)));
    view.update_in(cx, |view, window, cx| {
        view.names = Some(vec!["Font A".into(), "Font B".into()]);
        view.open(window, cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-page-0", cx);
        window.render_frame(cx);
        window.click("settings-section-2", cx);
    });
    for (target, choice) in [
        (0, "font-option-0"),
        (3, "font-option-1"),
        (1, "font-option-1"),
        (1, "inherit"),
    ] {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(format!("font-{target}"), cx);
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(choice, cx);
        });
    }
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(family(FontTarget::Ui, cx).as_ref(), "Font A");
        assert_eq!(family(FontTarget::Terminal, cx).as_ref(), "Font A");
        assert_eq!(family(FontTarget::File, cx).as_ref(), "Font B");
        for target in 0..4 {
            let sample = window.find(format!("font-sample-{target}"));
            assert!(sample.visible());
            assert!(sample.bounds().size.width > gpui_kit::px(0.));
        }
        window.click("settings-reset", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(
            [family(FontTarget::Ui, cx), family(FontTarget::File, cx)],
            defaults
        );
        assert_eq!(view.read(cx).preferences().fonts, Default::default());
    });
}

#[gpui_kit::test]
async fn rework_long_external_and_missing_labels_keep_real_chevron_reserve(
    cx: &mut TestAppContext,
) {
    use gpui_kit::test::TestAppContextExt as _;
    use gpui_kit::{VisualContext as _, px, size};
    use minipi_syntax::registry::ResourceRegistry;
    use minipi_ui::syntax::SyntaxResources;
    use std::time::Duration;
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_reduce_motion(true);
    });
    let directory = tempfile::tempdir().unwrap();
    let missing = format!("missing:opaque-{}", "unbreakable-ID-".repeat(40));
    let registry = ResourceRegistry::bundled().unwrap();
    let slot = Rc::new(RefCell::new(None));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let resources = cx.new(|cx| {
            SyntaxResources::new(registry, directory.path().join("installed"), window, cx)
        });
        let view = cx.new(|_| SettingsView::new(|_, _, _| {}));
        view.update(cx, |view, cx| {
            let mut preferences = crate::SettingsPreferences::default();
            preferences.syntax.light = Some(missing.clone());
            view.adopt_preferences(preferences, cx);
            view.set_resources(resources.clone(), cx);
        });
        *slot.borrow_mut() = Some((view, resources));
        let shell = cx.new(|_| Shell);
        Root::new(shell, window, cx)
    });
    let (view, resources) = slot.borrow().as_ref().unwrap().clone();
    let handle = cx.window_handle();
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        !resources.read(cx).loading()
    })
    .await;
    cx.simulate_resize(size(px(1200.), px(1000.)));
    view.update_in(cx, |view, window, cx| view.open(window, cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-page-0", cx);
        window.render_frame(cx);
        window.click("settings-section-1", cx);
    });
    for width in [1200., 760., 390., 320.] {
        cx.simulate_resize(size(px(width), px(1000.)));
        geometry(cx, "syntax-false", &missing);
    }
    cx.simulate_resize(size(px(1200.), px(1000.)));
    let long_name = format!("External {}", "very-long-theme-name-".repeat(40));
    let theme = directory.path().join("Long.tmTheme");
    std::fs::write(
        &theme,
        include_str!("../../syntax/resources/syntax/themes/InspiredGitHub.tmTheme").replace(
            "<string>GitHub</string>",
            &format!("<string>{long_name}</string>"),
        ),
    )
    .unwrap();
    cx.update(|window, cx| window.render_frame(cx));
    // The rail layout leaves the syntax panel below the first screen at a
    // desktop width, so the real button is wheel-scrolled into reach first.
    reveal(cx, "syntax-import");
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("syntax-import", cx);
    });
    assert!(cx.cx.did_prompt_for_paths());
    cx.cx.simulate_path_prompt_response(|_| Some(vec![theme]));
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        resources
            .read(cx)
            .registry()
            .themes()
            .iter()
            .any(|theme| theme.id == "user:Long.tmTheme")
    })
    .await;
    reveal(cx, "syntax-false");
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("syntax-false", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("user:Long.tmTheme", cx);
    });
    for width in [1200., 760., 390., 320.] {
        cx.simulate_resize(size(px(width), px(1000.)));
        geometry(cx, "syntax-false", &long_name);
        cx.update(|window, cx| window.click("settings-page-1", cx));
        geometry(cx, "locale-selector", "English (United States)");
        cx.update(|window, cx| {
            window.click("settings-page-0", cx);
            window.render_frame(cx);
            window.click("settings-section-1", cx);
        });
    }
}

fn geometry(cx: &mut gpui_kit::VisualTestContext, id: &str, expected: &str) {
    reveal(cx, id);
    cx.update(|window, cx| {
        window.render_frame(cx);
        let outer = window.find(id.to_owned());
        assert!(outer.visible());
        assert!(outer.bounds().size.width > gpui_kit::px(0.));
        assert!(outer.bounds().right() <= window.find("settings-content").bounds().right());
        if id.starts_with("syntax-") {
            assert_eq!(outer.label(), Some(expected));
        }
    });
}

struct NoSemanticStyles;
impl gpui_kit::base::input::HighlightStyleResolver for NoSemanticStyles {
    fn style(&self, _: &str) -> Option<gpui_kit::HighlightStyle> {
        None
    }
}

fn preview_styles(
    view: &SettingsView,
    cx: &gpui_kit::App,
) -> Vec<(std::ops::Range<usize>, gpui_kit::HighlightStyle)> {
    let (editor, binding) = view.preview.as_ref().unwrap();
    let highlighter = binding.factory()("source.rust").unwrap();
    highlighter.styles(&(0..editor.read(cx).text().len()), &NoSemanticStyles)
}

#[gpui_kit::test]
async fn pending_import_respects_close_then_real_worker_accepts_retry(cx: &mut TestAppContext) {
    use gpui_kit::VisualContext as _;
    use gpui_kit::test::TestAppContextExt as _;
    use minipi_syntax::registry::ResourceRegistry;
    use minipi_ui::syntax::SyntaxResources;
    use std::time::Duration;
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_reduce_motion(true);
    });
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("Choice.sublime-syntax");
    std::fs::write(&source, "%YAML 1.2\n---\nname: Choice\nfile_extensions: [choice]\nscope: source.choice\ncontexts:\n  main:\n    - match: hello\n      scope: keyword.control.choice\n").unwrap();
    let installed = directory.path().join("installed");
    let registry = ResourceRegistry::bundled().unwrap();
    let slot = Rc::new(RefCell::new(None));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let resources = cx.new(|cx| SyntaxResources::new(registry, installed.clone(), window, cx));
        let view = cx.new(|_| SettingsView::new(|_, _, _| {}));
        view.update(cx, |view, cx| view.set_resources(resources.clone(), cx));
        *slot.borrow_mut() = Some((view, resources));
        let shell = cx.new(|_| Shell);
        Root::new(shell, window, cx)
    });
    let (view, resources) = slot.borrow().as_ref().unwrap().clone();
    let handle = cx.window_handle();
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        !resources.read(cx).loading()
    })
    .await;
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(1000.)));
    view.update_in(cx, |view, window, cx| view.open(window, cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-page-0", cx);
        window.render_frame(cx);
        window.click("settings-section-1", cx);
    });
    cx.update(|window, cx| window.render_frame(cx));
    let retained = view.read_with(cx, |view, cx| {
        let editor = &view.preview.as_ref().unwrap().0;
        (
            editor.entity_id(),
            editor.read(cx).text().to_string(),
            view.preferences().clone(),
        )
    });
    let accepted = resources.read_with(cx, |resources, _| {
        (
            resources.status().syntax_revision,
            resources.status().theme_revision,
            resources.registry().languages(),
            resources.registry().themes(),
        )
    });
    cx.update(|window, cx| window.click("syntax-import", cx));
    assert!(cx.cx.did_prompt_for_paths());
    view.update(cx, |view, cx| view.set_closing(true, cx));
    cx.cx.simulate_path_prompt_response(|options| {
        assert!(options.files && options.multiple && !options.directories);
        Some(vec![source.clone()])
    });
    cx.run_until_parked();
    assert!(!installed.join("Choice.sublime-syntax").exists());
    assert_eq!(
        resources.read_with(cx, |resources, _| (
            resources.status().syntax_revision,
            resources.status().theme_revision,
            resources.registry().languages(),
            resources.registry().themes()
        )),
        accepted
    );
    view.update(cx, |view, cx| view.set_closing(false, cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("syntax-import", cx);
    });
    assert!(cx.cx.did_prompt_for_paths());
    cx.cx
        .simulate_path_prompt_response(|_| Some(vec![source.clone()]));
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        resources
            .read(cx)
            .registry()
            .languages()
            .iter()
            .any(|language| language.id == "source.choice")
    })
    .await;
    assert_eq!(
        std::fs::read(installed.join("Choice.sublime-syntax")).unwrap(),
        std::fs::read(&source).unwrap()
    );
    view.read_with(cx, |view, cx| {
        let editor = &view.preview.as_ref().unwrap().0;
        assert_eq!(
            (
                editor.entity_id(),
                editor.read(cx).text().to_string(),
                view.preferences().clone()
            ),
            retained
        );
    });
    // Independently fail the installed grammar and theme, using actual reload
    // workers. Neither rejected candidate may replace the accepted inventories.
    let theme = installed.join("Custom.tmTheme");
    let palette = include_str!("../../syntax/resources/syntax/themes/InspiredGitHub.tmTheme");
    let palette = palette.replace("#323232", "#112233");
    std::fs::write(&theme, &palette).unwrap();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("syntax-reload", cx);
    });
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        !resources.read(cx).loading()
            && resources
                .read(cx)
                .registry()
                .themes()
                .iter()
                .any(|theme| theme.id == "user:Custom.tmTheme")
    })
    .await;
    for (path, invalid, kind) in [
        (
            installed.join("Choice.sublime-syntax"),
            "invalid grammar",
            minipi_syntax::registry::ResourceKind::Syntax,
        ),
        (
            theme.clone(),
            "<plist><dict>broken",
            minipi_syntax::registry::ResourceKind::Theme,
        ),
    ] {
        let good = std::fs::read(&path).unwrap();
        let accepted = resources.read_with(cx, |resources, _| {
            (
                resources.status().syntax_revision,
                resources.status().theme_revision,
                resources.registry().languages(),
                resources.registry().themes(),
            )
        });
        std::fs::write(&path, invalid).unwrap();
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click("syntax-reload", cx);
        });
        cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
            !resources.read(cx).loading()
                && resources
                    .read(cx)
                    .status()
                    .diagnostics
                    .iter()
                    .any(|diagnostic| diagnostic.kind == kind)
        })
        .await;
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("syntax-resource-diagnostics").is_some());
        });
        assert_eq!(
            resources.read_with(cx, |resources, _| (
                resources.status().syntax_revision,
                resources.status().theme_revision,
                resources.registry().languages(),
                resources.registry().themes()
            )),
            accepted
        );
        view.read_with(cx, |view, cx| {
            let editor = &view.preview.as_ref().unwrap().0;
            assert_eq!(
                (
                    editor.entity_id(),
                    editor.read(cx).text().to_string(),
                    view.preferences().clone()
                ),
                retained
            );
        });
        std::fs::write(&path, good).unwrap();
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click("syntax-reload", cx);
        });
        cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
            !resources.read(cx).loading() && resources.read(cx).status().diagnostics.is_empty()
        })
        .await;
        resources.read_with(cx, |resources, _| {
            let status = resources.status();
            match kind {
                minipi_syntax::registry::ResourceKind::Syntax => {
                    assert!(status.syntax_revision > accepted.0)
                }
                minipi_syntax::registry::ResourceKind::Theme => {
                    assert!(status.theme_revision > accepted.1)
                }
                _ => unreachable!(),
            }
        });
    }
    cx.wait_for(handle, Duration::from_secs(10), |window, cx| {
        window.render_frame(cx);
        view.read(cx).preview.as_ref().is_some_and(|_| {
            preview_styles(view.read(cx), cx)
                .iter()
                .any(|(_, style)| style.color.is_some())
        })
    })
    .await;
    let default_styles = view.read_with(cx, preview_styles);
    // Exercise the mounted readonly editor's real keyboard selection before
    // changing palettes. Settings owns this preview, not a Files buffer.
    use gpui_kit::Focusable as _;
    let preview = view.read_with(cx, |view, _| view.preview.as_ref().unwrap().0.clone());
    cx.update(|window, cx| preview.read(cx).focus_handle(cx).focus(window, cx));
    cx.simulate_keystrokes("cmd-a");
    let selection = preview.read_with(cx, |editor, _| {
        let selection = editor.selected_range();
        assert_eq!(selection, 0..editor.text().len());
        (selection, editor.cursor())
    });
    reveal(cx, "syntax-false");
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("syntax-false", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("user:Custom.tmTheme", cx);
    });
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.preferences().syntax.light.as_deref(),
            Some("user:Custom.tmTheme")
        )
    });
    cx.update(|window, cx| window.render_frame(cx));
    let custom_styles = view.read_with(cx, preview_styles);
    assert_ne!(
        custom_styles, default_styles,
        "real selected palette must be distinctive"
    );
    std::fs::remove_file(&theme).unwrap();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("syntax-reload", cx);
    });
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        !resources.read(cx).loading()
            && !resources
                .read(cx)
                .registry()
                .themes()
                .iter()
                .any(|theme| theme.id == "user:Custom.tmTheme")
    })
    .await;
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("syntax-missing-theme-0").is_some());
    });
    assert_eq!(
        view.read_with(cx, preview_styles),
        default_styles,
        "missing selected theme must use actual default highlighter palette"
    );
    view.read_with(cx, |view, cx| {
        let editor = &view.preview.as_ref().unwrap().0;
        assert_eq!(
            (editor.entity_id(), editor.read(cx).text().to_string()),
            (retained.0, retained.1.clone())
        );
        assert_eq!(
            view.preferences().syntax.light.as_deref(),
            Some("user:Custom.tmTheme")
        );
    });
    std::fs::write(&theme, &palette).unwrap();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("syntax-reload", cx);
    });
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        !resources.read(cx).loading()
            && resources
                .read(cx)
                .registry()
                .themes()
                .iter()
                .any(|theme| theme.id == "user:Custom.tmTheme")
    })
    .await;
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("syntax-missing-theme-0").is_none());
    });
    assert_eq!(
        view.read_with(cx, preview_styles),
        custom_styles,
        "restoration must restore actual selected styles"
    );
    assert_eq!(
        preview.read_with(cx, |editor, _| (editor.selected_range(), editor.cursor())),
        selection,
        "real preview selection/cursor survive selected, missing and restored palette refreshes"
    );
    reveal(cx, "syntax-false");
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("syntax-false", cx);
    });
    cx.update(|window, cx| window.input("zz-no-theme", cx));
    let selector = view.read_with(cx, |view, _| {
        view.syntax_selectors[0].state.as_ref().unwrap().entity_id()
    });
    let revision = resources.read_with(cx, |resources, _| resources.status().syntax_revision);
    std::fs::write(
        installed.join("Choice.sublime-syntax"),
        std::fs::read_to_string(&source)
            .unwrap()
            .replace("keyword.control.choice", "string.quoted.choice"),
    )
    .unwrap();
    cx.wait_for(handle, Duration::from_secs(10), |window, cx| {
        window.render_frame(cx);
        resources.read(cx).status().syntax_revision > revision
    })
    .await;
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(view.read(cx).syntax_selectors[0].is_open(cx));
        assert_eq!(
            view.read(cx).syntax_selectors[0]
                .state
                .as_ref()
                .unwrap()
                .entity_id(),
            selector
        );
        assert!(
            window.try_find("user:Custom.tmTheme").is_none(),
            "active search must survive accepted resource refresh"
        );
    });
    cx.simulate_keystrokes("cmd-a");
    cx.update(|window, cx| window.input("base16", cx));
    cx.simulate_keystrokes("down enter");
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.preferences().syntax.light.as_deref(),
            Some("builtin:base16-ocean.dark"),
            "continued keyboard search must retain focus and commit actual filtered choice"
        )
    });
}

#[gpui_kit::test]
async fn closing_refuses_real_choice_and_cancel_restores_admission(cx: &mut TestAppContext) {
    use minipi_domain::settings::appearance::AppearancePreference;
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_reduce_motion(true);
    });
    let changes = Rc::new(RefCell::new(Vec::new()));
    let slot = Rc::new(RefCell::new(None));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let changes = changes.clone();
        let view =
            cx.new(|_| SettingsView::new(move |change, _, _| changes.borrow_mut().push(change)));
        *slot.borrow_mut() = Some(view);
        let shell = cx.new(|_| Shell);
        Root::new(shell, window, cx)
    });
    let view = slot.borrow().as_ref().unwrap().clone();
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(1000.)));
    let identity = view.entity_id();
    view.update_in(cx, |view, window, cx| view.open(window, cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("appearance-mode-dark", cx);
    });
    assert_eq!(changes.borrow().len(), 1);
    view.update(cx, |view, cx| view.set_closing(true, cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("appearance-mode-light", cx);
    });
    assert_eq!(
        changes.borrow().len(),
        1,
        "closing must issue no preference sink call"
    );
    view.update(cx, |view, cx| {
        view.adopt_preferences(Default::default(), cx)
    });
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.preferences().appearance,
            AppearancePreference::Dark,
            "rejected choice must not replace early pending Dark during hydration"
        )
    });
    view.update(cx, |view, cx| view.set_closing(false, cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("appearance-mode-light", cx);
    });
    assert_eq!(changes.borrow().len(), 2);
    assert_eq!(
        changes.borrow()[1].preferences.appearance,
        AppearancePreference::Light
    );
    assert_eq!(view.entity_id(), identity);
}
impl gpui_kit::Render for Shell {
    fn render(
        &mut self,
        _: &mut gpui_kit::Window,
        _: &mut gpui_kit::Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        gpui_kit::div()
    }
}

// Successor of dialog/rework_tests.rs::reveal and ::geometry. The original
// fixed chrome and 8px reachable-content assertions remain exact.
fn reveal(cx: &mut gpui_kit::VisualTestContext, id: &str) -> usize {
    use gpui_kit::{point, px};
    let chrome = cx.update(|window, cx| {
        window.render_frame(cx);
        (
            window.find("settings-categories").bounds(),
            window.find("settings-footer").bounds(),
        )
    });
    for step in 0..192 {
        let (target, content, visible) = cx.update(|window, cx| {
            window.render_frame(cx);
            assert_eq!(
                (
                    window.find("settings-categories").bounds(),
                    window.find("settings-footer").bounds()
                ),
                chrome,
                "wheel scroll must keep categories/footer fixed"
            );
            let target = window.find(id.to_owned());
            (
                target.bounds(),
                window.find("settings-content").bounds(),
                target.visible(),
            )
        });
        if visible
            && target.top() >= content.top() + px(8.)
            && target.bottom() <= content.bottom() - px(8.)
        {
            return step;
        }
        cx.simulate_event(gpui_kit::ScrollWheelEvent {
            position: point(content.right() - px(8.), content.center().y),
            delta: gpui_kit::ScrollDelta::Pixels(point(
                px(0.),
                // Small steps reach a 40 px control even when both navigation
                // levels leave only a few rows in a 320 px-tall dialog.
                if target.top() < content.top() + px(8.) {
                    px(4.)
                } else {
                    px(-4.)
                },
            )),
            ..Default::default()
        });
    }
    let bounds = cx.update(|window, _| {
        (
            window.find(id.to_owned()).bounds(),
            window.find("settings-content").bounds(),
        )
    });
    panic!("{id} did not become reachable through real wheel input: {bounds:?}");
}

#[gpui_kit::test]
async fn rework_fixed_footer_wheel_reveals_retained_font_controls(cx: &mut TestAppContext) {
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
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-page-0", cx);
        window.render_frame(cx);
        window.click("settings-section-2", cx);
    });
    let mut wheels = 0;
    for width in [1200., 760., 390., 320.] {
        cx.simulate_resize(size(px(width), px(320.)));
        wheels += reveal(cx, "font-3");
        cx.update(|window, cx| {
            window.render_frame(cx);
            let outer = window.find("font-3");
            assert!(outer.visible());
            assert!(outer.bounds().size.width > px(0.));
            assert!(outer.bounds().right() <= window.find("settings-content").bounds().right());
        });
    }
    assert!(
        wheels > 0,
        "actual wheel input must reveal the final font control"
    );
}

#[gpui_kit::test]
async fn owned_dialog_opens_and_closes_without_replacing_entity(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_reduce_motion(true);
    });
    let slot = Rc::new(RefCell::new(None));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|_| SettingsView::new(|_, _, _| {}));
        *slot.borrow_mut() = Some(view.clone());
        let shell = cx.new(|_| Shell);
        Root::new(shell, window, cx)
    });
    let view = slot.borrow().as_ref().unwrap().clone();
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(1000.)));
    let identity = view.entity_id();
    view.update_in(cx, |view, window, cx| view.open(window, cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.has_active_dialog(cx));
        window.click("appearance-mode-dark", cx);
    });
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.preferences().appearance,
            minipi_domain::settings::appearance::AppearancePreference::Dark,
            "the real Dark control must apply before any later navigation/reset"
        );
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-page-1", cx);
    });
    view.read_with(cx, |view, _| {
        assert!(
            view.page == super::SettingsPage::Language,
            "pointer must select Language"
        )
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("locale-selector", cx);
    });
    let menu = view.read_with(cx, |view, _| {
        view.locale_selector.state.as_ref().unwrap().clone()
    });
    view.update(cx, |view, cx| {
        let preferences = view.preferences().clone();
        view.adopt_preferences(preferences, cx);
        view.set_locale(minipi_domain::settings::locale::SupportedLocale::ZhCn, cx);
    });
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.locale_selector.state.as_ref().unwrap().entity_id(),
            menu.entity_id(),
            "open locale entity survives hydration and translated labels"
        )
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("locale-2", cx);
    });
    view.read_with(cx, |view, _| {
        assert_eq!(view.preferences().locale_override.as_deref(), Some("zh-CN"));
        assert_eq!(
            view.preferences().appearance,
            minipi_domain::settings::appearance::AppearancePreference::Dark
        );
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-reset", cx);
    });
    view.read_with(cx, |view, _| {
        assert_eq!(view.preferences().locale_override, None);
        assert_eq!(
            view.preferences().appearance,
            minipi_domain::settings::appearance::AppearancePreference::Dark,
            "page reset must preserve unrelated appearance"
        );
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-page-0", cx);
        window.render_frame(cx);
        window.click("settings-section-2", cx);
    });
    view.update(cx, |view, _| {
        view.names = Some(vec!["Font A".into(), "Font B".into()])
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("font-0", cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("font-option-1", cx);
    });
    view.read_with(cx, |view, _| {
        assert_eq!(view.preferences().fonts.unified.as_deref(), Some("Font B"))
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-reset", cx);
    });
    view.read_with(cx, |view, _| {
        assert_eq!(view.preferences().fonts, Default::default())
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.close_dialog(cx);
        window.render_frame(cx);
    });
    assert_eq!(view.entity_id(), identity);
}

/// The dialog paints the shell's Material chrome: a fixed category rail beside
/// the page and a footer whose primary action closes the row. These are the
/// proportions the design previews fix, so the port must not re-derive them.
#[gpui_kit::test]
async fn painted_shell_keeps_material_rail_and_footer_alignment(cx: &mut TestAppContext) {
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
    cx.update(|window, cx| {
        window.render_frame(cx);
        let rail = window.find("settings-categories").bounds();
        let content = window.find("settings-content").bounds();
        assert_eq!(
            rail.size.width,
            px(210.),
            "categories are a fixed rail, not a wrapping row of chips"
        );
        assert!(
            rail.right() <= content.left() + px(1.),
            "the rail sits beside the page rather than above it"
        );
        let mut previous_bottom = None;
        for index in 0..2 {
            let tab = window.find(format!("settings-page-{index}")).bounds();
            assert_eq!(
                tab.size.height,
                px(44.),
                "category controls keep the compact control height"
            );
            if let Some(bottom) = previous_bottom {
                assert!(
                    tab.top() >= bottom - px(1.),
                    "categories stack down the rail"
                );
            }
            previous_bottom = Some(tab.bottom());
        }
        let footer = window.find("settings-footer").bounds();
        let reset = window.find("settings-reset").bounds();
        let done = window.find("settings-done").bounds();
        assert!(
            reset.left() - footer.left() <= px(1.),
            "the scoped reset starts the footer row"
        );
        assert!(
            footer.right() - done.right() <= px(1.),
            "the primary action ends the footer row"
        );
    });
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

/// The design's syntax page stacks its sections in one order and reports an
/// unavailable stored theme at the field that holds it. The caption is real
/// registry data: the resolved display mode and the palette it resolves to.
#[gpui_kit::test]
async fn painted_syntax_page_names_the_effective_palette_and_places_each_section(
    cx: &mut TestAppContext,
) {
    use gpui_kit::test::TestAppContextExt as _;
    use gpui_kit::{VisualContext as _, px, size};
    use minipi_syntax::registry::ResourceRegistry;
    use minipi_ui::syntax::SyntaxResources;
    use std::time::Duration;
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_reduce_motion(true);
    });
    let directory = tempfile::tempdir().unwrap();
    let registry = ResourceRegistry::bundled().unwrap();
    let missing = "missing:unavailable-theme";
    let slot = Rc::new(RefCell::new(None));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let resources = cx.new(|cx| {
            SyntaxResources::new(registry, directory.path().join("installed"), window, cx)
        });
        let view = cx.new(|_| SettingsView::new(|_, _, _| {}));
        view.update(cx, |view, cx| {
            let mut preferences = crate::SettingsPreferences::default();
            preferences.syntax.light = Some(missing.to_string());
            view.adopt_preferences(preferences, cx);
            view.set_resources(resources.clone(), cx);
        });
        *slot.borrow_mut() = Some((view, resources));
        let shell = cx.new(|_| Shell);
        Root::new(shell, window, cx)
    });
    let (view, resources) = slot.borrow().as_ref().unwrap().clone();
    let handle = cx.window_handle();
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        !resources.read(cx).loading()
    })
    .await;
    let revisions = resources.read_with(cx, |resources, _| {
        let status = resources.status();
        (status.syntax_revision, status.theme_revision)
    });
    cx.simulate_resize(size(px(1200.), px(1000.)));
    view.update_in(cx, |view, window, cx| view.open(window, cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-page-0", cx);
        window.render_frame(cx);
        window.click("settings-section-1", cx);
        window.render_frame(cx);
        let title = window.find("settings-syntax-title");
        assert_eq!(title.role(), Some(gpui_kit::Role::Heading));
        assert_eq!(title.label(), Some("Code highlighting"));
        let title = title.bounds();
        let fields = window.find("syntax-theme-fields").bounds();
        let preview = window.find("settings-syntax-preview").bounds();
        let caption = window.find("settings-syntax-preview-caption").bounds();
        let code = window.find("settings-syntax-preview-code").bounds();
        let panel = window.find("syntax-settings-panel").bounds();
        assert!(
            title.bottom() <= fields.top(),
            "the page heading sits above the two theme fields"
        );
        assert!(
            fields.bottom() <= preview.top(),
            "the sample follows the two theme fields"
        );
        assert!(
            caption.bottom() <= code.top() && code.bottom() <= preview.bottom(),
            "the sample caption is its header, above the highlighted code"
        );
        assert!(
            preview.bottom() < panel.top(),
            "the resource inventory follows the sample"
        );
        assert_eq!(
            window.find("settings-syntax-preview-theme").label(),
            Some("Light · GitHub"),
            "the caption names the palette the light appearance resolves to"
        );
        let field = window.find("syntax-field-0").bounds();
        let note = window.find("syntax-missing-theme-0").bounds();
        assert!(
            note.top() >= field.top() + px(60.) && note.bottom() <= field.bottom() + px(0.5),
            "an unavailable theme is reported inside the field that selected it"
        );
        assert!(
            note.bottom() <= preview.top(),
            "the unavailable-theme note stays with its field instead of the resource block"
        );
        let import = window.find("syntax-import").bounds();
        let formats = window.find("syntax-resource-formats").bounds();
        let installed = window.find("syntax-resource-directory").bounds();
        let status = window.find("syntax-resource-status").bounds();
        assert!(
            import.bottom() <= formats.top()
                && formats.bottom() <= installed.top()
                && installed.bottom() <= status.top(),
            "resources read actions, formats, directory, then the accepted inventory"
        );
        assert_eq!(
            window.find("syntax-resource-status").label(),
            Some(
                format!(
                    "Last accepted rules / themes: {} / {}",
                    revisions.0, revisions.1
                )
                .as_str()
            )
        );
        assert!(
            window.find("syntax-resource-directory").label().is_some(),
            "the installed directory keeps its full path as announced copy"
        );
    });
    cx.update(|window, cx| {
        window.click("settings-page-0", cx);
        window.render_frame(cx);
        window.click("appearance-mode-dark", cx);
        window.render_frame(cx);
        window.click("settings-page-0", cx);
        window.render_frame(cx);
        window.click("settings-section-1", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("settings-syntax-preview-theme").label(),
            Some("Dark · Base16 Ocean Dark"),
            "the caption follows the resolved display mode"
        );
    });
}
