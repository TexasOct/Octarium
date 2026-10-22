use crate::ShellView;
use gpui_kit::TestSupportExt as _;
use gpui_kit::WindowControlArea;

#[cfg(target_os = "windows")]
use gpui_kit::ParentElement as _;
use gpui_kit::component::InteractiveElementExt as _;
#[cfg(target_os = "windows")]
use gpui_kit::component::{Icon, IconName, Sizable as _, StyledExt as _, TITLE_BAR_HEIGHT};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Context, Div, InteractiveElement as _, IntoElement, MouseButton, Pixels, Styled as _, Window,
    WindowOptions, div, px,
};

use minipi_ui::theme::MaterialTokens;

pub(crate) const MACOS_TRAFFIC_LIGHT_INSET: Pixels = px(80.);
/// Horizontal origin kept from `TitleBar::window_options`.
#[cfg(target_os = "macos")]
pub(crate) const MACOS_TRAFFIC_LIGHT_X: Pixels = px(9.);
/// Vertical origin for [`TitlebarOptions::traffic_light_position`].
///
/// `TitleBar::window_options` passes 9, which centres the lights on the platform
/// title bar. This app's pane header is taller, so the lights move down to share
/// the header control row's centre line. The chrome test
/// `window_options_match_platform_chrome_strategy` asserts that relation instead
/// of the literal value, so changing either height keeps them aligned.
#[cfg(target_os = "macos")]
pub(crate) const MACOS_TRAFFIC_LIGHT_Y: Pixels = px(14.);
// The spacer is a sibling of the controls. A minimum here must remain available
// after the title and controls have laid out, especially in the narrow Sessions
// pane, which carries the traffic-light inset and two compact controls at its
// 280px minimum width. The spacer still receives 96px there.
pub(crate) const MACOS_DRAG_MIN_WIDTH: Pixels = px(88.);

/// The preview's `.main-chrome` row: `height: 42px; padding: 8px 16px 0`.
/// It is taller than [`minipi_ui::theme::sizing::PANE_HEADER_HEIGHT`] because the
/// conversation chrome floats as its own card; the pane-title row that the outer
/// headers and the traffic-light alignment use stays at the sizing token.
pub(crate) const MAIN_CHROME_HEIGHT: Pixels = px(42.);
/// `.main-chrome`'s horizontal inset: `8px 16px 0`.
pub(crate) const MAIN_CHROME_INSET: Pixels = minipi_ui::theme::spacing::LG;
/// `.main-chrome`'s top step: `8px 16px 0`.
pub(crate) const MAIN_CHROME_TOP_STEP: Pixels = minipi_ui::theme::spacing::SM;
/// Space between the chrome's control groups.
pub(crate) const MAIN_CHROME_GAP: Pixels = minipi_ui::theme::spacing::SM;
/// The panes' outer gutter (`.panes { padding: 8px }`), reused as the inset that
/// keeps the chrome card off the workspace's pane edges.
pub(crate) const MAIN_CHROME_GUTTER: Pixels = minipi_ui::theme::spacing::SM;
/// The shared 8 px container radius used by pane cards and their content.
pub(crate) const MAIN_CHROME_RADIUS: Pixels = minipi_ui::theme::shape::APPEARANCE_PANEL;
#[cfg(target_os = "windows")]
pub(crate) const WINDOWS_CONTROL_WIDTH: Pixels = px(35.);

/// Start of the pane wrappers: the 42 px band plus half a gutter. The dock and
/// drawer each inset their visible card another 4 px, leaving an 8 px gap.
pub fn main_chrome_strip_height() -> Pixels {
    MAIN_CHROME_HEIGHT + minipi_ui::theme::spacing::XS
}

/// The panes' outer gutter, reused by every card that must match the chrome.
pub fn main_chrome_gutter() -> Pixels {
    MAIN_CHROME_GUTTER
}

/// The pane-card radius shared by the workspace card, the chrome card and the
/// right drawer's cards.
pub fn main_chrome_radius() -> Pixels {
    MAIN_CHROME_RADIUS
}

/// The window's one drag region: the elastic middle of the top band.
///
/// The band is a single card now, so there is exactly one header that can own
/// the traffic-light inset and the platform window controls; the id is kept
/// from the conversation header it used to be one of three of.
pub(crate) const WINDOW_DRAG_REGION_ID: &str = "conversation-window-drag-region";

impl ShellView {
    pub(crate) fn render_window_drag_region(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id(WINDOW_DRAG_REGION_ID)
            .min_w_0()
            // The band's tab row is the elastic part of the row, so the drag
            // region keeps its pinned grab width instead of sharing the slack.
            .when(cfg!(target_os = "macos"), |region| {
                region.min_w(MACOS_DRAG_MIN_WIDTH).flex_1()
            })
            .when(!cfg!(target_os = "macos"), |region| region.flex_1())
            .when(cfg!(target_os = "windows"), |region| region.min_w(px(48.)))
            .h_full()
            .when(cfg!(target_os = "windows"), |region| {
                region.hover(|style| style.bg(MaterialTokens::current(cx).hover))
            })
            .when(cfg!(target_os = "windows"), |region| {
                region.window_control_area(WindowControlArea::Drag)
            })
            .when(cfg!(target_os = "macos"), |region| {
                region
                    .on_double_click(|_, window, _| window.titlebar_double_click())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|view, _, _, _| {
                            view.window_drag_armed = true;
                        }),
                    )
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|view, _, _, _| {
                            view.window_drag_armed = false;
                        }),
                    )
                    .on_mouse_up_out(
                        MouseButton::Left,
                        cx.listener(|view, _, _, _| {
                            view.window_drag_armed = false;
                        }),
                    )
                    .on_mouse_down_out(cx.listener(|view, _, _, _| {
                        view.window_drag_armed = false;
                    }))
                    .on_mouse_move(cx.listener(
                        |view, event: &gpui_kit::MouseMoveEvent, window, _| {
                            if view.window_drag_armed
                                && event.pressed_button == Some(MouseButton::Left)
                            {
                                view.window_drag_armed = false;
                                window.start_window_move();
                            }
                        },
                    ))
            })
            .test_support()
    }
}
pub fn app_window_options() -> WindowOptions {
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        let mut options = gpui_kit::component::TitleBar::window_options();
        #[cfg(target_os = "macos")]
        if let Some(titlebar) = options.titlebar.as_mut() {
            titlebar.traffic_light_position = Some(gpui_kit::point(
                MACOS_TRAFFIC_LIGHT_X,
                MACOS_TRAFFIC_LIGHT_Y,
            ));
        }
        options
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        WindowOptions::default()
    }
}

#[cfg(target_os = "windows")]
pub(crate) fn render_windows_controls(
    window: &Window,
    tokens: MaterialTokens,
    visible: bool,
) -> Option<impl IntoElement> {
    if !visible {
        return None;
    }

    let supported = window.window_controls();
    Some(
        div()
            .id("window-controls")
            .h_flex()
            .h_full()
            .min_h(TITLE_BAR_HEIGHT)
            .flex_shrink_0()
            .when(supported.minimize, |controls| {
                controls.child(render_window_control(
                    "window-minimize",
                    IconName::WindowMinimize,
                    WindowControlArea::Min,
                    false,
                    tokens,
                ))
            })
            .when(supported.maximize, |controls| {
                controls.child(render_window_control(
                    "window-maximize",
                    if window.is_maximized() {
                        IconName::WindowRestore
                    } else {
                        IconName::WindowMaximize
                    },
                    WindowControlArea::Max,
                    false,
                    tokens,
                ))
            })
            .child(render_window_control(
                "window-close",
                IconName::WindowClose,
                WindowControlArea::Close,
                true,
                tokens,
            )),
    )
}

#[cfg(target_os = "windows")]
pub(crate) fn render_window_control(
    id: &'static str,
    icon: IconName,
    area: WindowControlArea,
    close: bool,
    tokens: MaterialTokens,
) -> impl IntoElement {
    let hover_background = if close {
        tokens.error_container
    } else {
        tokens.hover
    };
    let hover_foreground = if close {
        tokens.error
    } else {
        tokens.on_surface
    };

    div()
        .id(id)
        .flex()
        .w(WINDOWS_CONTROL_WIDTH)
        .h_full()
        .min_h(TITLE_BAR_HEIGHT)
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .text_color(tokens.on_surface_variant)
        .hover(move |style| style.bg(hover_background).text_color(hover_foreground))
        .active(move |style| style.bg(hover_background).text_color(hover_foreground))
        .window_control_area(area)
        .child(Icon::new(icon).small())
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn render_windows_controls(_: &Window, _: MaterialTokens, _: bool) -> Option<Div> {
    None
}

#[cfg(test)]
#[path = "chrome_tests.rs"]
mod tests;
