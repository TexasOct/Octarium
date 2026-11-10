use std::sync::Arc;

use super::*;

fn appearance(default: u32, surfaces: [u32; 3]) -> Appearance {
    Appearance::new(
        rgb(default).into(),
        [
            rgb(surfaces[0]).into(),
            rgb(surfaces[1]).into(),
            rgb(surfaces[2]).into(),
            rgb(surfaces[0]).into(),
            rgb(surfaces[1]).into(),
            rgb(surfaces[2]).into(),
        ],
    )
}

#[test]
fn sgr_projects_visible_utf8_foreground_and_resets() {
    let source = "\x1b[2m时间\x1b[0m \x1b[31mERROR\x1b[39m normal \x1b[94m蓝\x1b[0m";
    let projection = project(source).unwrap();
    assert_eq!(projection.visible.as_ref(), "时间 ERROR normal 蓝");
    assert_eq!(projection.spans.len(), 3);
    assert_eq!(projection.spans[0].range, 0..6);
    assert!(projection.spans[0].style.dim);
    assert_eq!(projection.spans[1].range, 7..12);
    assert_eq!(projection.spans[1].style.foreground, Some(0x800000));
    assert_eq!(projection.spans[2].style.foreground, Some(0x0000ff));
    let colors = projection.highlights(appearance(0xeeeeee, [0; 3]));
    assert_eq!(colors[0].1.color.unwrap().a, 0.55);
    let red = colors[1].1.color.unwrap().to_rgb();
    assert!(red.r > red.g && (red.g - red.b).abs() < 0.0001);
    assert!(test_contrast(red, rgb(0)) >= 4.5);
}

#[test]
fn ansi_colors_and_dim_text_remain_readable_on_dark_and_light_surfaces() {
    // Reproduces the screenshot's dark red on the transcript pane, then the
    // inverse problem: bright yellow/white disappearing on light surfaces.
    for (default, backgrounds) in [
        (0xe3e6eb, [0x1a1d22, 0x20242a, 0x292d34]),
        (0x20242a, [0xfafbfc, 0xf0f2f5, 0xe1e4e8]),
    ] {
        for index in 0..=255 {
            let p = project(&format!("\x1b[38;5;{index}mnormal\x1b[2mdim\x1b[0m")).unwrap();
            for (_, style) in p.highlights(appearance(default, backgrounds)).iter() {
                let color = style.color.unwrap().to_rgb();
                for background in backgrounds {
                    let background = rgb(background);
                    let painted = background.blend(color);
                    assert!(
                        test_contrast(painted, background) >= 4.5 - 0.001,
                        "palette {index}, background {background:?}, painted {painted:?}"
                    );
                }
            }
        }
    }
}

fn test_contrast(a: nsh_core::color::Rgba, b: nsh_core::color::Rgba) -> f64 {
    let luminance = |color: nsh_core::color::Rgba| {
        let linear = |v: f32| {
            let v = f64::from(v);
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
    };
    let a = luminance(a);
    let b = luminance(b);
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[test]
fn extended_colors_and_unsupported_background_parameters_do_not_bleed() {
    let p = project("\x1b[38;5;196m红\x1b[38;2;1;2;3mRGB\x1b[48;2;31;2;0mBG\x1b[0mend").unwrap();
    assert_eq!(p.visible.as_ref(), "红RGBBGend");
    assert_eq!(p.spans.len(), 2);
    assert_eq!(p.spans[0].style.foreground, Some(0xff0000));
    assert_eq!(p.spans[1].style.foreground, Some(0x010203));
    assert!(!p.spans[1].style.dim);
    assert_eq!(palette(232), 0x080808);
    assert_eq!(palette(255), 0xeeeeee);
    assert_eq!(visible_text("\u{9b}32mgreen\u{9b}0m"), "green");
}

#[test]
fn hostile_and_truncated_controls_are_consumed_without_actions() {
    for source in [
        "a\x1b]52;c;clipboard\x07b",
        "a\x1b]8;;https://hostile\x1b\\b",
        "a\x1bPpayload\x1b\\b",
        "a\x1bXpayload\u{9c}b",
        "a\x1b^payload\x1b\\b",
        "a\x1b_payload\x1b\\b",
        "a\x1b[2J\x1b[10;20Hb",
        "a\0\x07\x08b",
    ] {
        assert_eq!(visible_text(source), "ab", "{source:?}");
    }
    for source in [
        "a\x1b",
        "a\x1b[31",
        "a\x1b]unterminated",
        "a\x1bPunterminated",
    ] {
        assert_eq!(visible_text(source), "a");
    }
    assert_eq!(visible_text("a\x1b[31中文"), "a中文");
    assert_eq!(visible_text("a\x1b中文"), "a中文");
    assert_eq!(visible_text("\x1b[0ma\r\nb\rc"), "a\nb\nc");
    let large = format!("\x1b[{}m安全", "1;".repeat(20_000));
    assert_eq!(visible_text(&large), "安全");
    assert!(project(&large).unwrap().spans.is_empty());
}

#[test]
fn literal_brackets_json_and_markdown_are_not_escape_sequences() {
    for source in [
        "[31mERROR[0m",
        r"\x1b[31m",
        r"\u001b[31m",
        "# **bold** [link](https://example.org)",
        r#"{"key":[31],"value":"literal"}"#,
        "a\t中\n",
        "# heading\r\n**bold**\r\n",
    ] {
        assert!(project(source).is_none(), "{source:?}");
        assert!(matches!(visible_text(source), Cow::Borrowed(_)));
    }
}

#[test]
fn cumulative_prefixes_are_utf8_safe_and_settled_state_has_no_row_bleed() {
    let source = "\x1b[31m中文\x1b]8;;hidden\x1b\\ERR\x1b[0m tail";
    for end in (0..=source.len()).filter(|end| source.is_char_boundary(*end)) {
        let prefix = &source[..end];
        let visible = visible_text(prefix);
        assert!(!visible.contains('\x1b'));
        if let Some(p) = project(prefix) {
            for span in p.spans {
                assert!(p.visible.is_char_boundary(span.range.start));
                assert!(p.visible.is_char_boundary(span.range.end));
            }
        }
    }
    let mut cache = Cache::default();
    let default = appearance(0xffffff, [0; 3]);
    for end in (0..=source.len()).filter(|end| source.is_char_boundary(*end)) {
        cache.update(source[..end].to_owned().into(), default);
    }
    assert_eq!(
        cache.projection.as_ref().unwrap().visible.as_ref(),
        "中文ERR tail"
    );
    cache.update("unrelated row".into(), default);
    assert!(cache.projection.is_none());
    assert_eq!(
        project("\x1b[2mnew\x1b[22m default").unwrap().spans[0]
            .style
            .foreground,
        None
    );
}

#[test]
fn contrast_preserves_readable_colors_and_dim_without_rewriting_palette() {
    for (default, backgrounds, readable) in [
        (0xeeeeee, [0x121418; 3], 0xff7777),
        (0x222222, [0xfafbfc; 3], 0x800000),
    ] {
        let theme = appearance(default, backgrounds);
        let original = rgb(readable).into();
        let resolved = theme.foreground(original, false).to_rgb();
        let original_rgb = rgb(readable);
        assert!((resolved.r - original_rgb.r).abs() < 0.00001);
        assert!((resolved.g - original_rgb.g).abs() < 0.00001);
        assert!((resolved.b - original_rgb.b).abs() < 0.00001);
        assert_eq!(resolved.a, 1.);
        let dim = theme.foreground(rgb(default).into(), true).to_rgb();
        assert!(
            dim.a >= 0.55 && dim.a < 1.,
            "readable dim should stay subordinate"
        );
        assert!(test_contrast(rgb(backgrounds[0]).blend(dim), rgb(backgrounds[0])) >= 4.5);
    }
    // True-color data uses the same correction as indexed and basic SGR.
    for (default, background) in [(0xeeeeee, 0x292d34), (0x222222, 0xfafbfc)] {
        let theme = appearance(default, [background; 3]);
        let projection = project("\x1b[38;2;1;2;3mRGB\x1b[2mdim\x1b[0m").unwrap();
        assert_eq!(projection.spans[0].style.foreground, Some(0x010203));
        for (_, style) in projection.highlights(theme).iter() {
            let bg = rgb(background);
            assert!(test_contrast(bg.blend(style.color.unwrap().to_rgb()), bg) >= 4.5);
        }
    }
}

#[test]
fn background_only_change_recolors_without_reparsing_or_changing_visible_bytes() {
    let mut cache = Cache::default();
    let source: SharedString = format!("\x1b[31m{}\x1b[0m", "ERROR ".repeat(32)).into();
    let dark = appearance(0xeeeeee, [0x1a1d22; 3]);
    let light = appearance(0xeeeeee, [0xfafbfc; 3]);
    let (visible, dark_colors) = cache.update(source.clone(), dark).unwrap();
    let (same, light_colors) = cache.update(source, light).unwrap();
    assert_eq!(visible.as_ptr(), same.as_ptr());
    assert_ne!(dark_colors, light_colors);
    assert_eq!(cache.parses, 1);
}

#[test]
fn cache_reuses_projection_for_equal_source_and_theme_only_repaint() {
    let mut cache = Cache::default();
    let source: SharedString = format!("\x1b[2m{}\x1b[0m", "dim ".repeat(32)).into();
    let white = appearance(0xffffff, [0; 3]);
    let (first, colors) = cache.update(source.clone(), white).unwrap();
    let (second, same_colors) = cache.update(source.clone(), white).unwrap();
    assert_eq!(first.as_ptr(), second.as_ptr());
    assert!(Arc::ptr_eq(&colors, &same_colors));
    cache.update(source.to_string().into(), white);
    let (third, dark_colors) = cache
        .update(source, appearance(0x222222, [0xffffff; 3]))
        .unwrap();
    assert_eq!(first.as_ptr(), third.as_ptr());
    assert_ne!(colors, dark_colors);
    assert_eq!(cache.parses, 1);
}
