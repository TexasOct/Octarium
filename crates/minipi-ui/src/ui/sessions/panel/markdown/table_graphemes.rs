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
fn production_moderate_table_keeps_its_last_code_column_reachable(cx: &mut TestAppContext) {
    let source = "|description|`LAST_COLUMN`|\n|---|---|\n|`x` medium prose must wrap inside the column width|`LAST_COLUMN`|\n";
    verify_source(cx, source, "moderate-column", 3..=3);
}

#[gpui_kit::test]
fn production_moderate_code_sentence_stays_reachable(cx: &mut TestAppContext) {
    let source = "|description|`LAST_COLUMN`|\n|---|---|\n|`medium prose has to wrap inside the available column width`|data|\n";
    verify_source(cx, source, "code-sentence", 2..=usize::MAX);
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
            cx.simulate_event(gpui_kit::ScrollWheelEvent {
                position,
                delta: gpui_kit::ScrollDelta::Pixels(point(px(-100_000.), px(0.))),
                touch_phase: gpui_kit::TouchPhase::Moved,
                ..Default::default()
            });
            draw(cx);
            cx.update(|window, cx| {
                if case == "code-sentence" {
                    let mut columns = window
                        .painted_quads()
                        .into_iter()
                        .filter(|quad| {
                            quad.border_widths.right.0 > 0.
                                && quad.border_widths.left.0 == 0.
                                && quad.border_widths.top.0 == 0.
                                && quad.border_widths.bottom.0 == 0.
                        })
                        .map(|quad| {
                            (
                                quad.bounds.left().0,
                                quad.bounds.right().0,
                                quad.bounds.top().0,
                                quad.bounds.bottom().0,
                            )
                        })
                        .collect::<Vec<_>>();
                    // Border painting emits several primitives for each cell.
                    // Retain vertical bounds so aligned rows stay distinct.
                    columns.dedup();
                    assert_eq!(
                        columns.len(),
                        2,
                        "both first-column cells must paint: {columns:?}"
                    );
                    let tolerance = window.scale_factor() * 0.5;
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
