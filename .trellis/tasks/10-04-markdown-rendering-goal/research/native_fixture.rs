//! Native verification host compiling the original checkout's Markdown adapter.
#[cfg(not(test))]
use minipi_ui::theme;

#[cfg(not(test))]
mod native {
    use crate::theme;
    use gpui_kit::component::{Root, StyledExt as _};
    use gpui_kit::{
        AppContext as _, Bounds, Context, Global, InteractiveElement as _, IntoElement,
        ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, TitlebarOptions,
        Window, WindowBounds, WindowHandle, WindowOptions, div, point, px, size,
    };

    #[path = "/Users/texas/Workspace/minipi-ui/src/ui/sessions/panel/markdown.rs"]
    #[allow(dead_code)]
    // The native host mounts the renderer without application routing helpers.
    mod markdown;

    #[path = "/Users/texas/Workspace/minipi-ui/src/ui/sessions/panel/retained_text.rs"]
    #[allow(dead_code)]
    // The retained SelectableText leaf used by Markdown code/literal renderers.
    mod retained_text;

    struct Preview {
        source: String,
    }

    impl Render for Preview {
        fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let tokens = theme::MaterialTokens::current(cx);
            div()
                .id("markdown-native-preview")
                .size_full()
                .overflow_y_scroll()
                .bg(tokens.surface)
                .text_color(tokens.on_surface)
                .px(theme::spacing::LG)
                .py(theme::spacing::LG)
                .v_flex()
                .items_center()
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .max_w(theme::sizing::SESSION_CONTENT_MAX_WIDTH)
                        .child(markdown::render(
                            "native-current-source-markdown",
                            &self.source,
                            &tokens,
                            "Menlo".into(),
                        )),
                )
        }
    }

    struct Retained {
        _window: WindowHandle<Root>,
    }
    impl Global for Retained {}

    pub(super) fn run() {
        let source =
            std::fs::read_to_string(std::env::var("MARKDOWN_FIXTURE_SOURCE").unwrap()).unwrap();
        let width: f32 = std::env::var("MARKDOWN_FIXTURE_WIDTH")
            .unwrap()
            .parse()
            .unwrap();
        let appearance = if std::env::var("MARKDOWN_FIXTURE_THEME").unwrap() == "light" {
            theme::AppearancePreference::Light
        } else {
            theme::AppearancePreference::Dark
        };
        gpui_kit::application()
            .with_assets(gpui_kit::assets::AllAssets)
            .run(move |cx| {
                gpui_kit::init(cx);
                theme::register_themes(cx);
                let handle = cx
                    .open_window(
                        WindowOptions {
                            window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                                point(px(30.), px(50.)),
                                size(px(width), px(1000.)),
                            ))),
                            titlebar: Some(TitlebarOptions {
                                title: Some("MiniPi Markdown Verification".into()),
                                ..Default::default()
                            }),
                            window_min_size: Some(size(px(320.), px(240.))),
                            ..Default::default()
                        },
                        move |window, cx| {
                            theme::apply_theme(theme::ThemePreset::Teal, appearance, window, cx);
                            window.on_next_frame(|_, _| eprintln!("markdown native first frame"));
                            let preview = cx.new(|_| Preview { source });
                            cx.new(|cx| Root::new(preview, window, cx))
                        },
                    )
                    .unwrap();
                cx.set_global(Retained { _window: handle });
                cx.activate(true);
            });
    }
}

fn main() {
    #[cfg(not(test))]
    native::run();
}
