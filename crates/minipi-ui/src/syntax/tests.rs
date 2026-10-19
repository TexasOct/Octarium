use minipi_syntax::ResourceRegistry;
use std::{path::Path, sync::Arc};
const UNKNOWN: &str = "%YAML 1.2\n---\nname: Fixture Language\nfile_extensions: [fixturelang]\nfirst_line_match: '^#!fixturelang'\nscope: source.fixturelang\ncontexts:\n  main:\n    - match: '\\bhello\\b'\n      scope: keyword.control.fixturelang\n";
#[gpui_kit::test]
async fn resource_service_import_reload_and_automatic_scan_emit_current_registry(
    cx: &mut gpui_kit::TestAppContext,
) {
    use gpui_kit::AppContext;
    use gpui_kit::base::input::EditorState;
    use gpui_kit::test::{TestAppContextExt, TestWindowExt};
    use std::{cell::RefCell, rc::Rc, time::Duration};
    let registry = ResourceRegistry::bundled().unwrap();
    let directory = tempfile::tempdir().unwrap();
    let import_directory = tempfile::tempdir().unwrap();
    let import = import_directory.path().join("Fixture.sublime-syntax");
    std::fs::write(&import, UNKNOWN).unwrap();
    let slot = Rc::new(RefCell::new(None));
    cx.update(gpui_kit::init);
    let (_, cx) = cx.add_window_view(|window, cx| {
        let resources = cx.new(|cx| {
            super::SyntaxResources::new(registry.clone(), directory.path().into(), window, cx)
        });
        *slot.borrow_mut() = Some(resources);
        let editor = cx.new(|cx| EditorState::new(window, cx));
        let host = cx.new(|_| EditorHost { editor });
        gpui_kit::component::Root::new(host, window, cx)
    });
    let resources = slot.borrow().as_ref().unwrap().clone();
    cx.update(|window, cx| window.render_frame(cx));
    let handle = gpui_kit::VisualContext::window_handle(cx);
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        !resources.read(cx).loading()
    })
    .await;
    resources.update_in(cx, |resources, window, cx| {
        resources.import(import, window, cx);
        resources.reload(window, cx);
        resources.reload(window, cx);
    });
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        !resources.read(cx).loading()
            && registry.detect(Path::new("x.fixturelang"), "") == "source.fixturelang"
    })
    .await;
    let before = registry.status();
    std::fs::write(
        directory.path().join("Fixture.sublime-syntax"),
        UNKNOWN.replace("keyword.control", "string.quoted"),
    )
    .unwrap();
    cx.wait_for(handle, Duration::from_secs(10), |_, _| {
        registry.status().syntax_revision > before.syntax_revision
    })
    .await;
    assert_eq!(registry.status().theme_revision, before.theme_revision);
    assert!(registry.status().diagnostics.is_empty());
}

struct EditorHost {
    editor: gpui_kit::Entity<gpui_kit::base::input::EditorState>,
}

impl gpui_kit::Render for EditorHost {
    fn render(
        &mut self,
        _: &mut gpui_kit::Window,
        _: &mut gpui_kit::Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        use gpui_kit::{ParentElement, Styled};
        gpui_kit::div()
            .size_full()
            .child(gpui_kit::component::input::Editor::new(&self.editor))
    }
}

#[gpui_kit::test]
async fn real_editor_factory_recolors_without_parse_and_retains_selection_and_undo(
    cx: &mut gpui_kit::TestAppContext,
) {
    use gpui_kit::base::input::EditorState;
    use gpui_kit::test::{TestAppContextExt, TestWindowExt};
    use gpui_kit::{AppContext, EntityInputHandler, Focusable};
    use std::{cell::RefCell, rc::Rc, time::Duration};
    let registry = ResourceRegistry::bundled().unwrap();
    let control = super::EditorSyntax::new(
        registry,
        "/engine-fixture/main.rs".into(),
        "source.rust".into(),
        super::SyntaxAppearance::default(),
    );
    let editor_slot = Rc::new(RefCell::new(None));
    cx.update(gpui_kit::init);
    let (_, cx) = cx.add_window_view(|window, cx| {
        let editor = cx.new(|cx| {
            let mut editor = EditorState::new(window, cx)
                .language("source.rust")
                .default_value("fn main() { let value = \"中文🎉\"; }\n");
            editor.set_highlighter_factory(control.factory(), cx);
            editor
        });
        *editor_slot.borrow_mut() = Some(editor.clone());
        let host = cx.new(|_| EditorHost { editor });
        gpui_kit::component::Root::new(host, window, cx)
    });
    let editor = editor_slot.borrow().as_ref().unwrap().clone();
    cx.update(|window, cx| {
        window.render_frame(cx);
        editor.read(cx).focus_handle(cx).focus(window, cx);
    });
    let handle = gpui_kit::VisualContext::window_handle(cx);
    cx.wait_for(handle, Duration::from_secs(10), |_, _| {
        control.cache().is_some()
    })
    .await;
    let original = editor.read_with(cx, |editor, _| editor.text().to_string());
    let first_cache = control.cache().unwrap();
    let light_styles = control.style_runs(&(0..original.len()));
    assert!(light_styles.iter().any(|(_, style)| style.color.is_some()));
    cx.simulate_keystrokes("cmd-a");
    let before_selection = editor.read_with(cx, |editor, _| {
        (
            editor.selected_range(),
            editor.cursor(),
            editor.scroll_offset(),
        )
    });
    editor.update_in(cx, |editor, window, cx| {
        control.refresh(
            super::SyntaxAppearance {
                dark: true,
                ..Default::default()
            },
            editor,
            window,
            cx,
        )
    });
    cx.update(|window, cx| window.render_frame(cx));
    assert!(
        Arc::ptr_eq(&first_cache, &control.cache().unwrap()),
        "theme change reparsed the source"
    );
    let dark_styles = control.style_runs(&(0..original.len()));
    assert_ne!(light_styles, dark_styles);
    assert_eq!(
        editor.read_with(cx, |editor, _| (
            editor.selected_range(),
            editor.cursor(),
            editor.scroll_offset()
        )),
        before_selection
    );
    assert_eq!(
        editor.read_with(cx, |editor, _| editor.text().to_string()),
        original
    );
    cx.update(|window, cx| window.input("let newest = 42;\n", cx));
    cx.wait_for(handle, Duration::from_secs(10), |_, _| {
        control
            .cache()
            .is_some_and(|cache| cache.source == "let newest = 42;\n")
    })
    .await;
    // Two actual buffer replacements before queued completion adoption must
    // coalesce to the newest source, never restore the earlier parser output.
    editor.update_in(cx, |editor, window, cx| {
        editor.replace_text_in_range(
            Some(0..editor.text().len()),
            "let obsolete = 1;\n",
            window,
            cx,
        );
        editor.replace_text_in_range(
            Some(0..editor.text().len()),
            "let current = 2;\n",
            window,
            cx,
        );
    });
    cx.update(|window, cx| window.render_frame(cx));
    cx.wait_for(handle, Duration::from_secs(10), |_, _| {
        control
            .cache()
            .is_some_and(|cache| cache.source == "let current = 2;\n")
    })
    .await;
    assert_eq!(
        editor.read_with(cx, |editor, _| editor.text().to_string()),
        "let current = 2;\n"
    );
    // Ordinary keyboard undo still reaches the same editor entity.
    cx.simulate_keystrokes("cmd-z");
    assert_ne!(
        editor.read_with(cx, |editor, _| editor.text().to_string()),
        "let current = 2;\n"
    );
    control.close();
    let cache = control.cache().unwrap();
    editor.update_in(cx, |editor, window, cx| {
        editor.replace_text_in_range(Some(0..editor.text().len()), "closed buffer", window, cx);
    });
    cx.update(|window, cx| window.render_frame(cx));
    assert!(
        Arc::ptr_eq(&cache, &control.cache().unwrap()),
        "closed owner adopted new work"
    );
}

#[gpui_kit::test]
async fn mounted_editor_adopts_runtime_rules_palette_and_rejects_completion_after_close(
    cx: &mut gpui_kit::TestAppContext,
) {
    use gpui_kit::base::input::EditorState;
    use gpui_kit::test::{TestAppContextExt, TestWindowExt};
    use gpui_kit::{AppContext, EntityInputHandler};
    use std::{cell::RefCell, rc::Rc, time::Duration};
    let registry = ResourceRegistry::bundled().unwrap();
    let control = super::EditorSyntax::new(
        registry.clone(),
        "/engine-fixture/unknown.fixturelang".into(),
        "text.plain".into(),
        Default::default(),
    );
    let directory = tempfile::tempdir().unwrap();
    let imports = tempfile::tempdir().unwrap();
    let grammar = imports.path().join("Fixture.sublime-syntax");
    let theme = imports.path().join("Custom.tmTheme");
    std::fs::write(&grammar, UNKNOWN).unwrap();
    let editor_slot = Rc::new(RefCell::new(None));
    let resources_slot = Rc::new(RefCell::new(None));
    cx.update(gpui_kit::init);
    let (_, cx) = cx.add_window_view(|window, cx| {
        let resources = cx.new(|cx| {
            super::SyntaxResources::new(registry.clone(), directory.path().into(), window, cx)
        });
        *resources_slot.borrow_mut() = Some(resources);
        let editor = cx.new(|cx| {
            let mut editor = EditorState::new(window, cx)
                .language("text.plain")
                .default_value("hello 中文🎉\n");
            editor.set_highlighter_factory(control.factory(), cx);
            editor
        });
        *editor_slot.borrow_mut() = Some(editor.clone());
        let host = cx.new(|_| EditorHost { editor });
        gpui_kit::component::Root::new(host, window, cx)
    });
    let resources = resources_slot.borrow().as_ref().unwrap().clone();
    let editor = editor_slot.borrow().as_ref().unwrap().clone();
    cx.update(|window, cx| window.render_frame(cx));
    let handle = gpui_kit::VisualContext::window_handle(cx);
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        !resources.read(cx).loading() && control.cache().is_some()
    })
    .await;
    resources.update_in(cx, |resources, window, cx| {
        resources.import(grammar.clone(), window, cx)
    });
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        !resources.read(cx).loading()
            && registry.detect(Path::new("x.fixturelang"), "") == "source.fixturelang"
    })
    .await;
    editor.update_in(cx, |editor, _, cx| {
        control.set_language("source.fixturelang".into(), editor, cx)
    });
    cx.update(|window, cx| window.render_frame(cx));
    cx.wait_for(handle, Duration::from_secs(10), |_, _| {
        control
            .cache()
            .is_some_and(|cache| cache.language == "source.fixturelang")
    })
    .await;
    let keyword_styles = control.style_runs(&(0.."hello 中文🎉\n".len()));
    std::fs::write(
        &grammar,
        UNKNOWN.replace("keyword.control.fixturelang", "string.quoted.fixturelang"),
    )
    .unwrap();
    let revision = registry.status().syntax_revision;
    resources.update_in(cx, |resources, window, cx| {
        resources.import(grammar, window, cx)
    });
    cx.wait_for(handle, Duration::from_secs(10), |_, _| {
        registry.status().syntax_revision > revision
    })
    .await;
    editor.update_in(cx, |editor, window, cx| {
        control.refresh(Default::default(), editor, window, cx)
    });
    cx.update(|window, cx| window.render_frame(cx));
    cx.wait_for(handle, Duration::from_secs(10), |_, _| {
        control
            .cache()
            .is_some_and(|cache| cache.syntax_revision == registry.status().syntax_revision)
    })
    .await;
    assert_ne!(
        keyword_styles,
        control.style_runs(&(0.."hello 中文🎉\n".len()))
    );
    std::fs::write(
        &theme,
        include_str!("../../../minipi-syntax/resources/syntax/themes/InspiredGitHub.tmTheme")
            .replace("#323232", "#112233"),
    )
    .unwrap();
    resources.update_in(cx, |resources, window, cx| {
        resources.import(theme, window, cx)
    });
    cx.wait_for(handle, Duration::from_secs(10), |_, cx| {
        !resources.read(cx).loading()
            && registry
                .themes()
                .iter()
                .any(|theme| theme.id == "user:Custom.tmTheme")
    })
    .await;
    let before_theme = control.cache().unwrap();
    let before_styles = control.style_runs(&(0.."hello 中文🎉\n".len()));
    editor.update_in(cx, |editor, window, cx| {
        control.refresh(
            super::SyntaxAppearance {
                light_theme: Some("user:Custom.tmTheme".into()),
                ..Default::default()
            },
            editor,
            window,
            cx,
        )
    });
    cx.update(|window, cx| window.render_frame(cx));
    assert!(Arc::ptr_eq(&before_theme, &control.cache().unwrap()));
    assert_ne!(
        before_styles,
        control.style_runs(&(0.."hello 中文🎉\n".len()))
    );
    assert_eq!(
        editor.read_with(cx, |editor, _| editor.text().to_string()),
        "hello 中文🎉\n"
    );
    let before_close = control.cache().unwrap();
    editor.update_in(cx, |editor, window, cx| {
        editor.replace_text_in_range(
            Some(0..editor.text().len()),
            "obsolete completion\n",
            window,
            cx,
        );
        control.refresh(Default::default(), editor, window, cx);
        assert!(control.running(), "a real parser request must be in flight");
        control.close();
    });
    cx.wait_for(handle, Duration::from_secs(10), |_, _| !control.running())
        .await;
    assert!(
        Arc::ptr_eq(&before_close, &control.cache().unwrap()),
        "closed owner adopted a late completion"
    );
}

#[derive(Default)]
struct HeldDelivery(
    std::sync::Mutex<Vec<super::SyntaxReply>>,
    std::sync::atomic::AtomicBool,
);

#[test]
fn legacy_gate_remains_scoped_to_retained_editor() {
    let control = super::EditorSyntax::new(
        ResourceRegistry::bundled().unwrap(),
        "/legacy.rs".into(),
        "source.rust".into(),
        Default::default(),
    );
    let mut gate = control.hold_reply("fn main() {}");
    assert!(gate.job().is_none());
    control.close();
    gate.release();
    assert!(!control.alive());
}
impl super::SyntaxDispatch for HeldDelivery {
    fn deliver(&self, reply: super::SyntaxReply) {
        if !self.1.swap(true, std::sync::atomic::Ordering::SeqCst) {
            self.0.lock().unwrap().push(reply);
        } else {
            reply.complete();
        }
    }
}
#[gpui_kit::test]
async fn injected_production_reply_retains_editor_selection_and_undo(
    cx: &mut gpui_kit::TestAppContext,
) {
    use gpui_kit::base::input::EditorState;
    use gpui_kit::test::{TestAppContextExt, TestWindowExt};
    use gpui_kit::{AppContext, EntityInputHandler, Focusable};
    use std::{cell::RefCell, rc::Rc, time::Duration};
    let registry = ResourceRegistry::bundled().unwrap();
    let delivery = Arc::new(HeldDelivery::default());
    let control = super::EditorSyntax::with_dispatch(
        registry,
        "/engine-fixture/main.rs".into(),
        "source.rust".into(),
        super::SyntaxAppearance::default(),
        delivery.clone(),
    );
    let editor_slot = Rc::new(RefCell::new(None));
    cx.update(gpui_kit::init);
    let (_, cx) = cx.add_window_view(|window, cx| {
        let editor = cx.new(|cx| {
            let mut editor = EditorState::new(window, cx)
                .language("source.rust")
                .default_value("fn main() { let value = \"中文🎉\"; }\n");
            editor.set_highlighter_factory(control.factory(), cx);
            editor
        });
        *editor_slot.borrow_mut() = Some(editor.clone());
        let host = cx.new(|_| EditorHost { editor });
        gpui_kit::component::Root::new(host, window, cx)
    });
    let editor = editor_slot.borrow().as_ref().unwrap().clone();
    cx.update(|window, cx| {
        window.render_frame(cx);
        editor.read(cx).focus_handle(cx).focus(window, cx);
    });
    let handle = gpui_kit::VisualContext::window_handle(cx);
    cx.wait_for(handle, Duration::from_secs(10), |_, _| {
        !delivery.0.lock().unwrap().is_empty()
    })
    .await;
    assert!(control.cache().is_none());
    delivery.0.lock().unwrap().remove(0).complete();
    cx.wait_for(handle, Duration::from_secs(10), |_, _| {
        control.cache().is_some()
    })
    .await;
    let original = editor.read_with(cx, |editor, _| editor.text().to_string());
    let first_cache = control.cache().unwrap();
    let light_styles = control.style_runs(&(0..original.len()));
    assert!(light_styles.iter().any(|(_, style)| style.color.is_some()));
    cx.simulate_keystrokes("cmd-a");
    let before_selection = editor.read_with(cx, |editor, _| {
        (
            editor.selected_range(),
            editor.cursor(),
            editor.scroll_offset(),
        )
    });
    editor.update_in(cx, |editor, window, cx| {
        control.refresh(
            super::SyntaxAppearance {
                dark: true,
                ..Default::default()
            },
            editor,
            window,
            cx,
        )
    });
    cx.update(|window, cx| window.render_frame(cx));
    assert!(
        Arc::ptr_eq(&first_cache, &control.cache().unwrap()),
        "theme change reparsed the source"
    );
    let dark_styles = control.style_runs(&(0..original.len()));
    assert_ne!(light_styles, dark_styles);
    assert_eq!(
        editor.read_with(cx, |editor, _| (
            editor.selected_range(),
            editor.cursor(),
            editor.scroll_offset()
        )),
        before_selection
    );
    assert_eq!(
        editor.read_with(cx, |editor, _| editor.text().to_string()),
        original
    );
    cx.update(|window, cx| window.input("let newest = 42;\n", cx));
    cx.wait_for(handle, Duration::from_secs(10), |_, _| {
        control
            .cache()
            .is_some_and(|cache| cache.source == "let newest = 42;\n")
    })
    .await;
    // Two actual buffer replacements before queued completion adoption must
    // coalesce to the newest source, never restore the earlier parser output.
    editor.update_in(cx, |editor, window, cx| {
        editor.replace_text_in_range(
            Some(0..editor.text().len()),
            "let obsolete = 1;\n",
            window,
            cx,
        );
        editor.replace_text_in_range(
            Some(0..editor.text().len()),
            "let current = 2;\n",
            window,
            cx,
        );
    });
    cx.update(|window, cx| window.render_frame(cx));
    cx.wait_for(handle, Duration::from_secs(10), |_, _| {
        control
            .cache()
            .is_some_and(|cache| cache.source == "let current = 2;\n")
    })
    .await;
    assert_eq!(
        editor.read_with(cx, |editor, _| editor.text().to_string()),
        "let current = 2;\n"
    );
    // Ordinary keyboard undo still reaches the same editor entity.
    cx.simulate_keystrokes("cmd-z");
    assert_ne!(
        editor.read_with(cx, |editor, _| editor.text().to_string()),
        "let current = 2;\n"
    );
    control.close();
    let cache = control.cache().unwrap();
    editor.update_in(cx, |editor, window, cx| {
        editor.replace_text_in_range(Some(0..editor.text().len()), "closed buffer", window, cx);
    });
    cx.update(|window, cx| window.render_frame(cx));
    assert!(
        Arc::ptr_eq(&cache, &control.cache().unwrap()),
        "closed owner adopted new work"
    );
}

#[gpui_kit::test]
async fn held_produced_reply_rejects_old_grammar_revision(cx: &mut gpui_kit::TestAppContext) {
    use gpui_kit::base::input::EditorState;
    use gpui_kit::test::{TestAppContextExt, TestWindowExt};
    use gpui_kit::{AppContext, Focusable};
    use std::{cell::RefCell, rc::Rc, time::Duration};
    let registry = ResourceRegistry::bundled().unwrap();
    let delivery = Arc::new(HeldDelivery::default());
    let control = super::EditorSyntax::with_dispatch(
        registry.clone(),
        "/engine-fixture/main.rs".into(),
        "source.fixturelang".into(),
        super::SyntaxAppearance::default(),
        delivery.clone(),
    );
    let editor_slot = Rc::new(RefCell::new(None));
    cx.update(gpui_kit::init);
    let (_, cx) = cx.add_window_view(|window, cx| {
        let editor = cx.new(|cx| {
            let mut editor = EditorState::new(window, cx)
                .language("source.fixturelang")
                .default_value("hello");
            editor.set_highlighter_factory(control.factory(), cx);
            editor
        });
        *editor_slot.borrow_mut() = Some(editor.clone());
        let host = cx.new(|_| EditorHost { editor });
        gpui_kit::component::Root::new(host, window, cx)
    });
    let editor = editor_slot.borrow().as_ref().unwrap().clone();
    cx.update(|window, cx| {
        window.render_frame(cx);
        editor.read(cx).focus_handle(cx).focus(window, cx);
    });
    let handle = gpui_kit::VisualContext::window_handle(cx);
    cx.wait_for(handle, Duration::from_secs(10), |_, _| {
        !delivery.0.lock().unwrap().is_empty()
    })
    .await;
    assert!(control.cache().is_none());
    let old_revision = registry.status().syntax_revision;
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("Fixture.sublime-syntax"), UNKNOWN).unwrap();
    assert!(registry.accept(registry.prepare_reload(directory.path(), true)));
    assert!(registry.status().syntax_revision > old_revision);
    let reply = delivery.0.lock().unwrap().remove(0);
    assert_eq!(reply.owner(), Path::new("/engine-fixture/main.rs"));
    assert!(reply.revision() > 0);
    reply.complete();
    cx.wait_for(handle, Duration::from_secs(10), |_, _| {
        control
            .cache()
            .is_some_and(|cache| cache.syntax_revision == registry.status().syntax_revision)
    })
    .await;
    let cache = control.cache().unwrap();
    assert_eq!(cache.source.to_string(), "hello");
    assert!(cache.runs(&(0..5)).iter().any(|run| {
        run.scopes
            .iter()
            .any(|scope| scope.to_string().contains("keyword.control.fixturelang"))
    }));
    assert_eq!(
        editor.read_with(cx, |editor, _| editor.text().to_string()),
        "hello"
    );
    control.close();
}
