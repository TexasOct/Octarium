use super::{DocumentUpdates, OBSERVATIONS, Observation};
use gpui_kit::base::markdown_ast::Node;
use gpui_kit::base::{SelectionFormat, TextView, TextViewState};
use gpui_kit::component::StyledExt as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, SharedString, Styled as _, TestAppContext, TestSupportExt as _, VisualTestContext,
    Window, div, point, px,
};
use std::{cell::RefCell, rc::Rc, sync::Arc};

#[test]
fn stable_and_equal_buffers_skip_definition_work() {
    let source = SharedString::from("[中文][r]\r\n\r\n[r]: https://one.example\r\n");
    let mut updates = DocumentUpdates::new(source.clone());
    let identity = updates.definitions.clone();
    for _ in 0..8 {
        let update = updates.update(source.clone());
        assert!(!update.compared && !update.changed);
    }
    let equal = SharedString::from(source.to_string());
    assert_ne!(source.as_ptr(), equal.as_ptr());
    let update = updates.update(equal.clone());
    assert!(update.compared && !update.changed);
    assert!(!updates.update(equal.clone()).compared);
    assert_eq!(updates.source.as_ptr(), equal.as_ptr());
    assert_eq!(updates.definition_parses, 1);
    assert_eq!(updates.source_updates, 0);
    assert_eq!(updates.definition_revision, 0);
    assert!(Arc::ptr_eq(&identity, &updates.definitions));
}

#[test]
fn cumulative_definitions_complete_change_and_retire_exactly() {
    let initial = "[中文][r]\r\n\r\n[r]: <https://one.example";
    let mut updates = DocumentUpdates::new(initial.into());
    let identity = updates.definitions.clone();
    assert_eq!(updates.definitions.lock().unwrap().values().count(), 0);
    let complete = format!("{initial}>\r\n");
    assert!(updates.update(complete.clone().into()).changed);
    let first = updates.definitions.lock().unwrap().clone();
    assert_eq!(first.values().next().unwrap(), "[r]: <https://one.example>");
    assert_eq!(updates.definition_revision, 1);
    let appended = format!("{complete}\r\nnew [中文][r]");
    updates.update(appended.clone().into());
    assert_eq!(*updates.definitions.lock().unwrap(), first);
    assert_eq!(updates.definition_revision, 1);
    let changed = appended.replace("one.example", "two.example");
    updates.update(changed.clone().into());
    assert_eq!(updates.definition_revision, 2);
    assert!(
        updates
            .definitions
            .lock()
            .unwrap()
            .values()
            .next()
            .unwrap()
            .contains("two.example")
    );
    updates.update("[中文][r]".into());
    assert_eq!(updates.definitions.lock().unwrap().values().count(), 0);
    assert_eq!(updates.definition_revision, 3);
    assert_eq!(updates.definition_parses, 5);
    assert!(Arc::ptr_eq(&identity, &updates.definitions));
}

#[test]
fn complete_source_parser_sees_new_reference_nodes() {
    fn references(node: &Node) -> usize {
        usize::from(matches!(node, Node::LinkReference(_)))
            + node
                .children()
                .map_or(0, |children| children.iter().map(references).sum())
    }
    let initial = "[old][r]\n\n[r]: https://target.example\n\ncommitted paragraph";
    let mut updates = DocumentUpdates::new(initial.into());
    let append = "\n\nnew [中文][r]";
    let complete = format!("{initial}{append}");
    updates.update(complete.clone().into());
    assert_eq!(updates.source.as_ref(), complete);
    assert_eq!(
        references(
            &::markdown::to_mdast(&updates.source, &::markdown::ParseOptions::gfm()).unwrap()
        ),
        2
    );
    assert_eq!(
        references(&::markdown::to_mdast(append, &::markdown::ParseOptions::gfm()).unwrap()),
        0
    );
}

struct Host {
    source: SharedString,
    width: f32,
    fresh: bool,
    managed_plain: Option<Entity<TextViewState>>,
    literal: bool,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = crate::theme::MaterialTokens::current(cx);
        let live = if let Some(state) = &self.managed_plain {
            div()
                .id("update-live")
                .test_support()
                .w_full()
                .min_w_0()
                .capture_action(super::super::copy_selection)
                .child(
                    super::super::rich_text(
                        TextView::new(state),
                        &tokens,
                        "Menlo".into(),
                        super::super::definitions(&self.source),
                    )
                    .selection_format(SelectionFormat::Plain),
                )
                .into_any_element()
        } else if self.literal {
            super::super::render_literal("update-live", &self.source, &tokens, "Menlo".into())
                .into_any_element()
        } else {
            super::super::render_shared("update-live", self.source.clone(), &tokens, "Menlo".into())
                .into_any_element()
        };
        div()
            .id("update-host")
            .test_support()
            .v_flex()
            .w(px(self.width))
            .min_w_0()
            .child(live)
            .children(self.fresh.then(|| {
                super::super::render_shared(
                    "update-fresh",
                    self.source.clone(),
                    &tokens,
                    "Menlo".into(),
                )
            }))
    }
}

fn draw(cx: &mut VisualTestContext) {
    super::super::references::tests::clear_painted();
    cx.run_until_parked();
    for _ in 0..4 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}

fn setup<'a>(
    cx: &'a mut TestAppContext,
    source: &str,
) -> (Entity<Host>, &'a mut VisualTestContext) {
    crate::ui::test_support::app::init_themed_app(cx);
    let captured = Rc::new(RefCell::new(None));
    let capture = captured.clone();
    let source = SharedString::from(source);
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let host = cx.new(|_| Host {
            source,
            width: 400.,
            fresh: false,
            managed_plain: None,
            literal: false,
        });
        *capture.borrow_mut() = Some(host.clone());
        gpui_kit::component::Root::new(host, window, cx)
    });
    draw(cx);
    let host = captured.borrow_mut().take().unwrap();
    (host, cx)
}

fn replace(host: &Entity<Host>, source: &str, cx: &mut VisualTestContext) {
    host.update(cx, |host, cx| {
        host.source = SharedString::from(source);
        if let Some(state) = &host.managed_plain {
            state.update(cx, |state, cx| state.set_text(source, cx));
        }
        cx.notify();
    });
    draw(cx);
}

fn observation() -> Observation {
    OBSERVATIONS
        .lock()
        .unwrap()
        .get("update-live")
        .unwrap()
        .clone()
}

fn copy_all(id: &str, cx: &mut VisualTestContext) -> String {
    let bounds = cx.update(|window, _| window.find(id.to_owned()).bounds());
    cx.simulate_click(
        bounds.origin + point(px(2.), px(10.)),
        gpui_kit::Modifiers::default(),
    );
    draw(cx);
    cx.simulate_keystrokes("cmd-a");
    draw(cx);
    cx.simulate_keystrokes("cmd-c");
    cx.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap())
}

fn click_heading(id: &str, index: usize, cx: &mut VisualTestContext) {
    let bounds = cx.update(|window, _| {
        window
            .within(id.to_owned())
            .find(format!("{id}-markdown-{index}"))
            .bounds()
    });
    assert!(bounds.size.width > px(20.) && bounds.size.height > px(0.));
    cx.update(|_, cx| cx.open_url("https://sentinel.invalid"));
    cx.simulate_click(
        bounds.origin + point(px(12.), px(10.)),
        gpui_kit::Modifiers::default(),
    );
    draw(cx);
}

fn reference_bounds(label: &str, cx: &mut VisualTestContext) -> gpui_kit::Bounds<gpui_kit::Pixels> {
    let matches = super::super::references::tests::label_bounds(label);
    assert_eq!(matches.len(), 1, "one painted reference label {label}");
    let bounds = matches[0];
    cx.update(|window, _| {
        assert!(bounds.size.width > px(0.) && bounds.size.height > px(0.));
        assert!(bounds.intersects(&gpui_kit::Bounds::new(
            point(px(0.), px(0.)),
            window.viewport_size()
        )));
    });
    bounds
}

#[gpui_kit::test]
fn production_new_paragraph_reference_activates_and_range_copy_keeps_source(
    cx: &mut TestAppContext,
) {
    let initial = "start 中文 [old][r] tail\n\n[r]: https://paragraph.example\n\ncommitted";
    let (host, cx) = setup(cx, initial);
    let appended = format!("{initial}\n\nnew 😀 [new][r] end");
    replace(&host, &appended, cx);
    let bounds = reference_bounds("new", cx);
    cx.update(|_, cx| cx.open_url("https://sentinel.invalid"));
    cx.simulate_click(bounds.center(), gpui_kit::Modifiers::default());
    draw(cx);
    assert_eq!(
        cx.opened_url(),
        Some("https://paragraph.example".to_owned())
    );
    // Cross the actual object's painted bounds through the selection handlers.
    // The selected reference represents its original bracket syntax in Source Copy.
    let start = point(bounds.left() - px(1.), bounds.center().y);
    let end = point(bounds.right() + px(1.), bounds.center().y);
    cx.simulate_mouse_down(
        start,
        gpui_kit::MouseButton::Left,
        gpui_kit::Modifiers::default(),
    );
    cx.simulate_mouse_move(
        end,
        Some(gpui_kit::MouseButton::Left),
        gpui_kit::Modifiers::default(),
    );
    cx.simulate_mouse_up(
        end,
        gpui_kit::MouseButton::Left,
        gpui_kit::Modifiers::default(),
    );
    draw(cx);
    cx.simulate_keystrokes("cmd-c");
    let copied = cx.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap());
    assert_eq!(copied, "[new][r]");
    assert_eq!(copy_all("update-live", cx), appended);
}

#[gpui_kit::test]
fn production_cumulative_updates_copy_source_and_keep_identity(cx: &mut TestAppContext) {
    let initial = "中文 committed\r\n\r\n## [old][r]\r\n\r\n[r]: <https://old.example>";
    let (host, cx) = setup(cx, initial);
    let before = observation();
    let appended = format!("{initial}\r\n\r\n## [new 😀][r]");
    replace(&host, &appended, cx);
    let after = observation();
    assert_eq!(before.view, after.view);
    assert_eq!(before.definitions, after.definitions);
    assert_eq!(after.source_updates, before.source_updates + 1);
    assert_eq!(after.definition_parses, before.definition_parses + 1);
    assert_eq!(after.definition_revision, before.definition_revision);
    assert_eq!(copy_all("update-live", cx), appended);
    host.update(cx, |host, cx| {
        host.width = 800.;
        cx.notify();
    });
    draw(cx);
    for _ in 0..8 {
        draw(cx);
    }
    assert_eq!(observation(), after);
    replace(&host, &appended, cx);
    let equal = observation();
    assert_eq!(equal.source_updates, after.source_updates);
    assert_eq!(equal.definition_parses, after.definition_parses);
    assert_eq!(equal.parser_visits, after.parser_visits);
    assert_ne!(equal.source, after.source);
    draw(cx);
    assert_eq!(observation(), equal);
}

#[gpui_kit::test]
fn production_appended_links_changed_targets_and_fresh_mount_match(cx: &mut TestAppContext) {
    let initial = "## [old][r]\n\n[r]: https://old.example\n\ncommitted";
    let (host, cx) = setup(cx, initial);
    click_heading("update-live", 0, cx);
    assert_eq!(
        cx.opened_url(),
        Some("https://old.example".to_owned()),
        "old reference before append"
    );
    let appended = format!("{initial}\n\n## [new][r]");
    replace(&host, &appended, cx);
    click_heading("update-live", 3, cx);
    assert_eq!(
        cx.opened_url(),
        Some("https://old.example".to_owned()),
        "new reference after cumulative append"
    );
    let changed = appended.replace("old.example", "changed.example");
    replace(&host, &changed, cx);
    for index in [0, 3] {
        click_heading("update-live", index, cx);
        assert_eq!(cx.opened_url(), Some("https://changed.example".to_owned()));
    }
    assert_eq!(copy_all("update-live", cx), changed);
    host.update(cx, |host, cx| {
        host.fresh = true;
        cx.notify();
    });
    draw(cx);
    click_heading("update-fresh", 3, cx);
    assert_eq!(cx.opened_url(), Some("https://changed.example".to_owned()));
    assert_eq!(copy_all("update-fresh", cx), changed);
}

#[gpui_kit::test]
fn production_incomplete_definition_completes_without_remount(cx: &mut TestAppContext) {
    let initial = "## [中文][r]\n\n[r]: <https://complete.example";
    let (host, cx) = setup(cx, initial);
    let before = observation();
    assert_eq!(copy_all("update-live", cx), initial);
    let complete = format!("{initial}>\n");
    replace(&host, &complete, cx);
    assert_eq!(observation().view, before.view);
    assert_eq!(
        observation().definition_revision,
        before.definition_revision + 1
    );
    click_heading("update-live", 0, cx);
    assert_eq!(cx.opened_url(), Some("https://complete.example".to_owned()));
    assert_eq!(copy_all("update-live", cx), complete);
}

#[gpui_kit::test]
fn configured_plain_copy_after_cumulative_updates_uses_new_labels_and_exact_ranges(
    cx: &mut TestAppContext,
) {
    let initial = "prefix 中文 [old][r] tail\r\n\r\n[r]: https://plain.example\r\n\r\ncommitted";
    let (host, cx) = setup(cx, initial);
    let state = host.update(cx, |host, cx| {
        let state = cx.new(|cx| TextViewState::markdown(&host.source, cx));
        host.managed_plain = Some(state.clone());
        cx.notify();
        state
    });
    draw(cx);
    let retained_id = state.entity_id();
    let appended = format!("{initial}\r\n\r\nnew 😀 [**new** `code`][r] end");
    replace(&host, &appended, cx);
    assert_eq!(
        host.read_with(cx, |h, _| h.managed_plain.as_ref().unwrap().entity_id()),
        retained_id
    );
    assert_eq!(
        copy_all("update-live", cx),
        "prefix 中文 old tail\ncommitted\nnew 😀 new code end\n"
    );
    let bounds = reference_bounds("new code", cx);
    let start = point(bounds.left() - px(1.), bounds.center().y);
    let end = point(bounds.right() + px(1.), bounds.center().y);
    cx.update(|window, cx| window.drag(start, end, cx));
    draw(cx);
    cx.simulate_keystrokes("cmd-c");
    assert_eq!(
        cx.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap()),
        "new code\n"
    );
    let updated = appended.replace("plain.example", "updated.example");
    replace(&host, &updated, cx);
    let bounds = reference_bounds("new code", cx);
    cx.update(|_, cx| cx.open_url("https://sentinel.invalid"));
    cx.simulate_click(bounds.center(), gpui_kit::Modifiers::default());
    draw(cx);
    assert_eq!(cx.opened_url(), Some("https://updated.example".to_owned()));
    assert_eq!(
        copy_all("update-live", cx),
        "prefix 中文 old tail\ncommitted\nnew 😀 new code end\n"
    );
}

#[gpui_kit::test]
fn definition_and_literal_mode_changes_invalidate_parser_independently(cx: &mut TestAppContext) {
    let initial = "## [old][r]\n\n[r]: https://old.example";
    let (host, cx) = setup(cx, initial);
    let before = observation();
    let changed = "## [new][r]\n\n[r]: https://new.example";
    host.update(cx, |host, cx| {
        host.source = changed.into();
        host.literal = true;
        cx.notify();
    });
    draw(cx);
    assert_eq!(observation().view, before.view);
    assert_eq!(
        observation().definition_revision,
        before.definition_revision + 1
    );
    assert!(
        cx.update(|window, _| window.try_find("update-live-markdown-0").is_none()),
        "literal mode must retire the parsed heading even when the definitions change in the same frame"
    );
    assert_eq!(copy_all("update-live", cx), changed);
    host.update(cx, |host, cx| {
        host.literal = false;
        cx.notify();
    });
    draw(cx);
    click_heading("update-live", 0, cx);
    assert_eq!(cx.opened_url(), Some("https://new.example".to_owned()));
    assert_eq!(observation().view, before.view);
    assert_eq!(copy_all("update-live", cx), changed);
}
