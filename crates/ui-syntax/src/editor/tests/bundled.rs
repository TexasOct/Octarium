use std::{cell::RefCell, rc::Rc, sync::Arc, time::Duration};

use gpui_kit::{
    AppContext, EntityInputHandler, Focusable, TestAppContext,
    base::input::EditorState,
    test::{TestAppContextExt, TestWindowExt},
};

use crate::{EditorSyntax, ResourceRegistry, SyntaxAppearance};

#[gpui_kit::test]
async fn catppuccin_choices_recolor_same_editor_without_parse_or_text_change(
    cx: &mut TestAppContext,
) {
    let source = "// 中文\nfn main() { let name = \"🎉\"; }\n";
    let control = EditorSyntax::new(
        ResourceRegistry::bundled().unwrap(),
        "/bundle-fixture/main.rs".into(),
        "source.rust".into(),
        SyntaxAppearance::default(),
    );
    let slot = Rc::new(RefCell::new(None));
    cx.update(gpui_kit::init);
    let (_, cx) = cx.add_window_view(|window, cx| {
        let editor = cx.new(|cx| {
            let mut editor = EditorState::new(window, cx)
                .language("source.rust")
                .default_value(source);
            editor.set_highlighter_factory(control.factory(), cx);
            editor
        });
        *slot.borrow_mut() = Some(editor.clone());
        let host = cx.new(|_| super::EditorHost { editor });
        gpui_kit::component::Root::new(host, window, cx)
    });
    let editor = slot.borrow().as_ref().unwrap().clone();
    cx.update(|window, cx| {
        window.render_frame(cx);
        editor.read(cx).focus_handle(cx).focus(window, cx);
    });
    let handle = gpui_kit::VisualContext::window_handle(cx);
    cx.wait_for(handle, Duration::from_secs(10), |_, _| {
        control.cache().is_some()
    })
    .await;
    cx.simulate_keystrokes("cmd-a");
    let edited = "// edited 中文\nfn main() { let name = \"🎉\"; }\n";
    editor.update_in(cx, |editor, window, cx| {
        editor.replace_text_in_range(None, edited, window, cx);
    });
    cx.wait_for(handle, Duration::from_secs(10), |_, _| {
        control.cache().is_some_and(|cache| cache.source == edited)
    })
    .await;
    cx.simulate_keystrokes("cmd-a");
    let cache = control.cache().unwrap();
    let state = editor.read_with(cx, |editor, _| {
        (
            editor.text().to_string(),
            editor.selected_range(),
            editor.cursor(),
            editor.scroll_offset(),
        )
    });
    let mut previous = control.style_runs(&(0..edited.len()));
    for dark in [true, false, true] {
        editor.update_in(cx, |editor, window, cx| {
            control.refresh(
                SyntaxAppearance {
                    dark,
                    light_theme: Some("builtin:Catppuccin Latte".into()),
                    dark_theme: Some("builtin:Catppuccin Mocha".into()),
                },
                editor,
                window,
                cx,
            );
        });
        cx.update(|window, cx| window.render_frame(cx));
        let styles = control.style_runs(&(0..edited.len()));
        assert_ne!(styles, previous);
        previous = styles;
        assert!(Arc::ptr_eq(&cache, &control.cache().unwrap()));
        assert_eq!(
            editor.read_with(cx, |editor, _| (
                editor.text().to_string(),
                editor.selected_range(),
                editor.cursor(),
                editor.scroll_offset()
            )),
            state
        );
    }
    cx.simulate_keystrokes("cmd-z");
    assert_eq!(
        editor.read_with(cx, |editor, _| editor.text().to_string()),
        source
    );
}
