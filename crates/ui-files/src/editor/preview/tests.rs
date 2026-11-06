use super::*;
#[gpui_kit::test]
fn material_rasters_and_density(cx: &mut gpui_kit::TestAppContext) {
    use gpui_kit::component::{Theme as UiTheme, ThemeMode, ThemeRegistry};
    use octarium_ui_theme::{ThemePreset, ThemePresetExt, register_themes};
    cx.update(gpui_kit::init);
    let sources = [
        "flowchart TD\n A[你好，预览] --> B[World]",
        "sequenceDiagram\n Alice->>Bob: 中文消息\n Note over Alice,Bob: Review note\n activate Bob\n Bob-->>Alice: Done\n deactivate Bob",
        "classDiagram\n class Animal {\n +String name\n +move(distance) bool\n }\n Animal <|-- Duck",
        "stateDiagram-v2\n [*] --> Ready\n Ready --> Running: 开始\n Running --> [*]",
        "erDiagram\n CUSTOMER ||--o{ ORDER : places\n CUSTOMER {\n string international_customer_identifier PK\n string display_name\n }",
    ];
    let themes = cx.update(|cx| {
        register_themes(cx);
        let mut themes = Vec::new();
        for preset in [ThemePreset::Teal, ThemePreset::Rose] {
            for mode in [ThemeMode::Light, ThemeMode::Dark] {
                let name = if mode == ThemeMode::Dark {
                    preset.dark_theme_name()
                } else {
                    preset.light_theme_name()
                };
                let config = ThemeRegistry::global(cx)
                    .themes()
                    .get(name.as_str())
                    .unwrap()
                    .clone();
                let ui = UiTheme::global_mut(cx);
                if mode == ThemeMode::Dark {
                    ui.dark_theme = config;
                } else {
                    ui.light_theme = config;
                }
                UiTheme::change(mode, None, cx);
                let tokens = MaterialTokens::current(cx);
                let theme = diagram_theme(tokens, &fonts::family(FontTarget::Ui, cx));
                println!(
                    "UI font snapshot: {:?}; SVG chain: {}",
                    fonts::family(FontTarget::Ui, cx),
                    theme.font_family
                );
                let luminance = |hex: &str| {
                    let channel = |ix| {
                        let v = u8::from_str_radix(&hex[ix..ix + 2], 16).unwrap() as f32 / 255.;
                        if v <= 0.04045 {
                            v / 12.92
                        } else {
                            ((v + 0.055) / 1.055).powf(2.4)
                        }
                    };
                    0.2126 * channel(1) + 0.7152 * channel(3) + 0.0722 * channel(5)
                };
                let a = luminance(&theme.primary_text_color);
                let b = luminance(&theme.sequence_note_fill);
                let contrast = (a.max(b) + 0.05) / (a.min(b) + 0.05);
                assert!(contrast >= 4.5, "note text contrast: {contrast}");
                println!("{preset:?} {mode:?} note contrast: {contrast:.2}");
                themes.push(theme);
            }
        }
        themes
    });
    let (alternate_font, other_font) = cx.update(|cx| {
        let tokens = MaterialTokens::current(cx);
        (
            diagram_theme(tokens, "Arial"),
            diagram_theme(tokens, "Times New Roman"),
        )
    });
    assert!(
        raster_png(sources[0], &alternate_font, 1.).unwrap()
            != raster_png(sources[0], &other_font, 1.).unwrap()
    );
    let (system_font, missing_font) = cx.update(|cx| {
        let tokens = MaterialTokens::current(cx);
        (
            diagram_theme(tokens, ".SystemUIFont"),
            diagram_theme(tokens, "Octarium Missing Font"),
        )
    });
    // Exercise the product adapter, including the virtual UI default and
    // an unavailable explicit preference, rather than a test-only theme.
    for source in sources {
        let sans_png = raster_png(source, &alternate_font, 1.).unwrap();
        assert_eq!(raster_png(source, &system_font, 1.).unwrap(), sans_png);
        assert_eq!(raster_png(source, &missing_font, 1.).unwrap(), sans_png);
    }
    assert!(other_font.font_family.starts_with("Times New Roman,"));
    let custom = cx.update(|cx| {
        let mut tokens = MaterialTokens::current(cx);
        tokens.surface = gpui_kit::rgb(0x202830).into();
        diagram_theme(tokens, &fonts::family(FontTarget::Ui, cx))
    });
    assert!(
        raster_png(sources[0], &themes[3], 1.).unwrap()
            != raster_png(sources[0], &custom, 1.).unwrap()
    );
    let artifact_dir = std::env::var("OCTARIUM_MERMAID_ARTIFACTS").ok();
    if let Some(dir) = &artifact_dir {
        std::fs::create_dir_all(dir).unwrap();
    }
    let dimensions = |bytes: &[u8]| {
        (
            u32::from_be_bytes(bytes[16..20].try_into().unwrap()),
            u32::from_be_bytes(bytes[20..24].try_into().unwrap()),
        )
    };
    for (i, source) in sources.iter().enumerate() {
        let mut sizes = Vec::new();
        for (j, theme) in themes.iter().enumerate() {
            let base = raster_png(source, theme, 1.).unwrap();
            let (w, h) = dimensions(&base);
            sizes.push((w, h));
            let mut measured_theme = theme.clone();
            if i == 1 || i == 3 {
                measured_theme.font_size = 16.;
            }
            let parsed = mermaid_rs_renderer::parse_mermaid_strict(source).unwrap();
            let config = diagram_layout();
            let layout =
                mermaid_rs_renderer::compute_layout(&parsed.graph, &measured_theme, &config);
            let measured = mermaid_rs_renderer::measure_svg_dimensions(&layout, &config, None);
            let density = if i == 1 { 0.875 } else { 1. };
            for scale in [1., 1.25, 2.] {
                let png = raster_png(source, theme, scale).unwrap();
                let (sw, sh) = dimensions(&png);
                assert!((sw as f32 / scale - measured.width * density).abs() <= 1. / scale);
                assert!((sh as f32 / scale - measured.height * density).abs() <= 1. / scale);
            }
            if let Some(dir) = &artifact_dir {
                std::fs::write(format!("{dir}/after-{i}-{j}.png"), &base).unwrap();
                let svg = mermaid_rs_renderer::render::render_svg_with_dimensions(
                    &layout,
                    &measured_theme,
                    &config,
                    Some((measured.width * density, measured.height * density)),
                );
                std::fs::write(format!("{dir}/after-{i}-{j}.svg"), svg).unwrap();
                std::fs::write(format!("{dir}/surface-{j}.txt"), &theme.background).unwrap();
                let before_theme = if j % 2 == 1 {
                    Theme::dark()
                } else {
                    Theme::modern()
                };
                let svg = mermaid_rs_renderer::render_strict(
                    source,
                    mermaid_rs_renderer::RenderOptions {
                        theme: before_theme.clone(),
                        ..Default::default()
                    },
                )
                .unwrap();
                mermaid_rs_renderer::write_output_png(
                    &svg,
                    std::path::Path::new(&format!("{dir}/before-{i}-{j}.png")),
                    &Default::default(),
                    &before_theme,
                )
                .unwrap();
            }
        }
        assert!(
            sizes.iter().all(|size| size == &sizes[0]),
            "light/dark geometry differs"
        );
        // Presets share neutral surfaces; the sequence note/activation
        // exercises the palette-specific primary container.
        if i == 1 {
            assert!(
                raster_png(source, &themes[1], 1.).unwrap()
                    != raster_png(source, &themes[3], 1.).unwrap()
            );
        }
    }
}
#[test]
fn five_families_produce_png() {
    for source in [
        "flowchart TD\n A[你好] --> B[World]",
        "sequenceDiagram\n Alice->>Bob: Hello",
        "classDiagram\n Animal <|-- Duck",
        "stateDiagram-v2\n [*] --> Ready",
        "erDiagram\n CUSTOMER ||--o{ ORDER : places",
    ] {
        assert_eq!(diagrams(source, true), vec![source]);
        for fence in [
            format!("```mermaid\n{source}\n```"),
            format!("> ```mermaid\n> {}\n> ```", source.replace('\n', "\n> ")),
        ] {
            assert_eq!(diagrams(&fence, false), vec![source]);
        }
        for dark in [false, true] {
            let theme = if dark { Theme::dark() } else { Theme::modern() };
            match raster(source, &theme, 2.).unwrap() {
                DiagramResult::Ready { width, height, .. } => {
                    assert!(width > 0. && height > 0.)
                }
                _ => panic!("expected raster"),
            }
        }
    }
}
#[test]
fn errors_and_nested_fences() {
    assert!(raster("pie\n title Test", &Theme::modern(), 1.).is_err());
    assert!(raster("flowchart LR\nsubgraph S\n A --> B", &Theme::modern(), 1.).is_err());
    let md = "> ```mermaid\n> graph TD\n> A-->B\n> ```\n\n- item\n\n  ```mermaid\n  graph TD\n  A-->B\n  ```";
    assert_eq!(diagrams(md, false), vec!["graph TD\nA-->B"]);
    assert_eq!(diagrams("graph TD\n A-->B", true), vec!["graph TD\n A-->B"]);
}
#[test]
fn retirement_rejects_success_and_failure() {
    let mut state = PreviewState::default();
    let request = Request {
        owner: "canonical".into(),
        incarnation: 7,
        generation: 0,
        revision: 1,
        source: "draft".into(),
        dark: false,
        appearance: String::new(),
        font_family: "Arial".into(),
        scale: 1.,
        standalone: true,
    };
    state.request = Some(request.clone());
    state.invalidate();
    let mut current = request.clone();
    current.generation = state.generation;
    current.source = "unsaved draft".into();
    state.request = Some(current.clone());
    let ready = Arc::new(PreparedPreview::default());
    assert!(!state.complete(&request, ready.clone()));
    let failure = Arc::new(PreparedPreview::new(HashMap::from([(
        "draft".into(),
        DiagramResult::Failed("late failure".into()),
    )])));
    assert!(!state.complete(&request, failure));
    assert!(state.complete(&current, ready.clone()));
    assert!(Arc::ptr_eq(&state.prepared, &ready));
    for change_font in [false, true] {
        let mut changed = current.clone();
        if change_font {
            changed.font_family = "Different Font".into();
        } else {
            changed.appearance = "Different Tokens".into();
        }
        state.request = Some(changed.clone());
        assert_ne!(current, changed);
        assert!(!state.complete(&current, ready.clone()));
        assert!(!state.complete(
            &current,
            Arc::new(PreparedPreview::new(HashMap::from([(
                "draft".into(),
                DiagramResult::Failed("late".into())
            )])))
        ));
        assert!(state.complete(&changed, ready.clone()));
    }
    state.retire();
    assert!(!state.complete(&current, ready));
    assert_ne!(state.request.as_ref(), Some(&request));
    assert_ne!(state.generation, request.generation);
}
