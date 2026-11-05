use std::time::{Duration, Instant};

use gpui_kit::{AppContext as _, TestAppContext};

use super::*;

#[test]
fn aliases_unknown_and_absent_language_use_existing_registry() {
    let registry = ResourceRegistry::bundled().unwrap();
    let snapshot = registry.snapshot();
    for (hint, expected) in [
        ("rs", "source.rust"),
        ("Rust", "source.rust"),
        ("js", "source.js"),
        ("ts", "source.ts"),
        ("jsx", "source.jsx"),
        ("tsx", "source.tsx"),
        ("python", "source.python"),
        ("go", "source.go"),
        ("json", "source.json"),
        ("toml", "source.toml"),
        ("yaml", "source.yaml"),
        ("sh", "source.shell.bash"),
        ("mermaid", "source.mermaid"),
        ("markdown", "text.html.markdown"),
        ("c", "source.c"),
        ("C", "source.c"),
        ("c++", "source.c++"),
        ("cpp", "source.c++"),
        ("c#", "source.cs"),
        ("csharp", "source.cs"),
        ("java", "source.java"),
        ("kt", "source.kotlin"),
        ("kotlin", "source.kotlin"),
        ("swift", "source.swift"),
        ("rb", "source.ruby"),
        ("ruby", "source.ruby"),
        ("php", "source.php"),
        ("lua", "source.lua"),
        ("perl", "source.perl"),
        ("r", "source.r"),
        ("clojure", "source.clojure"),
        ("haskell", "source.haskell"),
        ("scala", "source.scala"),
        ("objc", "source.objc"),
        ("objective-c", "source.objc"),
        ("objcpp", "source.objc++"),
        ("objective-c++", "source.objc++"),
        ("html", "text.html.basic"),
        ("css", "source.css"),
        ("sql", "source.sql"),
        ("xml", "text.xml"),
        ("properties", "source.java-props"),
        ("makefile", "source.makefile"),
        ("docker", "source.dockerfile"),
        ("dockerfile", "source.dockerfile"),
        ("dot", "source.dot"),
        ("diff", "source.diff"),
        ("patch", "source.diff"),
        ("source.c", "source.c"),
        ("source.swift", "source.swift"),
    ] {
        assert_eq!(
            language(&snapshot, Some(hint)).as_deref(),
            Some(expected),
            "{hint}"
        );
    }
    for hint in [
        None,
        Some(""),
        Some("text"),
        Some("text.plain"),
        Some("unknown-language"),
    ] {
        assert_eq!(language(&snapshot, hint), None);
    }
}

#[gpui_kit::test]
fn readonly_files_detect_names_case_sensitive_extensions_and_shebangs(cx: &mut TestAppContext) {
    cx.update(|cx| set_readonly_resources(ResourceRegistry::bundled().unwrap(), None, None, cx));
    let syntax = cx.new(|_| ReadonlySyntax::default());
    for (path, source, expected) in [
        ("nested/code.rs", "fn demo() {}\n", "source.rust"),
        ("nested/Makefile", "all:\n\techo ok\n", "source.makefile"),
        ("file.c", "int main() {}\n", "source.c"),
        ("file.C", "class Demo {};\n", "source.c++"),
        (
            "bin/script",
            "#!/usr/bin/env python3\nprint('雪')\n",
            "source.python",
        ),
    ] {
        syntax.update(cx, |syntax, cx| {
            syntax.highlight_file(source.into(), std::path::Path::new(path), true, cx);
            assert_eq!(syntax.key.as_ref().unwrap().language, expected, "{path}");
        });
    }
    syntax.update(cx, |syntax, cx| {
        assert!(
            syntax
                .highlight_file(
                    "literal 雪\n".into(),
                    std::path::Path::new("unknown.zzzz"),
                    true,
                    cx
                )
                .is_empty()
        );
        assert!(syntax.key.is_none());
        assert!(
            syntax.worker.is_none(),
            "unsupported files release the old parser"
        );
    });
}

#[test]
fn php_fence_without_opening_tag_uses_source_grammar() {
    let registry = ResourceRegistry::bundled().unwrap();
    let snapshot = registry.snapshot();
    let source = "// 中文\nfunction hello() { return \"🎉\"; }\n";
    let id = language(&snapshot, Some("php")).unwrap();
    let parsed = parsing::parse(source.into(), id, snapshot.clone(), None, || true)
        .unwrap()
        .unwrap();
    let styles = foreground(&parsed.display, &snapshot.theme(true, None).0);
    assert!(
        styles
            .windows(2)
            .any(|pair| pair[0].1.color != pair[1].1.color)
    );
    assert_eq!(parsed.display.source.to_string(), source);
}

#[test]
fn actual_scopes_map_to_theme_foregrounds_without_font_or_byte_changes() {
    let registry = ResourceRegistry::bundled().unwrap();
    let source = "fn main() { let café = \"中文 😀\"; /* comment */ }\n";
    let parsed = parsing::parse(
        source.into(),
        "source.rust".into(),
        registry.snapshot(),
        None,
        || true,
    )
    .unwrap()
    .unwrap();
    let light = foreground(&parsed.display, &registry.snapshot().theme(false, None).0);
    let dark = foreground(&parsed.display, &registry.snapshot().theme(true, None).0);
    assert_ne!(light, dark);
    assert!(light.len() > 3);
    let mut offset = 0;
    for (range, style) in light.iter() {
        assert_eq!(range.start, offset);
        assert!(source.is_char_boundary(range.start) && source.is_char_boundary(range.end));
        assert_eq!(
            *style,
            HighlightStyle {
                color: style.color,
                ..Default::default()
            }
        );
        offset = range.end;
    }
    assert_eq!(offset, source.len());
    assert_eq!(parsed.display.source.to_string(), source);
}

fn settle(cx: &mut TestAppContext, syntax: &gpui_kit::Entity<ReadonlySyntax>) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        cx.background_executor
            .advance_clock(Duration::from_millis(2));
        cx.run_until_parked();
        if cx.read(|cx| syntax.read(cx).scopes.is_some()) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "real parser completion did not arrive"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[gpui_kit::test]
fn owner_cache_reuses_scopes_and_rejects_old_source_language_assets(cx: &mut TestAppContext) {
    let registry = ResourceRegistry::bundled().unwrap();
    cx.update(|cx| set_readonly_resources(registry.clone(), None, None, cx));
    let syntax = cx.new(|_| ReadonlySyntax::default());
    let source: SharedString = "fn main() { let café = \"中文\"; }\n".into();
    assert!(
        syntax
            .update(cx, |syntax, cx| syntax.highlight(
                source.clone(),
                Some("rust"),
                false,
                cx
            ))
            .is_empty()
    );
    settle(cx, &syntax);
    let light = syntax.update(cx, |syntax, cx| {
        syntax.highlight(source.clone(), Some("rust"), false, cx)
    });
    let scopes = syntax.read_with(cx, |syntax, _| syntax.scopes.clone().unwrap());
    for _ in 0..12 {
        let repeated = syntax.update(cx, |syntax, cx| {
            syntax.highlight(source.clone(), Some("rs"), false, cx)
        });
        assert!(Arc::ptr_eq(&light, &repeated));
    }
    let dark = syntax.update(cx, |syntax, cx| {
        syntax.highlight(source.clone(), Some("rust"), true, cx)
    });
    assert_ne!(light, dark);
    assert_eq!(syntax.read_with(cx, |syntax, _| syntax.requests), 1);
    assert!(syntax.read_with(cx, |syntax, _| Arc::ptr_eq(
        &scopes,
        syntax.scopes.as_ref().unwrap()
    )));
    // Bundled palettes recolor the same owner-scoped result without parsing.
    let mut previous = dark.clone();
    for id in [
        "builtin:Catppuccin Latte",
        "builtin:Catppuccin Frappe",
        "builtin:Catppuccin Macchiato",
        "builtin:Catppuccin Mocha",
        "builtin:Dracula",
        "builtin:Nord",
        "builtin:OneHalfLight",
        "builtin:OneHalfDark",
    ] {
        cx.update(|cx| set_readonly_resources(registry.clone(), Some(id.into()), None, cx));
        let selected = syntax.update(cx, |syntax, cx| {
            syntax.highlight(source.clone(), Some("rs"), false, cx)
        });
        assert_ne!(selected, previous, "{id}");
        assert_eq!(syntax.read_with(cx, |syntax, _| syntax.requests), 1);
        assert!(syntax.read_with(cx, |syntax, _| Arc::ptr_eq(
            &scopes,
            syntax.scopes.as_ref().unwrap()
        )));
        previous = selected;
    }
    // Explicit palette changes and a replaced accepted theme allocation must
    // recolor the same scopes without scheduling syntax work.
    cx.update(|cx| {
        set_readonly_resources(
            registry.clone(),
            Some(crate::bundled::DARK_THEME.into()),
            None,
            cx,
        )
    });
    let selected = syntax.update(cx, |syntax, cx| {
        syntax.highlight(source.clone(), Some("rust"), false, cx)
    });
    assert_eq!(selected, dark);
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("Fixture.tmTheme");
    let theme = include_str!("../../resources/syntax/themes/InspiredGitHub.tmTheme");
    std::fs::write(&path, theme).unwrap();
    assert!(registry.accept(registry.prepare_reload(directory.path(), true)));
    let theme_id = "user:Fixture.tmTheme".to_owned();
    cx.update(|cx| set_readonly_resources(registry.clone(), Some(theme_id.clone()), None, cx));
    // Initial reload also builds the accepted syntax allocation; refresh once.
    syntax.update(cx, |syntax, cx| {
        syntax.highlight(source.clone(), Some("rust"), false, cx);
    });
    settle(cx, &syntax);
    let before_palette = syntax.update(cx, |syntax, cx| {
        syntax.highlight(source.clone(), Some("rust"), false, cx)
    });
    let requests = syntax.read_with(cx, |syntax, _| syntax.requests);
    let scopes = syntax.read_with(cx, |syntax, _| syntax.scopes.clone().unwrap());
    let status = registry.status();
    std::fs::write(&path, theme.replace("#323232", "#444444")).unwrap();
    assert!(registry.accept(registry.prepare_reload(directory.path(), true)));
    assert_eq!(registry.status().syntax_revision, status.syntax_revision);
    assert!(registry.status().theme_revision > status.theme_revision);
    let after_palette = syntax.update(cx, |syntax, cx| {
        syntax.highlight(source.clone(), Some("rust"), false, cx)
    });
    assert_ne!(before_palette, after_palette);
    assert_eq!(syntax.read_with(cx, |syntax, _| syntax.requests), requests);
    assert!(syntax.read_with(cx, |syntax, _| Arc::ptr_eq(
        &scopes,
        syntax.scopes.as_ref().unwrap()
    )));

    // Queue a large obsolete request, then replace it before UI adoption.
    let obsolete: SharedString = "fn old() {}\n".repeat(1000).into();
    syntax.update(cx, |syntax, cx| {
        syntax.highlight(obsolete, Some("rust"), false, cx);
    });
    let latest: SharedString = "const newer = \"更新\";\n".into();
    syntax.update(cx, |syntax, cx| {
        syntax.highlight(latest.clone(), Some("js"), false, cx);
    });
    settle(cx, &syntax);
    syntax.read_with(cx, |syntax, _| {
        assert_eq!(
            syntax.scopes.as_ref().unwrap().source.to_string(),
            latest.to_string()
        );
        assert_eq!(syntax.scopes.as_ref().unwrap().language, "source.js");
    });
    let before = syntax.read_with(cx, |syntax, _| syntax.requests);
    // Same revisions, different resource allocation must not reuse old scopes.
    cx.update(|cx| set_readonly_resources(ResourceRegistry::bundled().unwrap(), None, None, cx));
    assert!(
        syntax
            .update(cx, |syntax, cx| syntax.highlight(
                latest.clone(),
                Some("js"),
                false,
                cx
            ))
            .is_empty()
    );
    settle(cx, &syntax);
    assert_eq!(
        syntax.read_with(cx, |syntax, _| syntax.requests),
        before + 1
    );
    let blank = syntax.update(cx, |syntax, cx| syntax.highlight(latest, None, false, cx));
    assert!(blank.is_empty());
    assert!(syntax.read_with(cx, |syntax, _| syntax.scopes.is_none()));
}

#[test]
fn dropping_owner_cancels_parser_generation_without_retaining_it() {
    let owner = ReadonlySyntax::default();
    let generation = owner.generation.clone();
    let before = generation.load(Ordering::Acquire);
    drop(owner);
    assert_ne!(generation.load(Ordering::Acquire), before);
}

#[gpui_kit::test]
fn plain_output_releases_the_parser_worker_and_restarts_it_on_demand(cx: &mut TestAppContext) {
    let registry = ResourceRegistry::bundled().unwrap();
    cx.update(|cx| set_readonly_resources(registry.clone(), None, None, cx));
    let syntax = cx.new(|_| ReadonlySyntax::default());
    let source: SharedString = "fn main() { let café = \"中文\"; }\n".into();
    syntax.update(cx, |syntax, cx| {
        syntax.highlight(source.clone(), Some("rust"), false, cx)
    });
    settle(cx, &syntax);
    assert!(syntax.read_with(cx, |syntax, _| syntax.worker.is_some()));
    assert!(syntax.read_with(cx, |syntax, _| syntax.scopes.is_some()));

    // Plain output releases the worker, so its retained parse checkpoints for
    // this document cannot outlive the highlighted presentation.
    let blank = syntax.update(cx, |syntax, cx| {
        syntax.highlight(source.clone(), None, false, cx)
    });
    assert!(blank.is_empty());
    assert!(syntax.read_with(cx, |syntax, _| syntax.worker.is_none()));
    assert!(syntax.read_with(cx, |syntax, _| syntax.key.is_none()));
    assert!(syntax.read_with(cx, |syntax, _| syntax.scopes.is_none()));
    assert!(syntax.read_with(cx, |syntax, _| syntax.palette.is_none()));

    // Re-highlighting a code leaf recreates the worker on demand.
    syntax.update(cx, |syntax, cx| {
        syntax.highlight(source.clone(), Some("rust"), false, cx)
    });
    settle(cx, &syntax);
    assert!(syntax.read_with(cx, |syntax, _| syntax.worker.is_some()));
    assert!(syntax.read_with(cx, |syntax, _| syntax.scopes.is_some()));
}
