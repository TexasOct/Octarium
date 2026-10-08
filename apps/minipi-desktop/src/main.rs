fn main() {
    let app = gpui_kit::application().with_assets(gpui_kit::assets::AllAssets);

    app.run(move |cx| {
        gpui_kit::init(cx);
        minipi_ui::theme::register_themes(cx);
        minipi_ui::app::open_app(cx);
    });
}
