use gpui_kit::{Context, IntoElement, Render, TestAppContext, div};

use super::*;

struct Empty;
impl Render for Empty {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

#[gpui_kit::test]
fn glyph_cache_keys_style_and_bounds_retained_layouts(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    cx.update(|window, _| {
        let mut cache = PaintState::default();
        let original = GlyphKey {
            text: "M".into(),
            font: window.text_style().font(),
            font_size: 13_f32.to_bits(),
            color: rgb(0xeeeeee).into(),
        };
        cache.shape(original.clone(), window);
        cache.shape(original.clone(), window);
        assert_eq!(cache.shapes, 1, "a repeated glyph reuses its layout");
        let mut variants = [
            original.clone(),
            original.clone(),
            original.clone(),
            original.clone(),
        ];
        variants[0].font.weight = FontWeight::BOLD;
        variants[1].font.style = FontStyle::Italic;
        variants[2].font_size = 15_f32.to_bits();
        variants[3].color = rgb(0x11aa77).into();
        for key in variants {
            cache.shape(key, window);
        }
        assert_eq!(
            cache.shapes, 5,
            "font, size and selection/theme colors do not reuse stale runs"
        );
        for color in 0..GLYPH_CACHE_CAPACITY {
            let mut key = original.clone();
            key.color = rgb(color as u32).into();
            cache.shape(key, window);
        }
        assert_eq!(cache.glyphs.len(), GLYPH_CACHE_CAPACITY);
        assert_eq!(cache.order.len(), GLYPH_CACHE_CAPACITY);
        assert!(
            !cache.glyphs.contains_key(&original),
            "the oldest layout was evicted"
        );
        let before = cache.shapes;
        cache.shape(original.clone(), window);
        assert_eq!(
            cache.shapes,
            before + 1,
            "an evicted layout is shaped again"
        );
        let mut oversized = original;
        oversized.text = "M".repeat(MAX_CACHED_TEXT_BYTES + 1).into();
        cache.shape(oversized.clone(), window);
        assert!(!cache.glyphs.contains_key(&oversized));
        assert_eq!(cache.glyphs.len(), GLYPH_CACHE_CAPACITY);
    });
}
