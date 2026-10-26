use gpui_kit::{
    ParentElement as _, Styled as _,
    component::{Icon, IconName, StyledExt as _, menu::PopupMenuItem},
    div, px,
};
use minipi_component::{controls::icon_action, menu::DropdownMenu as _};
use minipi_i18n::{I18n, message::MessageId};

use crate::*;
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

/// Low-frequency placement commands share one menu; closing stays immediately reachable.
pub(crate) type TreeChoice = (bool, std::rc::Rc<dyn Fn(&mut Window, &mut App)>);
pub(crate) fn workspace_placement_menu(
    current: SubagentPlacement,
    owner: WorkspaceBrowserActions,
    _cx: &App,
    tree: Option<TreeChoice>,
) -> gpui_kit::Div {
    let placement_owner = owner.clone();
    div()
        .h_flex()
        .items_center()
        .flex_shrink_0()
        .gap_1()
        .child(
            icon_action(
                "sa-placement-menu",
                IconName::Ellipsis,
                copy(MessageId::WorkspacePanelOptions),
            )
            .size(theme::typography::INTERFACE_CONTROL_HEIGHT)
            .dropdown_menu(move |mut menu, _, _| {
                for (placement, message) in [
                    (SubagentPlacement::Dock, MessageId::SubagentsDock),
                    (SubagentPlacement::Sidebar, MessageId::SubagentsSidebar),
                ] {
                    let owner = placement_owner.clone();
                    menu = menu.item(
                        PopupMenuItem::new(copy(message))
                            .checked(current == placement)
                            .on_click(move |_, window, cx| (owner.place)(placement, window, cx)),
                    );
                }
                if let Some((full_tree, toggle)) = &tree {
                    let toggle = toggle.clone();
                    menu = menu.separator().item(
                        PopupMenuItem::new(copy(if *full_tree {
                            MessageId::SubagentsTaskList
                        } else {
                            MessageId::SubagentsFullTree
                        }))
                        .checked(*full_tree)
                        .on_click(move |_, window, cx| toggle(window, cx)),
                    );
                }
                menu
            }),
        )
        .child(
            icon_action(
                "sa-pane-close",
                IconName::Close,
                copy(MessageId::WorkspaceCloseTab),
            )
            .size(theme::typography::INTERFACE_CONTROL_HEIGHT)
            .on_click(move |_, window, cx| (owner.close)(window, cx)),
        )
}

pub(crate) fn workspace_placement_controls(
    current: SubagentPlacement,
    owner: WorkspaceBrowserActions,
    cx: &App,
) -> gpui_kit::Div {
    let tokens = theme::MaterialTokens::current(cx);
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
            minipi_component::controls::segmented_choice(
                message.key(),
                current == placement,
                &tokens,
                cx,
            )
            .icon(Icon::new(icon).size(px(14.)))
            .tooltip(copy(message))
            .accessibility_label(copy(message))
            .size(px(24.))
            .flex_shrink_0()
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
