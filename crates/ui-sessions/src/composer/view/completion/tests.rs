use std::{cell::RefCell, collections::HashMap};

use nsh_core::{
    ApproxTextEngine, Core, EventKind, EventPayload, MountItem, Points, Size, element::Root,
};

use super::*;

thread_local! {
    static ITEMS: RefCell<Option<Signal<Vec<Intent>>>> = const { RefCell::new(None) };
    static ACCEPTED: RefCell<Option<Intent>> = const { RefCell::new(None) };
}

#[component]
fn Fixture() -> impl IntoElement {
    let items = signal(
        (0..30)
            .map(|index| Intent {
                command: format!("command-{index}"),
                description: format!("Description for command {index}"),
                menu: 1,
            })
            .collect::<Vec<_>>(),
    );
    ITEMS.set(Some(items));
    view()
        .flex_col()
        .w_full()
        .child(view().label("advance menu").on_press(move || {
            items.update(|rows| {
                for row in rows {
                    row.menu += 1;
                }
            });
        }))
        .child(preview(computed(move || items.get().first().cloned())))
        .child(
            scroll()
                .w_full()
                .max_h(px(320.0))
                .child(view().flex_col().w_full().child(each(
                    move || items.get().into_iter().enumerate().collect::<Vec<_>>(),
                    |(index, intent)| (*index, intent.command.clone()),
                    move |item, _| {
                        let intent = computed(move || item.get().1);
                        option(intent)
                            .label(move || format!("row {}", intent.get().command))
                            .on_press(move || ACCEPTED.set(Some(intent.get())))
                    },
                ))),
        )
}

#[test]
fn mounted_inline_options_are_left_aligned_dense_and_retain_current_menu_claims() {
    for (width, dark) in [(320.0, false), (320.0, true), (760.0, false), (760.0, true)] {
        let mut core = Core::new(ApproxTextEngine, Size::new(Points(width), Points(600.0)));
        core.set_components(nsh_base::registry());
        core.set_content_culling(false);
        core.set_environment(Environment {
            dark,
            ..Default::default()
        });
        core.set_appearance(if dark {
            nsh_core::platform::Appearance::Dark
        } else {
            nsh_core::platform::Appearance::Light
        });
        core.mount_root(&Root::new::<Fixture>(|| ()));
        let mut labels = HashMap::new();
        let mut texts = Vec::new();
        for item in core.commit().unwrap().items {
            match item {
                MountItem::ViewProps { id, props } => {
                    if let Some(label) = props.accessibility.label {
                        labels.insert(label.to_string(), id);
                    }
                }
                MountItem::Text { id, text, .. } => texts.push((id, text.text.clone())),
                _ => {}
            }
        }
        let first = labels["row command-0"];
        let row = core.measure(first).unwrap();
        assert_eq!(row.frame.size.height.0, 32.0);
        let tenth = core.measure(labels["row command-9"]).unwrap();
        assert!((tenth.page.y.0 + 32.0 - row.page.y.0 - 320.0).abs() < 0.1);
        let command = texts
            .iter()
            .filter(|(_, text)| text == "/command-0")
            .map(|(id, _)| core.measure(*id).unwrap())
            .find(|bounds| bounds.page.y.0 >= row.page.y.0)
            .unwrap();
        let description = texts
            .iter()
            .filter(|(_, text)| text == "Description for command 0")
            .map(|(id, _)| core.measure(*id).unwrap())
            .find(|bounds| bounds.page.y.0 >= row.page.y.0)
            .unwrap();
        assert!((command.page.x.0 - row.page.x.0 - dimension::COMPLETION_OPTION_INSET).abs() < 0.1);
        assert!(description.page.x.0 >= command.page.x.0 + command.frame.size.width.0);
        assert!(
            description.page.x.0 + description.frame.size.width.0
                <= row.page.x.0 + row.frame.size.width.0 + 0.1
        );
        core.component_event(
            labels["advance menu"],
            EventKind::Press,
            &EventPayload::None,
        );
        if let Some(batch) = core.commit() {
            assert!(
                !batch
                    .items
                    .iter()
                    .any(|item| matches!(item, MountItem::Remove { id } if *id == first))
            );
        }
        core.component_event(first, EventKind::Press, &EventPayload::None);
        core.commit();
        assert_eq!(
            ACCEPTED.take().unwrap().menu(),
            2,
            "retained rows must accept the current claim"
        );
        assert!(ITEMS.take().is_some());
    }
}

#[test]
fn compact_menu_exposes_more_rows_and_respects_short_window_budget() {
    assert_eq!(menu_height(900.0), 320.0);
    assert!(menu_height(900.0) / dimension::COMPLETION_ROW_HEIGHT >= 10.0);
    assert_eq!(menu_height(400.0), 160.0);
    assert_eq!(menu_height(0.0), 72.0);
}

#[test]
fn arrow_reveal_preserves_visible_rows_and_only_scrolls_overflow() {
    assert_eq!(reveal_offset(4.0, 44.0, 0.0, 320.0), None);
    assert_eq!(reveal_offset(268.0, 44.0, 0.0, 320.0), None);
    assert_eq!(reveal_offset(312.0, 44.0, 0.0, 320.0), Some(36.0));
    assert_eq!(reveal_offset(4.0, 44.0, 36.0, 320.0), Some(4.0));
    assert_eq!(reveal_offset(4.0, 44.0, 36.0, 0.0), None);
    assert_eq!(reveal_offset(f32::NAN, 44.0, 0.0, 320.0), None);
}
