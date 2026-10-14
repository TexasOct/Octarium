use super::{ResourceKind, ResourceRegistry, parsing::parse};
use gpui_kit::base::input::Rope;
use std::{path::Path, sync::Arc};
use syntect::highlighting::Highlighter;

#[test]
fn bundled_resources_link_and_cover_first_languages() {
    let registry = ResourceRegistry::bundled().expect("actual bundled definitions must link");
    for (filename, expected) in [
        ("main.rs", "source.rust"),
        ("main.js", "source.js"),
        ("main.jsx", "source.jsx"),
        ("main.ts", "source.ts"),
        ("main.tsx", "source.tsx"),
        ("main.py", "source.python"),
        ("main.go", "source.go"),
        ("main.json", "source.json"),
        ("main.toml", "source.toml"),
        ("main.yaml", "source.yaml"),
        ("main.md", "text.html.markdown"),
        ("main.sh", "source.shell.bash"),
        ("main.mmd", "source.mermaid"),
    ] {
        assert_eq!(
            registry.detect(std::path::Path::new(filename), ""),
            expected,
            "{filename}"
        );
    }
    let source = Rope::from("fn main() { /* 中文\n comment */ let s = \"🎉\"; }\n");
    let cache = parse(
        source.clone(),
        "source.rust".into(),
        registry.snapshot(),
        None,
        || true,
    )
    .unwrap()
    .unwrap();
    assert!(cache.display.runs(&(0..source.len())).iter().any(|run| {
        run.scopes
            .iter()
            .any(|s| s.to_string().starts_with("comment"))
    }));
}

#[test]
fn actual_language_samples_have_scopes_colors_and_exact_unicode_ranges() {
    let registry = ResourceRegistry::bundled().unwrap();
    for (name, source) in [
        (
            "sample.rs",
            "fn main() { /* 中文\n multiline */ let s = r#\"🎉\nraw\"#; }\n",
        ),
        (
            "sample.js",
            "const s = `中文\n${1 + 2}`; /* first\nsecond */\n",
        ),
        (
            "sample.ts",
            "interface User { name: string }\nconst x: number = 42;\n",
        ),
        (
            "sample.jsx",
            "const view = <div title=\"中文\">{items.map(x => <b>{x}</b>)}</div>;\n",
        ),
        (
            "sample.tsx",
            "const view: JSX.Element = <div title=\"🎉\">{value + 1}</div>;\n",
        ),
        (
            "sample.py",
            "def hello():\n    s = \"\"\"中文\n🎉 multiline\"\"\"\n    return 42\n",
        ),
        (
            "sample.go",
            "package main\n/* first\nsecond */\nvar s = `中文\n🎉`\n",
        ),
        (
            "sample.json",
            "{\r\n  \"中文\": true, \"number\": 42\r\n}\r\n",
        ),
        (
            "sample.toml",
            "[package]\nname = \"中文\"\ntext = \"\"\"first\n🎉\"\"\"\n",
        ),
        (
            "sample.yaml",
            "# 中文\nname: true\ntext: |\n  first\n  🎉\n",
        ),
        (
            "sample.md",
            "# 中文\n**bold** and `code`\n<div><script>const x = 42;</script></div>\n",
        ),
        (
            "sample.sh",
            "#!/bin/bash\n# 中文\necho \"🎉\"\ncat <<EOF\nhello\nEOF\n",
        ),
        ("sample.mmd", "graph TD\n%% 中文\nA --> B\n"),
    ] {
        let language = registry.detect(Path::new(name), source.lines().next().unwrap());
        let parsed = parse(
            Rope::from(source),
            language,
            registry.snapshot(),
            None,
            || true,
        )
        .unwrap()
        .unwrap();
        let snapshot = registry.snapshot();
        let (theme, _) = snapshot.theme(true, None);
        let highlighter = Highlighter::new(&theme);
        let ranges = parsed.display.runs(&(0..source.len()));
        if name == "sample.md" {
            assert!(
                ranges.iter().any(|run| run
                    .scopes
                    .iter()
                    .any(|scope| scope.to_string().starts_with("source.js"))),
                "Markdown's HTML script did not enter the actual JavaScript grammar"
            );
        }
        let mut offset = 0;
        let mut colored = false;
        for run in ranges {
            assert_eq!(run.range.start, offset, "gap in {name}");
            assert!(
                source.is_char_boundary(run.range.start) && source.is_char_boundary(run.range.end),
                "{name}: {:?}",
                run.range
            );
            colored |= highlighter.style_for_stack(&run.scopes).foreground
                != highlighter.get_default().foreground;
            offset = run.range.end;
        }
        assert_eq!(offset, source.len(), "{name}");
        assert!(colored, "{name} has no actual theme color distinction");
        assert_eq!(parsed.display.source.to_string(), source);
    }
    assert_eq!(
        registry.detect(Path::new("unknown"), "#!/usr/bin/env python3"),
        "source.python"
    );
    assert_eq!(registry.detect(Path::new("Cargo.lock"), ""), "source.toml");
    assert_eq!(
        registry.detect(Path::new("unknown.zzzz"), "ordinary text"),
        "text.plain"
    );
}

const UNKNOWN: &str = "%YAML 1.2\n---\nname: Fixture Language\nfile_extensions: [fixturelang]\nfirst_line_match: '^#!fixturelang'\nscope: source.fixturelang\ncontexts:\n  main:\n    - match: '\\bhello\\b'\n      scope: keyword.control.fixturelang\n";

fn reload(registry: &ResourceRegistry, directory: &Path) {
    registry.accept(registry.prepare_reload(directory, true));
}

#[test]
fn runtime_unknown_import_updates_rules_independently_and_recovers_dependencies() {
    let registry = ResourceRegistry::bundled().unwrap();
    let user = tempfile::tempdir().unwrap();
    reload(&registry, user.path());
    let source = tempfile::tempdir().unwrap();
    let path = source.path().join("Fixture.sublime-syntax");
    std::fs::write(&path, UNKNOWN).unwrap();
    assert_eq!(
        registry.detect(Path::new("x.fixturelang"), ""),
        "text.plain"
    );
    super::registry::import_file(&path, user.path()).unwrap();
    let theme_revision = registry.status().theme_revision;
    reload(&registry, user.path());
    assert_eq!(
        registry.detect(Path::new("x.fixturelang"), ""),
        "source.fixturelang"
    );
    assert_eq!(
        registry.detect(Path::new("unknown"), "#!fixturelang"),
        "source.fixturelang"
    );
    assert_eq!(registry.status().theme_revision, theme_revision);
    let old = registry.snapshot();
    let text = "hello 中文\n";
    let parsed = parse(
        Rope::from(text),
        "source.fixturelang".into(),
        old.clone(),
        None,
        || true,
    )
    .unwrap()
    .unwrap();
    assert!(parsed.display.runs(&(0..text.len())).iter().any(|run| {
        run.scopes
            .iter()
            .any(|scope| scope.to_string() == "keyword.control.fixturelang")
    }));
    let missing = UNKNOWN.replace(
        "    - match:",
        "    - include: scope:source.missing_fixture_dependency\n    - match:",
    );
    std::fs::write(user.path().join("Fixture.sublime-syntax"), missing).unwrap();
    reload(&registry, user.path());
    assert!(Arc::ptr_eq(&registry.snapshot().syntaxes, &old.syntaxes));
    assert!(registry.status().diagnostics.iter().any(
        |d| d.kind == ResourceKind::Syntax && d.message.contains("missing_fixture_dependency")
    ));
    std::fs::write(
        user.path().join("Fixture.sublime-syntax"),
        UNKNOWN.replace("keyword.control.fixturelang", "string.quoted.fixturelang"),
    )
    .unwrap();
    reload(&registry, user.path());
    assert!(registry.status().diagnostics.is_empty());
    assert!(registry.status().syntax_revision > old.syntax_revision);
    let new = parse(
        Rope::from(text),
        "source.fixturelang".into(),
        registry.snapshot(),
        Some(parsed),
        || true,
    )
    .unwrap()
    .unwrap();
    assert!(new.display.runs(&(0..text.len())).iter().any(|run| {
        run.scopes
            .iter()
            .any(|scope| scope.to_string() == "string.quoted.fixturelang")
    }));
}

#[test]
fn theme_import_update_failure_and_recovery_do_not_replace_syntax() {
    let registry = ResourceRegistry::bundled().unwrap();
    let user = tempfile::tempdir().unwrap();
    reload(&registry, user.path());
    let old_syntax = registry.snapshot().syntaxes.clone();
    let theme = include_str!("../../../resources/syntax/themes/InspiredGitHub.tmTheme");
    let path = user.path().join("Custom.tmTheme");
    std::fs::write(&path, theme).unwrap();
    reload(&registry, user.path());
    let good = registry.snapshot();
    assert!(Arc::ptr_eq(&old_syntax, &good.syntaxes));
    assert!(
        registry
            .themes()
            .iter()
            .any(|t| t.id == "user:Custom.tmTheme")
    );
    std::fs::write(&path, "invalid plist").unwrap();
    reload(&registry, user.path());
    assert_eq!(registry.status().theme_revision, good.theme_revision);
    assert!(Arc::ptr_eq(
        &good.themes["user:Custom.tmTheme"],
        &registry.snapshot().themes["user:Custom.tmTheme"]
    ));
    assert!(
        registry
            .status()
            .diagnostics
            .iter()
            .any(|d| d.kind == ResourceKind::Theme)
    );
    std::fs::write(&path, theme.replace("#323232", "#112233")).unwrap();
    reload(&registry, user.path());
    assert!(registry.status().theme_revision > good.theme_revision);
    assert_ne!(
        good.themes["user:Custom.tmTheme"].settings.foreground,
        registry.snapshot().themes["user:Custom.tmTheme"]
            .settings
            .foreground
    );
    assert!(registry.status().diagnostics.is_empty());
    let accepted = registry.status();
    reload(&registry, user.path());
    assert_eq!(
        registry.status(),
        accepted,
        "unchanged explicit reload must preserve independent revisions"
    );
}

#[test]
fn checkpoints_reuse_unchanged_suffix_and_match_full_parse_after_multiline_edit() {
    let registry = ResourceRegistry::bundled().unwrap();
    let source = (0..200)
        .map(|i| format!("let x{i} = \"中文🎉\";\n"))
        .collect::<String>();
    let old = parse(
        Rope::from(source.as_str()),
        "source.rust".into(),
        registry.snapshot(),
        None,
        || true,
    )
    .unwrap()
    .unwrap();
    let edited = source.replacen("let x100", "let y100", 1);
    let incremental = parse(
        Rope::from(edited.as_str()),
        "source.rust".into(),
        registry.snapshot(),
        Some(old.clone()),
        || true,
    )
    .unwrap()
    .unwrap();
    assert_eq!(incremental.display.parsed_lines, 1);
    assert!(incremental.display.reused_lines >= 199);
    let changed = source.replacen("let x100", "/* multiline\n let x100", 1);
    let incremental = parse(
        Rope::from(changed.as_str()),
        "source.rust".into(),
        registry.snapshot(),
        Some(old),
        || true,
    )
    .unwrap()
    .unwrap();
    let fresh = parse(
        Rope::from(changed.as_str()),
        "source.rust".into(),
        registry.snapshot(),
        None,
        || true,
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        incremental.display.runs(&(0..changed.len())),
        fresh.display.runs(&(0..changed.len()))
    );
    assert!(
        parse(
            Rope::from(changed.as_str()),
            "source.rust".into(),
            registry.snapshot(),
            None,
            || false
        )
        .unwrap()
        .is_none()
    );
}

#[test]
fn stale_resource_candidate_cannot_replace_newer_registry() {
    let registry = ResourceRegistry::bundled().unwrap();
    let user = tempfile::tempdir().unwrap();
    let stale = registry.prepare_reload(user.path(), true);
    std::fs::write(user.path().join("Fixture.sublime-syntax"), UNKNOWN).unwrap();
    reload(&registry, user.path());
    let accepted = registry.status();
    assert!(!registry.accept(stale));
    assert_eq!(registry.status(), accepted);
}

#[test]
fn actual_upstream_import_is_unknown_until_adoption_and_invalid_upstream_is_rejected() {
    let registry = ResourceRegistry::bundled().unwrap();
    let directory = tempfile::tempdir().unwrap();
    reload(&registry, directory.path());
    assert_eq!(registry.detect(Path::new("change.patch"), ""), "text.plain");
    std::fs::write(
        directory.path().join("Diff.sublime-syntax"),
        include_str!("../../../resources/syntax/grammars/packages/Diff/Diff.sublime-syntax"),
    )
    .unwrap();
    reload(&registry, directory.path());
    assert_eq!(
        registry.detect(Path::new("change.patch"), ""),
        "source.diff"
    );
    let source = "--- before\n+++ after\n@@ -1 +1 @@\n-中文\n+🎉\n";
    let parsed = parse(
        Rope::from(source),
        "source.diff".into(),
        registry.snapshot(),
        None,
        || true,
    )
    .unwrap()
    .unwrap();
    let ranges = parsed.display.runs(&(0..source.len()));
    assert!(
        ranges
            .iter()
            .any(|run| run.scopes.iter().any(|s| s.to_string().contains("deleted")))
    );
    assert!(ranges.iter().any(|run| {
        run.scopes
            .iter()
            .any(|s| s.to_string().contains("inserted"))
    }));
    let accepted = registry.snapshot();
    std::fs::write(
        directory.path().join("GraphQL.sublime-syntax"),
        include_str!("../../../resources/syntax/grammars/GraphQL.sublime-syntax"),
    )
    .unwrap();
    reload(&registry, directory.path());
    assert!(Arc::ptr_eq(
        &accepted.syntaxes,
        &registry.snapshot().syntaxes
    ));
    assert!(
        registry
            .status()
            .diagnostics
            .iter()
            .any(|d| d.message.contains("GraphQL") && d.message.contains("Named(\"\")"))
    );
    std::fs::remove_file(directory.path().join("GraphQL.sublime-syntax")).unwrap();
    reload(&registry, directory.path());
    assert!(registry.status().diagnostics.is_empty());
}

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
        include_str!("../../../resources/syntax/themes/InspiredGitHub.tmTheme")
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
