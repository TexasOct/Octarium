use crate::*;
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Selectable as _, StyledExt as _,
    button::{ButtonCustomVariant, ButtonVariants as _},
};
use gpui_kit::{ParentElement as _, Styled as _, div, px};
use minipi_i18n::{I18n, message::MessageId};
use minipi_ui::components::controls::icon_action;
pub(crate) fn copy(id: MessageId) -> String {
    let locale = minipi_domain::settings::locale::SupportedLocale::from_candidate(
        &gpui_kit::component::locale(),
    )
    .unwrap_or(minipi_domain::settings::locale::SupportedLocale::EnUs);
    I18n::new(locale).tr(id, &[])
}
pub(crate) fn placement_controls(
    id: &SessionId,
    current: SubagentPlacement,
    owner: BrowserActions,
    cx: &App,
) -> gpui_kit::Div {
    let place_id = id.clone();
    let close_id = id.clone();
    workspace_placement_controls(
        current,
        WorkspaceBrowserActions {
            hydrate: owner.hydrate,
            place: std::rc::Rc::new(move |placement, window, cx| {
                (owner.place)(place_id.clone(), placement, window, cx)
            }),
            close: std::rc::Rc::new(move |window, cx| (owner.close)(&close_id, window, cx)),
        },
        cx,
    )
}

pub(crate) fn workspace_placement_controls(
    current: SubagentPlacement,
    owner: WorkspaceBrowserActions,
    cx: &App,
) -> gpui_kit::Div {
    let mut row = div()
        .h_flex()
        .items_center()
        .flex_shrink_0()
        .gap(theme::spacing::SM);
    for (placement, message, icon) in [
        (
            SubagentPlacement::Dock,
            MessageId::SubagentsDock,
            IconName::LayoutDashboard,
        ),
        (
            SubagentPlacement::Sidebar,
            MessageId::SubagentsSidebar,
            IconName::PanelRight,
        ),
    ] {
        let owner = owner.clone();
        row = row.child(
            icon_action(message.key(), Icon::new(icon).size(px(14.)), copy(message))
                .custom(
                    ButtonCustomVariant::new(cx)
                        .foreground(if current == placement {
                            cx.theme().primary
                        } else {
                            cx.theme().foreground
                        })
                        .hover(cx.theme().primary.opacity(0.08))
                        .active(cx.theme().primary.opacity(0.12)),
                )
                .size(px(24.))
                .selected(current == placement)
                .on_click(move |_, window, cx| {
                    (owner.place)(placement, window, cx);
                }),
        );
    }
    row = row.child(
        icon_action(
            "sa-pane-close",
            Icon::new(IconName::Close).size(px(14.)),
            copy(MessageId::WorkspaceCloseTab),
        )
        .size(px(24.))
        .on_click(move |_, window, cx| {
            (owner.close)(window, cx);
        }),
    );
    row
}
