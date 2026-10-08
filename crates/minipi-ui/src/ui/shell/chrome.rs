use crate::ui::app::AppView;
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

use crate::theme::MaterialTokens;

pub(in crate::ui) const MACOS_TRAFFIC_LIGHT_INSET: Pixels = px(80.);
/// Horizontal origin kept from `TitleBar::window_options`.
#[cfg(target_os = "macos")]
pub(in crate::ui) const MACOS_TRAFFIC_LIGHT_X: Pixels = px(9.);
/// Vertical origin for [`TitlebarOptions::traffic_light_position`].
///
/// `TitleBar::window_options` passes 9, which centres the lights on the platform
/// title bar. This app's pane header is taller, so the lights move down to share
/// the header control row's centre line. The chrome test
/// `window_options_match_platform_chrome_strategy` asserts that relation instead
/// of the literal value, so changing either height keeps them aligned.
#[cfg(target_os = "macos")]
pub(in crate::ui) const MACOS_TRAFFIC_LIGHT_Y: Pixels = px(14.);
// The spacer is a sibling of the controls. A minimum here must remain available
// after the title and controls have laid out, especially in the narrow Sessions
// pane, which carries the traffic-light inset and two compact controls at its
// 280px minimum width. The spacer still receives 96px there.
pub(in crate::ui) const MACOS_DRAG_MIN_WIDTH: Pixels = px(88.);
pub(in crate::ui) const MACOS_WORKSPACE_DRAG_MIN_WIDTH: Pixels = px(136.);
#[cfg(target_os = "windows")]
pub(in crate::ui) const WINDOWS_CONTROL_WIDTH: Pixels = px(35.);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::ui) enum ChromeHeader {
    Sessions,
    Conversation,
    Workspace,
}

impl ChromeHeader {
    pub(in crate::ui) fn drag_region_id(self) -> &'static str {
        match self {
            Self::Sessions => "sessions-window-drag-region",
            Self::Conversation => "conversation-window-drag-region",
            Self::Workspace => "workspace-window-drag-region",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::ui) struct ChromePlacement {
    pub(in crate::ui) macos_inset: ChromeHeader,
    pub(in crate::ui) windows_controls: ChromeHeader,
}

impl ChromePlacement {
    pub(in crate::ui) fn for_workspace_shell(navigator_visible: bool, files_visible: bool) -> Self {
        Self {
            macos_inset: if navigator_visible {
                ChromeHeader::Sessions
            } else {
                ChromeHeader::Conversation
            },
            windows_controls: if files_visible {
                ChromeHeader::Workspace
            } else {
                ChromeHeader::Conversation
            },
        }
    }

    pub(in crate::ui) fn reserves_macos_inset(self, header: ChromeHeader) -> bool {
        cfg!(target_os = "macos") && self.macos_inset == header
    }

    pub(in crate::ui) fn owns_windows_controls(self, header: ChromeHeader) -> bool {
        self.windows_controls == header
    }
}

impl AppView {
    pub(in crate::ui) fn render_window_drag_region(
        &self,
        header: ChromeHeader,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .id(header.drag_region_id())
            .flex_1()
            .min_w_0()
            .when(cfg!(target_os = "macos"), |region| {
                region
                    .min_w(if header == ChromeHeader::Workspace {
                        MACOS_WORKSPACE_DRAG_MIN_WIDTH
                    } else {
                        MACOS_DRAG_MIN_WIDTH
                    })
                    .flex_shrink_0()
            })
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
                            view.shell.window_drag_armed = true;
                        }),
                    )
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|view, _, _, _| {
                            view.shell.window_drag_armed = false;
                        }),
                    )
                    .on_mouse_up_out(
                        MouseButton::Left,
                        cx.listener(|view, _, _, _| {
                            view.shell.window_drag_armed = false;
                        }),
                    )
                    .on_mouse_down_out(cx.listener(|view, _, _, _| {
                        view.shell.window_drag_armed = false;
                    }))
                    .on_mouse_move(cx.listener(
                        |view, event: &gpui_kit::MouseMoveEvent, window, _| {
                            if view.shell.window_drag_armed
                                && event.pressed_button == Some(MouseButton::Left)
                            {
                                view.shell.window_drag_armed = false;
                                window.start_window_move();
                            }
                        },
                    ))
            })
            .test_support()
    }
}
pub(in crate::ui) fn app_window_options() -> WindowOptions {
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
pub(in crate::ui) fn render_windows_controls(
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
pub(in crate::ui) fn render_window_control(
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
pub(in crate::ui) fn render_windows_controls(
    _: &Window,
    _: MaterialTokens,
    _: bool,
) -> Option<Div> {
    None
}
