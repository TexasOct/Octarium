//! One native drag region, quiet breadcrumb and single-Pane inspector action.
use nsh_core::{
    AccessibilityState,
    desktop::{TitleBarOptions, TitleBarStyle, WindowAttributes},
    element::desktop as window,
    prelude::*,
};
use octarium_i18n::message::MessageId;
use octarium_ui_theme::style::{self, ColorRole, ModernStyled, dimension, typography, weight};

use crate::nsh::{ui::shell::layout::Layout, window::ViewState};

#[cfg(test)]
mod tests;

// Centering the line box leaves the title text looking slightly high next to
// the icons and native window controls. Keep the optical correction local.
const LABEL_OPTICAL_OFFSET_Y: f32 = 0.5;

fn title_label(label: impl Fn() -> String + 'static) -> Text {
    text(label)
        .truncate()
        .translate_y(px(LABEL_OPTICAL_OFFSET_Y))
}

/// Reopen a hidden rename without selecting a different workspace.
fn naming_status(
    state: ViewState,
    copy: ReadSignal<std::rc::Rc<std::cell::RefCell<octarium_i18n::I18n>>>,
) -> impl IntoElement {
    let naming = state.naming;
    let resume = state.clone();
    let unavailable = {
        let state = state.clone();
        computed(move || state.resume_name_unavailable())
    };
    let resume_guard = state;
    view().flex_row().flex_none().child(
        style::icon_action("clock")
            .disabled_style(|s| {
                s.opacity(move || style::availability_opacity(unavailable.get(), 1.0))
            })
            .accessibility_label(move || {
                Some(
                    copy.with(|i| i.borrow_mut().tr(MessageId::NavigatorRenameStatus, &[]))
                        .into(),
                )
            })
            .style_when(
                move || naming.with(|n| n.as_ref().is_none_or(|n| n.visible.get())),
                |s| s.hidden(),
            )
            .disabled(move || !resume_guard.can_resume_name())
            .on_press(move || {
                resume.resume_name();
            }),
    )
}

fn titlebar_attributes(height: f32) -> WindowAttributes {
    // Both public structs are non-exhaustive: leave every unrelated window
    // attribute untouched, including the platform's traffic-light offset.
    let mut title_bar = TitleBarOptions::default();
    title_bar.style = TitleBarStyle::Hidden;
    title_bar.height = Some(px(height));
    let mut attributes = WindowAttributes::default();
    attributes.title_bar = Some(title_bar);
    attributes
}

#[cfg(test)]
#[test]
fn custom_titlebar_changes_only_style_and_reactive_height() {
    for height in [42.0, 52.0] {
        let attributes = titlebar_attributes(height);
        assert_eq!(attributes.names(), ["titleBar"]);
        let title_bar = attributes.title_bar.unwrap();
        assert_eq!(title_bar.style, TitleBarStyle::Hidden);
        assert_eq!(title_bar.height, Some(px(height)));
        assert_eq!(title_bar.controls_offset, None);
    }
}

pub(crate) fn titlebar(
    state: ViewState,
    layout: Layout,
    settings: octarium_ui_settings::view::panel::SettingsPanel,
    copy: ReadSignal<std::rc::Rc<std::cell::RefCell<octarium_i18n::I18n>>>,
) -> impl IntoElement {
    let settings_open = settings.is_open();
    let settings_title = settings.title();
    let keys = settings.shortcuts();
    let key_hint = move |action, label: String| {
        use octarium_domain::settings::shortcuts::Platform;
        keys.get()
            .hint(action, Platform::current())
            .map_or_else(|| label.clone(), |key| format!("{label} · {key}"))
    };
    let dark = settings.is_dark();
    let workspace = state.workspace();
    let selected_session = state.selected;
    let session_model = state.model;
    // Compact has no dock header, so the selected session names itself under
    // the workspace instead.
    let session_title = computed(move || {
        let key = selected_session.get()?;
        session_model
            .with(|model| {
                model
                    .sessions
                    .iter()
                    .find(|row| row.key == key)
                    .map(|row| row.title.clone())
            })
            .filter(|title| !title.trim().is_empty())
    });
    let compact = layout.compact;
    let navigation_visible = layout.navigation_visible;
    let width = layout.navigation_width;
    let height = layout.header_height;
    let inspector_open = layout.inspector_open();
    let guarded = state.clone();
    let blocked = computed(move || guarded.navigation_blocked());
    let tr = move |id: MessageId| copy.with(|i18n| i18n.borrow_mut().tr(id, &[]));
    let native_window = window::current_window();
    effect(move || native_window.set(titlebar_attributes(height.get())));
    let navigation = layout.clone();
    let navigate = state.clone();
    let navigation_trigger = layout.navigation_trigger;
    let inspector_trigger = layout.inspector_trigger;
    view()
        .flex_row()
        .flex_none()
        .items_center()
        .min_w(px(0.0))
        .h(move || px(height.get()))
        .window_drag(true)
        .pl(move || window::title_bar().left)
        .pr(move || window::title_bar().right)
        .child(
            title_label(move || tr(MessageId::ShellBrand))
                .modern_type(typography::BRAND)
                .font_weight(weight::BRAND)
                .text_color(style::color(ColorRole::Text))
                .flex_none()
                .w(move || px((width.get() - window::title_bar().left.0).max(0.0)))
                .px(px(dimension::BRAND_INSET_X))
                .style_when(
                    move || compact.get() || !navigation_visible.get(),
                    |s| s.hidden(),
                ),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .flex_1()
                .min_w(px(0.0))
                .pl(px(dimension::BREADCRUMB_INSET_LEFT))
                .gap(px(dimension::BREADCRUMB_GAP))
                .child(
                    view()
                        .tooltip(octarium_ui_theme::occlusion::TooltipContent(
                            text(move || {
                                key_hint(
                                    octarium_domain::settings::shortcuts::Shortcut::ToggleSidebar,
                                    tr(if navigation_visible.get() {
                                        MessageId::ShellHideSidebar
                                    } else {
                                        MessageId::ShellShowSidebar
                                    }),
                                )
                            })
                            .modern_secondary()
                            .into_element(),
                        ))
                        .child(
                            style::disclosure_action("panel-left-open")
                                .disabled_style(|s| s.opacity(1.0))
                                .element_ref(&navigation_trigger)
                                .disabled(move || blocked.get())
                                .accessibility_state(move || AccessibilityState {
                                    expanded: Some(navigation_visible.get()),
                                    ..AccessibilityState::default()
                                })
                                .optional_label(move || {
                                    Some(
                                        tr(if navigation_visible.get() {
                                            MessageId::ShellHideSidebar
                                        } else {
                                            MessageId::ShellShowSidebar
                                        })
                                        .into(),
                                    )
                                })
                                .on_press(move || navigation.toggle_navigation(&navigate)),
                        ),
                )
                .child(
                    title_label(move || {
                        workspace
                            .get()
                            .map_or_else(String::new, |workspace| workspace.project)
                    })
                    .modern_type(typography::BREADCRUMB)
                    .text_color(style::color(ColorRole::Quiet))
                    .min_w(px(0.0))
                    .style_when(move || compact.get() || settings_open.get(), |s| s.hidden()),
                )
                .child(
                    title_label(move || tr(MessageId::ShellSeparator))
                        .flex_none()
                        .modern_type(typography::BREADCRUMB)
                        .text_color(style::color(ColorRole::Quiet))
                        .style_when(
                            move || {
                                compact.get() || settings_open.get() || workspace.get().is_none()
                            },
                            |s| s.hidden(),
                        ),
                )
                .child(
                    view()
                        .flex_col()
                        .flex_1()
                        .min_w(px(0.0))
                        .child(
                            title_label(move || {
                                if settings_open.get() {
                                    tr(settings_title.get())
                                } else {
                                    workspace.get().map_or_else(
                                        || tr(MessageId::NavigatorWorkspaces),
                                        |workspace| workspace.title,
                                    )
                                }
                            })
                            .modern_type(typography::BREADCRUMB)
                            .font_weight(weight::EMPHASIS)
                            .flex_none(),
                        )
                        .child(
                            title_label(move || session_title.get().unwrap_or_default())
                                .modern_type(typography::SECONDARY)
                                .text_color(style::color(ColorRole::Quiet))
                                .flex_none()
                                .style_when(
                                    move || {
                                        !compact.get()
                                            || settings_open.get()
                                            || session_title.get().is_none()
                                    },
                                    |s| s.hidden(),
                                ),
                        ),
                ),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(dimension::TITLE_ACTION_GAP))
                .px(px(dimension::TITLE_ACTION_INSET))
                .child(naming_status(state.clone(), copy))
                .child(
                    style::icon_action("sun")
                        .disabled_style(|s| s.opacity(1.0))
                        .disabled(move || blocked.get())
                        .accessibility_label(move || Some(tr(MessageId::SettingsTheme).into()))
                        .selected(move || dark.get())
                        .on_press(move || {
                            if !blocked.get() {
                                settings.toggle_dark();
                            }
                        }),
                )
                .child(
                    view()
                        .style_when(move || settings_open.get(), |s| s.hidden())
                        .tooltip(octarium_ui_theme::occlusion::TooltipContent(
                            text(move || {
                                key_hint(
                                    octarium_domain::settings::shortcuts::Shortcut::ToggleInspector,
                                    tr(if inspector_open.get() {
                                        MessageId::ShellHideInspector
                                    } else {
                                        MessageId::ShellShowInspector
                                    }),
                                )
                            })
                            .modern_secondary()
                            .into_element(),
                        ))
                        .child(
                            style::disclosure_action("panel-right-open")
                                .disabled_style(|s| s.opacity(1.0))
                                .element_ref(&inspector_trigger)
                                .accessibility_state(move || AccessibilityState {
                                    expanded: Some(inspector_open.get()),
                                    ..AccessibilityState::default()
                                })
                                .style_when(move || settings_open.get(), |s| s.hidden())
                                .disabled(move || blocked.get())
                                .optional_label(move || {
                                    Some(
                                        tr(if inspector_open.get() {
                                            MessageId::ShellHideInspector
                                        } else {
                                            MessageId::ShellShowInspector
                                        })
                                        .into(),
                                    )
                                })
                                .on_press(move || layout.toggle_auxiliary(&state)),
                        ),
                ),
        )
}
