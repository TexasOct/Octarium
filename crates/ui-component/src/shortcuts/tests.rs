use std::{cell::RefCell, collections::HashSet, rc::Rc};

use gpui_kit::{
    Action as _, Context, FocusHandle, InteractiveElement as _, IntoElement, Keystroke, Render,
    TestAppContext, Window, div, test::TestWindowExt as _,
};

use super::*;

#[test]
fn platform_catalog_is_complete_parseable_conflict_free_and_drives_hints() {
    assert_eq!(DEFINITIONS.len(), Shortcut::ALL.len());
    let ids = Shortcut::ALL.iter().copied().collect::<HashSet<_>>();
    assert_eq!(ids.len(), DEFINITIONS.len());
    assert_eq!(
        DEFINITIONS
            .iter()
            .map(|definition| definition.id)
            .collect::<HashSet<_>>(),
        ids
    );
    for platform in [Platform::MacOs, Platform::Other] {
        let mut combinations = HashSet::new();
        for shortcut in Shortcut::ALL {
            assert!(!shortcut.keystrokes(platform).is_empty());
            for key in shortcut.keystrokes(platform) {
                assert!(
                    combinations.insert((shortcut.context(), *key)),
                    "duplicate {platform:?} binding {key}"
                );
                assert!(gpui_kit::Keystroke::parse(key).is_ok());
                let binding = (shortcut.definition().binding)(key, shortcut.context());
                assert_eq!(binding.keystrokes().len(), 1);
            }
        }
    }
    assert_eq!(
        Shortcut::OpenWorkspaceSearch.hint_for(Platform::MacOs),
        "⌘ K"
    );
    assert_eq!(
        Shortcut::OpenWorkspaceSearch.hint_for(Platform::Other),
        "Ctrl K"
    );
    assert_eq!(Shortcut::OpenSettings.hint_for(Platform::MacOs), "⌘ ,");
    assert_eq!(Shortcut::SaveActiveFile.hint_for(Platform::Other), "Ctrl S");
    assert_eq!(Shortcut::NewAgent.hint_for(Platform::MacOs), "⌘ N");
    assert_eq!(Shortcut::NewAgent.hint_for(Platform::Other), "Ctrl N");
    assert_eq!(Shortcut::NewTerminal.hint_for(Platform::MacOs), "⌘ Shift T");
    assert_eq!(
        Shortcut::NewTerminal.hint_for(Platform::Other),
        "Ctrl Shift T"
    );
    assert_eq!(
        Shortcut::OpenSubagents.hint_for(Platform::MacOs),
        "⌘ Shift A"
    );
    assert_eq!(
        Shortcut::OpenSubagents.hint_for(Platform::Other),
        "Ctrl Shift A"
    );
    assert_eq!(
        Shortcut::SelectAllRetainedText.context(),
        Some(RETAINED_TEXT_CONTEXT)
    );
    assert_eq!(Shortcut::TerminalCopy.context(), Some(TERMINAL_CONTEXT));
    assert_eq!(Shortcut::TreeConfirm.context(), Some("Tree"));
}

#[test]
fn action_names_and_feature_reexports_stay_keymap_compatible() {
    assert_eq!(OpenSettings::name_for_type(), "settings::OpenSettings");
    assert_eq!(
        OpenWorkspaceSearch::name_for_type(),
        "workspace_navigation::OpenWorkspaceSearch"
    );
    assert_eq!(
        SaveActiveFile::name_for_type(),
        "file_editor::SaveActiveFile"
    );
    let copy =
        (Shortcut::TerminalCopy.definition().binding)("ctrl-shift-c", Some(TERMINAL_CONTEXT));
    assert_eq!(
        copy.match_keystrokes(&[Keystroke::parse("ctrl-shift-c").unwrap()]),
        Some(false)
    );
    assert_eq!(
        copy.match_keystrokes(&[Keystroke::parse("ctrl-c").unwrap()]),
        None
    );
}

#[gpui_kit::test]
fn initialization_is_once_per_app(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        let before = cx.key_bindings().borrow().bindings().len();
        init(cx);
        let installed = cx.key_bindings().borrow().bindings().len();
        assert_eq!(
            installed - before,
            DEFINITIONS
                .iter()
                .map(|definition| definition.id.keystrokes(Platform::current()).len())
                .sum::<usize>()
        );
        for _ in 0..3 {
            init(cx);
        }
        assert_eq!(cx.key_bindings().borrow().bindings().len(), installed);
    });
}

struct Harness {
    focus: FocusHandle,
    context: Option<&'static str>,
    observed: Rc<RefCell<Vec<Shortcut>>>,
}
impl Render for Harness {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = div()
            .id("shortcut-host")
            .track_focus(&self.focus)
            .on_action(cx.listener(|view, _: &OpenSettings, _, _| {
                view.observed.borrow_mut().push(Shortcut::OpenSettings)
            }))
            .on_action(cx.listener(|view, _: &OpenWorkspaceSearch, _, _| {
                view.observed
                    .borrow_mut()
                    .push(Shortcut::OpenWorkspaceSearch)
            }))
            .on_action(cx.listener(|view, _: &NewAgent, _, _| {
                view.observed.borrow_mut().push(Shortcut::NewAgent)
            }))
            .on_action(cx.listener(|view, _: &NewTerminal, _, _| {
                view.observed.borrow_mut().push(Shortcut::NewTerminal)
            }))
            .on_action(cx.listener(|view, _: &OpenSubagents, _, _| {
                view.observed.borrow_mut().push(Shortcut::OpenSubagents)
            }))
            .on_action(cx.listener(|view, _: &SaveActiveFile, _, _| {
                view.observed.borrow_mut().push(Shortcut::SaveActiveFile)
            }))
            .on_action(
                cx.listener(|view, _: &gpui_kit::base::input::SelectAll, _, _| {
                    view.observed
                        .borrow_mut()
                        .push(Shortcut::SelectAllRetainedText)
                }),
            )
            .on_action(cx.listener(|view, _: &TerminalCopy, _, _| {
                view.observed.borrow_mut().push(Shortcut::TerminalCopy)
            }))
            .on_action(cx.listener(|view, _: &TerminalPaste, _, _| {
                view.observed.borrow_mut().push(Shortcut::TerminalPaste)
            }))
            .on_action(
                cx.listener(|view, _: &gpui_kit::base::actions::Confirm, _, _| {
                    view.observed.borrow_mut().push(Shortcut::TreeConfirm)
                }),
            );
        if let Some(context) = self.context {
            root.key_context(context)
        } else {
            root
        }
    }
}

#[gpui_kit::test]
fn real_key_dispatch_reaches_features_only_in_declared_context(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        init(cx);
    });
    let observed = Rc::new(RefCell::new(Vec::new()));
    let sink = observed.clone();
    let (view, cx) = cx.add_window_view(move |_, cx| Harness {
        focus: cx.focus_handle(),
        context: None,
        observed: sink,
    });
    for shortcut in [
        Shortcut::OpenSettings,
        Shortcut::OpenWorkspaceSearch,
        Shortcut::NewAgent,
        Shortcut::NewTerminal,
        Shortcut::OpenSubagents,
        Shortcut::SaveActiveFile,
        Shortcut::SelectAllRetainedText,
        Shortcut::TerminalCopy,
        Shortcut::TerminalPaste,
        Shortcut::TreeConfirm,
    ] {
        view.update_in(cx, |view, window, cx| {
            view.context = shortcut.context();
            view.focus.focus(window, cx);
            cx.notify();
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.press(shortcut.keystrokes(Platform::current())[0], cx);
        });
        assert_eq!(observed.borrow().last(), Some(&shortcut));
    }
    let count = observed.borrow().len();
    view.update_in(cx, |view, window, cx| {
        view.context = None;
        view.focus.focus(window, cx);
        cx.notify();
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.press(
            Shortcut::TerminalCopy.keystrokes(Platform::current())[0],
            cx,
        );
    });
    assert_eq!(
        observed.borrow().len(),
        count,
        "terminal clipboard must not capture outside terminal"
    );
}

#[test]
fn declared_scoped_commands_own_their_strokes_before_widget_encoding() {
    for shortcut in Shortcut::ALL {
        let Some(context) = shortcut.context() else {
            continue;
        };
        for keystroke in shortcut.declared(Platform::current()) {
            assert_eq!(
                command_in(context, &keystroke),
                Some(*shortcut),
                "{shortcut:?} must keep {keystroke:?} on the keymap path in {context}"
            );
        }
    }
    // Global application commands also bypass raw PTY encoding.
    for shortcut in Shortcut::ALL
        .iter()
        .filter(|shortcut| shortcut.context().is_none())
    {
        for keystroke in shortcut.declared(Platform::current()) {
            assert_eq!(command_in(TERMINAL_CONTEXT, &keystroke), Some(*shortcut));
        }
    }
    // Ordinary PTY keys stay terminal input.
    for key in ["ctrl-c", "ctrl-v", "ctrl-d", "tab", "shift-tab", "escape"] {
        assert_eq!(
            command_in(TERMINAL_CONTEXT, &Keystroke::parse(key).unwrap()),
            None,
            "{key} stays terminal input"
        );
    }
    assert_eq!(
        command_in(RETAINED_TEXT_CONTEXT, &Keystroke::parse("tab").unwrap()),
        None
    );
}
