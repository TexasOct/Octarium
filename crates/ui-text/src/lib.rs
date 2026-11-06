pub use octarium_ui_theme as theme;
pub mod ansi;
mod document;
pub use document::TextDocument;
pub mod image;
pub mod instrumentation;
pub mod markdown;
mod readonly_code;
mod retained_text;
pub use retained_text::render as render_plain;
#[cfg(test)]
fn init_themed_app(cx: &mut gpui_kit::TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        octarium_component::settings::init(cx);
        theme::register_themes(cx);
        octarium_component::selection::register(cx);
    });
}

#[cfg(test)]
#[path = "controls/markdown_chunk_layout.rs"]
mod chunk_controls;
#[cfg(test)]
#[path = "controls/retained_text.rs"]
mod retained_controls;
#[cfg(test)]
#[path = "controls/markdown_retention.rs"]
mod retention_controls;

#[cfg(test)]
#[path = "controls/text_layout.rs"]
mod layout_controls;
#[cfg(test)]
#[path = "controls/viewport_text.rs"]
mod viewport_controls;
