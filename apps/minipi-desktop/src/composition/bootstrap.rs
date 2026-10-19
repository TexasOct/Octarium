//! Toolkit and theme initialization at the executable boundary.
pub(crate) fn run() {
    let app = gpui_kit::application().with_assets(gpui_kit::assets::AllAssets);
    app.run(move |cx| {
        gpui_kit::init(cx);
        minipi_ui::theme::register_themes(cx);
        if let Err(error) = minipi_desktop::native::open(cx) {
            eprintln!("failed to open MiniPi window: {error}");
            cx.quit();
        }
    });
}
