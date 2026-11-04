use super::*;

#[gpui_kit::test]
fn production_mixed_table_keeps_a_wide_code_grapheme_reachable(cx: &mut TestAppContext) {
    let source = format!(
        "|description|`👨‍👩‍👧‍👦`|data|\n|---|---|---|\n|{}|family|data|\n",
        "long descriptions must wrap inside their column ".repeat(60)
    );
    verify_source(cx, &source, "grapheme-column", 1..=1);
}

#[gpui_kit::test]
fn production_moderate_table_reachability_cases(cx: &mut TestAppContext) {
    for (label, source_label, source, range) in [
        (
            "last code column",
            "moderate-column",
            "|description|`LAST_COLUMN`|\n|---|---|\n|`x` medium prose must wrap inside the column width|`LAST_COLUMN`|\n",
            3..=3,
        ),
        (
            "code sentence",
            "code-sentence",
            "|description|`LAST_COLUMN`|\n|---|---|\n|`medium prose has to wrap inside the available column width`|data|\n",
            2..=usize::MAX,
        ),
    ] {
        eprintln!("moderate table case: {label}");
        verify_source(cx, source, source_label, range);
    }
}

fn verify_source(
    cx: &mut TestAppContext,
    source: &str,
    case: &str,
    expected_chips: std::ops::RangeInclusive<usize>,
) {
    let (harness, cx) = setup(cx, source, 400.);
    production(&harness, cx);
    for appearance in [
        crate::theme::AppearancePreference::Light,
        crate::theme::AppearancePreference::Dark,
    ] {
        cx.update(|window, cx| {
            crate::theme::apply_theme(crate::theme::ThemePreset::Teal, appearance, window, cx)
        });
        for width in [360.5, 400., 470.25, 880.] {
            cx.simulate_resize(gpui_kit::size(px(width), px(900.)));
            harness.update(cx, |harness, cx| {
                harness.width = width;
                harness.production_id = format!("{case}-{appearance:?}-{width}");
                cx.notify();
            });
            draw(cx);
            let position = cx.update(|window, _| window.find("document-a").bounds().center());
            cx.simulate_mouse_move(position, None, gpui_kit::Modifiers::default());
            cx.simulate_event(gpui_kit::ScrollEvent {
                position,
                delta: gpui_kit::ScrollDelta::Pixels(point(px(-100_000.), px(0.))),
                touch_phase: gpui_kit::TouchPhase::Moved,
                ..Default::default()
            });
            draw(cx);
            cx.update(|window, cx| {
                if case == "code-sentence" {
                    let text_background =
                        gpui_kit::Background::from(gpui_kit::rgb(TEXT_BACKGROUND));
                    let code_background = gpui_kit::Background::from(
                        crate::theme::MaterialTokens::current(cx).surface_container_low,
                    );
                    // Each cell clips its real text/chips to its own bounds.
                    // Observe that geometry instead of requiring vertical rules.
                    let mut columns = window
                        .painted_quads()
                        .into_iter()
                        .filter(|quad| {
                            quad.background == text_background || quad.background == code_background
                        })
                        .map(|quad| {
                            let bounds = quad.content_mask.bounds;
                            (
                                bounds.left().0,
                                bounds.right().0,
                                bounds.top().0,
                                bounds.bottom().0,
                            )
                        })
                        .collect::<Vec<_>>();
                    columns.sort_by(|a, b| {
                        a.2.total_cmp(&b.2)
                            .then(a.0.total_cmp(&b.0))
                            .then(a.1.total_cmp(&b.1))
                            .then(a.3.total_cmp(&b.3))
                    });
                    columns.dedup();
                    let left = columns
                        .iter()
                        .map(|column| column.0)
                        .min_by(f32::total_cmp)
                        .expect("table text must paint inside a cell");
                    let tolerance = window.scale_factor() * 0.5;
                    columns.retain(|column| (column.0 - left).abs() <= tolerance);
                    assert_eq!(
                        columns.len(),
                        2,
                        "both first-column cells must paint: {columns:?}"
                    );
                    assert!(
                        (columns[0].0 - columns[1].0).abs() <= tolerance
                            && (columns[0].1 - columns[1].1).abs() <= tolerance,
                        "{appearance:?}/{width}: header and body columns must align: {columns:?}"
                    );
                }
                let background = gpui_kit::Background::from(
                    crate::theme::MaterialTokens::current(cx).surface_container_low,
                );
                let chips = window
                    .painted_quads()
                    .into_iter()
                    .filter(|quad| quad.background == background)
                    .collect::<Vec<_>>();
                assert!(
                    expected_chips.contains(&chips.len()),
                    "{case}/{appearance:?}/{width}: all code chips must remain reachable: {}",
                    chips.len()
                );
                assert!(
                    chips.iter().all(|quad| {
                        quad.bounds.left() >= quad.content_mask.bounds.left()
                            && quad.bounds.right() <= quad.content_mask.bounds.right()
                            && quad.bounds.top() >= quad.content_mask.bounds.top()
                            && quad.bounds.bottom() <= quad.content_mask.bounds.bottom()
                    }),
                    "{case}/{appearance:?}/{width}: code must remain complete: {chips:?}"
                );
            });
            assert_eq!(copy_production_at(point(px(12.), px(10.)), cx), source);
        }
    }
}
