//! Shared command-menu policy. Stock Kit owns rows, shortcuts, focus, nested
//! dismissal and popup surfaces; those surfaces read Octarium's active theme.
use gpui_kit::{
    Anchor, App, Context, Entity, InteractiveElement, IntoElement, ParentElement, Pixels,
    RenderOnce, SharedString, StatefulInteractiveElement as _, Styled, TestSupportExt as _, Window,
    component::{
        ActiveTheme as _, Icon, IconName, StyledExt as _,
        button::Button,
        menu::{ContextMenu, PopupMenu, PopupMenuItem},
    },
    div, rems,
};

type MenuBuilder = Box<dyn Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu>;
type OpenChange = Box<dyn Fn(&bool, &mut Window, &mut App)>;

const MIN_WIDTH_REMS: f32 = 8.;
const MAX_WIDTH_REMS: f32 = 36.;
const MAX_HEIGHT_REMS: f32 = 28.;

/// Presentation adapter for Kit's private dropdown-popover return type. It owns
/// no retained state; Kit still owns trigger identity, open state and focus.
#[derive(IntoElement)]
pub struct MenuTrigger {
    trigger: Button,
    anchor: Anchor,
    build: MenuBuilder,
    on_open_change: Option<OpenChange>,
}

impl MenuTrigger {
    pub fn anchor(mut self, anchor: impl Into<Anchor>) -> Self {
        self.anchor = anchor.into();
        self
    }

    pub fn on_open_change(
        mut self,
        callback: impl Fn(&bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_open_change = Some(Box::new(callback));
        self
    }
}

impl RenderOnce for MenuTrigger {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let build = self.build;
        let trigger = gpui_kit::component::menu::DropdownMenu::dropdown_menu_with_anchor(
            self.trigger,
            self.anchor,
            move |popup, window, cx| build(menu(popup, window), window, cx),
        );
        if let Some(callback) = self.on_open_change {
            trigger.on_open_change(move |open, window, cx| callback(open, window, cx))
        } else {
            trigger
        }
    }
}

/// Apply the app's bounded, scrollable menu viewport before caller refinements.
/// Kit 0.7 exposes no per-menu surface or row style API; do not imitate its rows.
pub fn menu(menu: PopupMenu, window: &Window) -> PopupMenu {
    let rem = window.rem_size();
    let viewport = window.viewport_size();
    let available_width = (viewport.width - rem * 2.).max(Pixels::ZERO);
    menu.min_w((rem * MIN_WIDTH_REMS).min(available_width))
        .max_w((rem * MAX_WIDTH_REMS).min(available_width))
        .max_h(
            (viewport.height * 0.5)
                .min(rem * MAX_HEIGHT_REMS)
                .max(Pixels::ZERO),
        )
        .scrollable(true)
}

/// Wider command surface, clamped like every shared menu at construction time.
pub fn command_menu(menu: PopupMenu, window: &Window) -> PopupMenu {
    let available = (window.viewport_size().width - window.rem_size() * 2.).max(Pixels::ZERO);
    menu.min_w((window.rem_size() * 15.).min(available))
}

/// Readable command content inside Kit's custom-item slot. Kit retains selection,
/// activation, disabled state and dismissal; the content supplies its accessible
/// name and shortcut hint because ElementItem does not inherit stock label/Kbd
/// rendering. Opt in for command menus, not selectors or compact context menus.
pub fn command_item(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    icon: IconName,
    shortcut: Option<crate::shortcuts::Shortcut>,
) -> PopupMenuItem {
    command_item_with_icon(id, label, Icon::new(icon), shortcut)
}

/// A command row with an identity mark that is not on the outline icon grid.
pub fn command_item_with_icon(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    icon: Icon,
    shortcut: Option<crate::shortcuts::Shortcut>,
) -> PopupMenuItem {
    let id = id.into();
    let label = label.into();
    PopupMenuItem::element(move |_, cx| {
        div()
            .id(id.clone())
            .aria_label(label.clone())
            .test_support()
            .h_flex()
            .w_full()
            .min_w_0()
            .min_h(rems(2.5))
            .gap_2()
            .text_base()
            .line_height(rems(1.5))
            .child(
                div()
                    .id((id.clone(), 0usize))
                    .test_support()
                    .size_4()
                    .flex_shrink_0()
                    .child(icon.clone().size_4()),
            )
            .child(
                div()
                    .id((id.clone(), 1usize))
                    .test_support()
                    .flex_1()
                    .child(label.clone()),
            )
            .children(shortcut.map(|shortcut| {
                div()
                    .id((id.clone(), 2usize))
                    .test_support()
                    .ml_4()
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_sm()
                    .opacity(0.65)
                    .child(shortcut.hint())
            }))
    })
}

/// Build a retained menu with shared defaults and the original callback context.
pub fn popup_menu(
    window: &mut Window,
    cx: &mut App,
    build: impl FnOnce(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu,
) -> Entity<PopupMenu> {
    PopupMenu::build(window, cx, |popup, window, cx| {
        build(menu(popup, window), window, cx)
    })
}

/// Dropdown attachment for app Buttons, with shared defaults at every opening.
pub trait DropdownMenu: Sized {
    fn dropdown_menu(
        self,
        build: impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static,
    ) -> MenuTrigger;

    fn dropdown_menu_with_anchor(
        self,
        anchor: impl Into<Anchor>,
        build: impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static,
    ) -> MenuTrigger;
}

impl DropdownMenu for Button {
    fn dropdown_menu(
        self,
        build: impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static,
    ) -> MenuTrigger {
        self.dropdown_menu_with_anchor(Anchor::TopLeft, build)
    }

    fn dropdown_menu_with_anchor(
        self,
        anchor: impl Into<Anchor>,
        build: impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static,
    ) -> MenuTrigger {
        MenuTrigger {
            trigger: self,
            anchor: anchor.into(),
            build: Box::new(build),
            on_open_change: None,
        }
    }
}

/// Context-menu attachment preserving Kit's keyed trigger and focus contracts.
pub trait ContextMenuExt: InteractiveElement + ParentElement + Styled + Sized {
    #[track_caller]
    fn context_menu(
        self,
        build: impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static,
    ) -> ContextMenu<Self> {
        gpui_kit::component::menu::ContextMenuExt::context_menu(self, move |popup, window, cx| {
            build(menu(popup, window), window, cx)
        })
    }
}

impl<E: InteractiveElement + ParentElement + Styled> ContextMenuExt for E {}

#[cfg(test)]
mod tests;
