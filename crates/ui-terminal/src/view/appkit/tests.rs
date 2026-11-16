use super::{
    draw::{PaintResources, adaptive},
    *,
};

#[test]
fn host_events_preserve_names_payloads_and_order() {
    let received = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let sink = received.clone();
    let events = Events(Box::new(move |name, value| {
        sink.borrow_mut().push((name.to_owned(), value));
    }));
    let terminal = serde_json::json!({"mount": 7, "generation": 3, "text": "中文😀"});
    let composition = serde_json::json!(false);
    events.emit("terminal", terminal.clone());
    events.emit("terminal-composition", composition.clone());
    assert_eq!(
        *received.borrow(),
        vec![
            ("terminal".to_owned(), terminal),
            ("terminal-composition".to_owned(), composition),
        ]
    );
}

#[test]
fn ime_unspecified_selection_does_not_reject_composition() {
    assert_eq!(
        composition_selection("中文😀", NSRange::new(NSNotFound as usize, 0)),
        Some(NSRange::new(4, 0))
    );
}

#[test]
fn ime_selection_is_clamped_in_utf16_units_without_overflow() {
    assert_eq!(
        composition_selection("中文😀", NSRange::new(2, 2)),
        Some(NSRange::new(2, 2))
    );
    assert_eq!(
        composition_selection("中文😀", NSRange::new(2, usize::MAX)),
        Some(NSRange::new(2, 2))
    );
    assert_eq!(
        composition_selection("中文😀", NSRange::new(99, 1)),
        Some(NSRange::new(4, 0))
    );
    assert_eq!(
        composition_selection("", NSRange::new(NSNotFound as usize, 0)),
        Some(NSRange::new(0, 0))
    );
}

#[test]
fn long_composition_is_allowed_but_remains_bounded() {
    let text = "中".repeat(4096);
    assert_eq!(
        composition_selection(&text, NSRange::new(4096, 0)),
        Some(NSRange::new(4096, 0))
    );
    let text = "a".repeat(protocol::MAX_TEXT);
    assert!(composition_selection(&text, NSRange::new(text.len(), 0)).is_some());
    assert!(composition_selection(&(text + "a"), NSRange::new(0, 0)).is_none());
}

/// Offscreen AppKit raster check: no NSApplication, window, user UI or PTY.
#[test]
fn coalesced_backgrounds_match_original_bitmap_at_scales_and_dirty_clips() {
    use objc2_app_kit::{NSBitmapImageRep, NSDeviceRGBColorSpace};

    use super::super::{
        paint,
        presentation::Theme,
        protocol::{Cell, Cursor, Ink, Selection},
    };

    fn raster(
        frame: &Frame,
        theme: Theme,
        coalesced: bool,
        scale: f64,
        partial: bool,
        geometry: u8,
    ) -> Vec<u8> {
        let bitmap = unsafe {
            // Null planes asks AppKit to own this 192×128 RGBA buffer.
            NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
                NSBitmapImageRep::alloc(), std::ptr::null_mut(), 192, 128, 8, 4, true, false,
                NSDeviceRGBColorSpace, 0, 0,
            )
        }.expect("offscreen bitmap");
        let context = NSGraphicsContext::graphicsContextWithBitmapImageRep(&bitmap).unwrap();
        NSGraphicsContext::saveGraphicsState_class();
        NSGraphicsContext::setCurrentContext(Some(&context));
        adaptive(theme.background).setFill();
        NSBezierPath::fillRect(NSRect::new(NSPoint::ZERO, NSSize::new(192.0, 128.0)));
        // Match metrics(): whole backing pixels per cell, including non-1x scale.
        let fraction = if geometry == 2 { 0.25 } else { 0.0 };
        let (width, height) = (
            (7.25 * scale).ceil() + fraction,
            (15.5 * scale).ceil() + fraction,
        );
        let inset = 12.0 * scale + if geometry == 1 { 0.25 } else { 0.0 };
        NSBezierPath::clipRect(NSRect::new(
            NSPoint::new(inset, inset),
            NSSize::new(4.0 * width, 2.0 * height),
        ));
        if partial {
            NSBezierPath::clipRect(NSRect::new(
                NSPoint::new(inset + width, inset + height / 2.0),
                NSSize::new(2.5 * width, 1.5 * height),
            ));
        }
        let fill = |line: i32, column: u16, cells: u32, rgb: [u8; 3]| {
            adaptive(rgb).setFill();
            NSBezierPath::fillRect(NSRect::new(
                NSPoint::new(
                    inset + f64::from(column) * width,
                    inset + (i64::from(line) + frame.offset as i64) as f64 * height,
                ),
                NSSize::new(f64::from(cells) * width, height),
            ));
        };
        if coalesced {
            for run in paint::backgrounds(frame, theme, paint::aligned(inset, inset, width, height))
            {
                fill(
                    run.line,
                    run.column,
                    run.end - u32::from(run.column),
                    run.rgb,
                );
            }
        } else {
            for cell in &frame.cells {
                let flags = Flags::from_bits_retain(cell.flags);
                let cells = if flags.contains(Flags::WIDE_CHAR) {
                    2
                } else {
                    1
                };
                let ink = if flags.contains(Flags::INVERSE) {
                    cell.foreground
                } else {
                    cell.background
                };
                let rgb = match ink {
                    Ink::Rgb(rgb) => rgb,
                    Ink::Indexed(index) => theme.color(usize::from(index), &frame.overrides),
                    Ink::Named(index) => theme.color(usize::from(index), &frame.overrides),
                };
                fill(cell.line, cell.column, cells, rgb);
                if frame.selection.as_ref().is_some_and(|selection| {
                    let position = (cell.line, usize::from(cell.column));
                    if selection.block {
                        (selection.start.0.min(selection.end.0)
                            ..=selection.start.0.max(selection.end.0))
                            .contains(&position.0)
                            && (selection.start.1.min(selection.end.1)
                                ..=selection.start.1.max(selection.end.1))
                                .contains(&position.1)
                    } else {
                        position >= selection.start && position <= selection.end
                    }
                }) {
                    fill(cell.line, cell.column, cells, theme.selection);
                }
            }
        }
        context.flushGraphics();
        NSGraphicsContext::restoreGraphicsState_class();
        // Buffer owned by bitmap is alive for this copy; no pointers escape.
        unsafe {
            std::slice::from_raw_parts(bitmap.bitmapData(), bitmap.bytesPerRow() as usize * 128)
        }
        .to_vec()
    }

    objc2::rc::autoreleasepool(|_| {
        let mut frame = Frame {
            mount: 1,
            sequence: 1,
            generation: 1,
            rows: 2,
            columns: 4,
            offset: 0,
            mode: 0,
            cursor: Cursor {
                line: 0,
                column: 0,
                shape: Shape::Hidden,
            },
            cells: (0..2)
                .flat_map(|line| {
                    (0..4).map(move |column| Cell {
                        line,
                        column,
                        text: "界\u{301}".into(),
                        flags: 0,
                        foreground: Ink::Rgb([20, 40, 80]),
                        background: Ink::Rgb([80, 40, 20]),
                        underline: None,
                    })
                })
                .collect(),
            selection: None,
            overrides: vec![],
        };
        frame.cells[0].flags = Flags::WIDE_CHAR.bits();
        frame.cells[1].flags = Flags::WIDE_CHAR_SPACER.bits();
        frame.cells[2].flags = Flags::INVERSE.bits();
        frame.cells[3].flags = Flags::WIDE_CHAR.bits();
        frame.cells[4].flags = Flags::HIDDEN.bits();
        frame.cells[5].flags = Flags::LEADING_WIDE_CHAR_SPACER.bits();
        // 2 offsets × 2 themes × 3 selection modes × 3 scales × 2 clips ×
        // 3 geometry modes = 216 byte-exact comparisons (432 bitmap renders).
        for offset in [0, 17] {
            frame.offset = offset;
            for (index, cell) in frame.cells.iter_mut().enumerate() {
                cell.line = (index / 4) as i32 - offset as i32;
            }
            for dark in [false, true] {
                let theme = Theme::new(dark);
                for selection in [
                    None,
                    Some(Selection {
                        start: (-(offset as i32), 0),
                        end: (1 - offset as i32, 1),
                        block: false,
                    }),
                    Some(Selection {
                        start: (1 - offset as i32, 2),
                        end: (-(offset as i32), 0),
                        block: true,
                    }),
                ] {
                    frame.selection = selection;
                    for scale in [1.0, 1.25, 2.0] {
                        for partial in [false, true] {
                            for geometry in 0..3 {
                                let original =
                                    raster(&frame, theme, false, scale, partial, geometry);
                                let coalesced =
                                    raster(&frame, theme, true, scale, partial, geometry);
                                let differences = original
                                    .iter()
                                    .zip(&coalesced)
                                    .filter(|(old, new)| old != new)
                                    .count();
                                assert_eq!(
                                    differences, 0,
                                    "offset={offset}, dark={dark}, scale={scale}, partial={partial}, geometry={geometry}"
                                );
                            }
                        }
                    }
                }
            }
        }
    });
}

#[test]
fn draw_local_native_attributes_match_uncached_colors_and_fonts() {
    objc2::rc::autoreleasepool(|_| {
        for size in [10.0, 14.0] {
            let font = NSFont::monospacedSystemFontOfSize_weight(size, 0.0);
            let mut resources = PaintResources::default();
            for rgb in [[1, 2, 3], [65, 2, 3], [0, 0, 0], [255, 255, 255]] {
                let expected: Retained<NSDictionary<NSAttributedStringKey, AnyObject>> =
                    NSDictionary::from_slices(
                        &[unsafe { NSFontAttributeName }, unsafe {
                            NSForegroundColorAttributeName
                        }],
                        &[font.as_ref(), adaptive(rgb).as_ref()],
                    );
                let first = resources.attributes(rgb, &font);
                assert!(first.isEqual(Some(&expected)));
                let first = Retained::as_ptr(first);
                for _ in 0..1920 {
                    assert_eq!(Retained::as_ptr(resources.attributes(rgb, &font)), first);
                }
                assert!(resources.color(rgb).isEqual(Some(&adaptive(rgb))));
            }
        }
    });
}
