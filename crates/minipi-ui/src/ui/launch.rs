use crate::ui::app::AppView;
use crate::ui::shell::chrome::app_window_options;

use crate::ui::files::FilesSurface;
use gpui_kit::component::Root;
use gpui_kit::{App, AppContext as _, WeakEntity, Window};

pub(in crate::ui) fn register_window_close_handler(
    view: WeakEntity<AppView>,
    window: &Window,
    cx: &App,
) {
    window.on_window_should_close(cx, move |window, cx| {
        view.update(cx, |view, cx| view.request_window_close(window, cx))
            .unwrap_or(true)
    });
}

pub fn open_app(cx: &mut App) {
    crate::ui::settings::dialog::init(cx);
    crate::ui::settings::register_locale_selection_guard(cx);
    FilesSurface::init_keybindings(cx);
    cx.spawn(async move |cx| {
        cx.open_window(app_window_options(), |window, cx| {
            let view = cx.new(|cx| AppView::new(window, cx));
            register_window_close_handler(view.downgrade(), window, cx);
            cx.new(|cx| Root::new(view, window, cx))
        })
        .expect("failed to open minipi-ui window");
    })
    .detach();
}
