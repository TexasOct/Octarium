use std::{any::Any, sync::Arc};

use gpui_kit::component::{
    Sizable as _, StyledExt as _,
    button::{Button, ButtonVariants as _},
    dock::{
        BasePanelView, Panel, PanelControl, PanelHandle, PanelId, PanelState, PanelView, TabGroup,
        TitleStyle,
    },
    menu::PopupMenu,
};
use gpui_kit::{
    AnyElement, AnyView, App, Entity, FocusHandle, IntoElement, ParentElement as _, SharedString,
    Styled, WeakEntity, Window, div,
};

use super::{AppView, WorkspaceTabKey};

#[derive(Clone)]
pub(super) enum CloseTarget {
    Resource(WorkspaceTabKey),
    Placeholder(WeakEntity<super::PlaceholderPanel>),
}

struct TabPresentation {
    panel: Arc<dyn PanelView>,
    owner: WeakEntity<AppView>,
    target: CloseTarget,
}

pub(super) fn handle<P: Panel>(
    panel: Entity<P>,
    owner: WeakEntity<AppView>,
    target: CloseTarget,
) -> Arc<dyn BasePanelView> {
    Arc::new(PanelHandle::from_view(Arc::new(TabPresentation {
        panel: Arc::new(panel),
        owner,
        target,
    })))
}

impl BasePanelView for TabPresentation {
    fn panel_name(&self, cx: &App) -> &'static str {
        self.panel.panel_name(cx)
    }
    fn panel_id(&self, cx: &App) -> PanelId {
        self.panel.panel_id(cx)
    }
    fn closable(&self, _: &App) -> bool {
        matches!(
            &self.target,
            CloseTarget::Resource(WorkspaceTabKey::Terminal { .. })
        )
    }
    fn zoomable(&self, cx: &App) -> bool {
        self.panel.zoomable(cx)
    }
    fn visible(&self, cx: &App) -> bool {
        self.panel.visible(cx)
    }
    fn set_active(&self, active: bool, window: &mut Window, cx: &mut App) {
        self.panel.set_active(active, window, cx);
    }
    fn set_zoomed(&self, zoomed: bool, window: &mut Window, cx: &mut App) {
        self.panel.set_zoomed(zoomed, window, cx);
    }
    fn on_added_to(&self, group: WeakEntity<TabGroup>, window: &mut Window, cx: &mut App) {
        self.panel.on_added_to(group, window, cx);
    }
    fn on_removed(&self, window: &mut Window, cx: &mut App) {
        self.panel.on_removed(window, cx);
    }
    fn view(&self) -> AnyView {
        self.panel.view()
    }
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.panel.focus_handle(cx)
    }
    fn dump(&self, cx: &App) -> PanelState {
        self.panel.dump(cx)
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl PanelView for TabPresentation {
    fn tab_name(&self, _: &App) -> Option<SharedString> {
        None
    }
    fn title(&self, window: &mut Window, cx: &mut App) -> AnyElement {
        let (label, unavailable_title) = self
            .owner
            .upgrade()
            .map(|view| {
                let mut i18n = crate::i18n::I18n::new(view.read(cx).locale.resolved_locale());
                let label = i18n.tr(crate::i18n::message::MessageId::WorkspaceCloseTab, &[]);
                let title = matches!(self.target, CloseTarget::Placeholder(_)).then(|| {
                    i18n.tr(
                        crate::i18n::message::MessageId::WorkspacePanelUnavailable,
                        &[(
                            "panel",
                            crate::i18n::message::UiValue::Text(self.panel.dump(cx).panel_name),
                        )],
                    )
                });
                (label, title)
            })
            .unwrap_or_default();
        let owner = self.owner.clone();
        let target = self.target.clone();
        let title = unavailable_title
            .map(|title| title.into_any_element())
            .unwrap_or_else(|| self.panel.title(window, cx));
        div()
            .h_flex()
            .flex_auto()
            .min_w_0()
            .items_center()
            .gap_1()
            .child(div().min_w_0().truncate().child(title))
            .child(
                Button::new(("workspace-tab-close", self.panel.view().entity_id()))
                    .small()
                    .ghost()
                    .flex_shrink_0()
                    .icon(gpui_kit::assets::IconName::Close)
                    .tooltip(label.clone())
                    .accessibility_label(label)
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        let _ = owner.update(cx, |view, cx| {
                            view.close_workspace_tab(target.clone(), window, cx)
                        });
                    }),
            )
            .into_any_element()
    }
    fn title_style(&self, cx: &App) -> Option<TitleStyle> {
        self.panel.title_style(cx)
    }
    fn title_suffix(&self, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
        self.panel.title_suffix(window, cx)
    }
    fn toolbar_buttons(&self, window: &mut Window, cx: &mut App) -> Option<Vec<Button>> {
        self.panel.toolbar_buttons(window, cx)
    }
    fn dropdown_menu(&self, menu: PopupMenu, window: &mut Window, cx: &mut App) -> PopupMenu {
        self.panel.dropdown_menu(menu, window, cx)
    }
    fn zoom_control(&self, cx: &App) -> Option<PanelControl> {
        self.panel.zoom_control(cx)
    }
    fn inner_padding(&self, cx: &App) -> bool {
        self.panel.inner_padding(cx)
    }
    fn title_bar(&self, cx: &App) -> bool {
        self.panel.title_bar(cx)
    }
}
