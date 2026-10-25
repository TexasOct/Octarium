//! Syntax resource workers: import/reload admission and the retained preview.
use super::support::{Shell, reveal};
use crate::SettingsView;
use gpui_kit::component::Root;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{AppContext as _, TestAppContext};
use std::{cell::RefCell, rc::Rc};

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

/// A real shared control provides the geometry reference; the test intentionally
/// does not duplicate a height token or Kit's current small-control dimensions.
struct ReferenceAction;

impl gpui_kit::Render for ReferenceAction {
    fn render(
        &mut self,
        _: &mut gpui_kit::Window,
        _: &mut gpui_kit::Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        minipi_component::controls::action("reference-resource-action")
            .icon(gpui_kit::assets::IconName::Import)
            .label("Reference")
    }
}

#[gpui_kit::test]
async fn resource_commands_keep_shared_action_geometry_across_theme_and_zoom(
    cx: &mut TestAppContext,
) {
    use gpui_kit::component::{Theme, ThemeMode};
    use gpui_kit::test::TestAppContextExt as _;
    use gpui_kit::{VisualContext as _, px, size};
    use minipi_domain::settings::locale::SupportedLocale;
    use minipi_i18n::message::MessageId;
    use minipi_ui_syntax::{SyntaxResources, registry::ResourceRegistry};
    use std::time::Duration;

    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_reduce_motion(true);
    });
    let directory = tempfile::tempdir().unwrap();
    let slot = Rc::new(RefCell::new(None));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let resources = cx.new(|cx| {
            SyntaxResources::new(
                ResourceRegistry::bundled().unwrap(),
                directory.path().to_path_buf(),
                window,
                cx,
            )
        });
        let view = cx.new(|_| SettingsView::new(|_, _, _| {}));
        view.update(cx, |view, cx| view.set_resources(resources.clone(), cx));
        *slot.borrow_mut() = Some((view, resources));
        let reference = cx.new(|_| ReferenceAction);
        Root::new(reference, window, cx)
    });
    let (view, resources) = slot.borrow().as_ref().unwrap().clone();
    let handle = cx.window_handle();
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        !resources.read(cx).loading()
    })
    .await;
    cx.simulate_resize(size(px(1200.), px(1000.)));
    view.update_in(cx, |view, window, cx| view.open(window, cx));

    for locale in [SupportedLocale::EnUs, SupportedLocale::ZhCn] {
        view.update(cx, |view, cx| view.set_locale(locale, cx));
        for (mode, font_size, width) in [
            (ThemeMode::Light, 14., 1200.),
            (ThemeMode::Dark, 14., 760.),
            (ThemeMode::Light, 20., 760.),
            (ThemeMode::Dark, 20., 600.),
        ] {
            cx.simulate_resize(size(px(width), px(1000.)));
            cx.update(|window, cx| {
                Theme::change(mode, Some(window), cx);
                Theme::update(cx, |theme| theme.font_size = px(font_size));
                window.render_frame(cx);
                window.click("settings-section-1", cx);
            });
            reveal(cx, "syntax-import");
            cx.update(|window, cx| {
                window.render_frame(cx);
                let reference_height = window
                    .find("reference-resource-action")
                    .bounds()
                    .size
                    .height;
                for (id, key) in [
                    ("syntax-import", MessageId::SettingsSyntaxImport),
                    ("syntax-reload", MessageId::SettingsSyntaxReload),
                ] {
                    let control = window.find(id);
                    let label = view.update(cx, |view, _| view.i18n.tr(key, &[]));
                    assert_eq!(control.role(), Some(gpui_kit::Role::Button));
                    assert_eq!(control.label(), Some(label.as_str()));
                    assert_eq!(
                        control.bounds().size.height,
                        reference_height,
                        "{id} must use the shared action frame at font {font_size}, width {width}"
                    );
                    assert!(
                        control.bounds().right()
                            <= window.find("settings-content").bounds().right()
                    );
                }
            });
        }
    }
}

#[gpui_kit::test]
async fn pending_import_respects_close_then_real_worker_accepts_retry(cx: &mut TestAppContext) {
    use gpui_kit::VisualContext as _;
    use gpui_kit::test::TestAppContextExt as _;
    use minipi_ui_syntax::SyntaxResources;
    use minipi_ui_syntax::registry::ResourceRegistry;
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
    let palette =
        include_str!("../../../../ui-syntax/resources/syntax/themes/InspiredGitHub.tmTheme");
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
            minipi_ui_syntax::registry::ResourceKind::Syntax,
        ),
        (
            theme.clone(),
            "<plist><dict>broken",
            minipi_ui_syntax::registry::ResourceKind::Theme,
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
                minipi_ui_syntax::registry::ResourceKind::Syntax => {
                    assert!(status.syntax_revision > accepted.0)
                }
                minipi_ui_syntax::registry::ResourceKind::Theme => {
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
