//! A workspace-scoped conversation selector. Each tree retains its own owning session.
use crate::{SubagentPlacement, SubagentsSurface, WorkspaceBrowserActions, theme};
use gpui_kit::AppContext as _;
use gpui_kit::component::IndexPath;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::select::{SelectEvent, SelectItem, SelectState};
use gpui_kit::{
    Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription,
    TestSupportExt as _, Window, div, px,
};
use minipi_domain::{SessionId, settings::locale::SupportedLocale};
use minipi_i18n::{I18n, message::MessageId};

#[derive(Clone, PartialEq, Eq)]
struct ConversationChoice {
    id: Option<SessionId>,
    title: SharedString,
}
impl SelectItem for ConversationChoice {
    type Value = Option<SessionId>;
    fn title(&self) -> SharedString {
        self.title.clone()
    }
    fn value(&self) -> &Self::Value {
        &self.id
    }
}

#[derive(Clone)]
pub struct ConversationSource {
    pub id: SessionId,
    pub title: String,
    pub surface: Option<Entity<SubagentsSurface>>,
    pub loading: bool,
}

pub struct SubagentsBrowser {
    header: BrowserHeader,
    scope: Option<SessionId>,
    sources: Vec<ConversationSource>,
    choices: Vec<ConversationChoice>,
    selector: Entity<SelectState<Vec<ConversationChoice>>>,
    _selection: Subscription,
    source_observations: Vec<Subscription>,
    scroll: ScrollHandle,
    i18n: I18n,
    /// Sidebar placement draws the tab row and the content as two pane cards;
    /// docked placement keeps the host panel's single card.
    split_cards: bool,
}

struct BrowserHeader {
    placement: SubagentPlacement,
    owner: WorkspaceBrowserActions,
}

impl SubagentsBrowser {
    /// Draw the tab row and the content as two pane cards with the workspace
    /// card's radius, separated by the panes' gutter.
    pub fn with_split_cards(mut self) -> Self {
        self.split_cards = true;
        self
    }

    /// Select a conversation through the same path as the selector event.
    /// Delayed hydration never reassigns the newer captured selection.
    pub fn select_scope(&mut self, scope: Option<SessionId>, cx: &mut Context<Self>) {
        self.scope = scope.clone();
        let owner = self.header.owner.clone();
        cx.spawn(async move |browser, cx| {
            let _ = browser.update_in(cx, |browser, window, cx| {
                if browser.scope == scope {
                    browser.selector.update(cx, |selector, cx| {
                        selector.set_selected_value(&scope, window, cx)
                    });
                }
                (owner.hydrate)(scope, window, cx);
            });
        })
        .detach();
        cx.notify();
    }
    pub fn scope(&self) -> Option<&SessionId> {
        self.scope.as_ref()
    }
    pub fn set_placement(&mut self, placement: SubagentPlacement, cx: &mut Context<Self>) {
        if self.header.placement != placement {
            self.header.placement = placement;
            cx.notify();
        }
    }
    #[cfg(test)]
    pub fn test_scope(&self) -> Option<SessionId> {
        self.scope.clone()
    }
    #[cfg(test)]
    pub fn test_choices(&self) -> Vec<(Option<SessionId>, String)> {
        self.choices
            .iter()
            .map(|choice| (choice.id.clone(), choice.title.to_string()))
            .collect()
    }
    pub fn set_locale(
        &mut self,
        locale: SupportedLocale,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.i18n.locale() == locale {
            return;
        }
        self.i18n.set_locale(locale);
        self.update_sources(self.sources.clone(), window, cx);
        cx.notify();
    }
    pub fn new(
        initial_scope: impl Into<Option<SessionId>>,
        owner: WorkspaceBrowserActions,
        sources: Vec<ConversationSource>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let initial_scope = initial_scope.into();
        let locale = SupportedLocale::from_candidate(&gpui_kit::component::locale())
            .unwrap_or(SupportedLocale::EnUs);
        let mut i18n = I18n::new(locale);
        let mut choices = vec![ConversationChoice {
            id: None,
            title: i18n.tr(MessageId::SubagentsAllConversations, &[]).into(),
        }];
        choices.extend(sources.iter().map(|source| ConversationChoice {
            id: Some(source.id.clone()),
            title: source.title.clone().into(),
        }));
        let selected = choices
            .iter()
            .position(|choice| choice.id == initial_scope)
            .map(|row| IndexPath::default().row(row));
        let selector = cx.new(|cx| SelectState::new(choices.clone(), selected, window, cx));
        let header = BrowserHeader {
            placement: SubagentPlacement::Dock,
            owner: owner.clone(),
        };
        let selection = cx.subscribe(&selector, move |browser, _, event, cx| {
            if let SelectEvent::Confirm(Some(scope)) = event {
                browser.select_scope(scope.clone(), cx);
            }
        });
        let mut browser = Self {
            header,
            scope: initial_scope,
            sources,
            choices,
            selector,
            _selection: selection,
            source_observations: vec![],
            scroll: ScrollHandle::new(),
            i18n,
            split_cards: false,
        };
        browser.observe_sources(cx);
        browser
    }

    fn observe_sources(&mut self, cx: &mut Context<Self>) {
        self.source_observations = self
            .sources
            .iter()
            .filter_map(|source| {
                source
                    .surface
                    .as_ref()
                    .map(|surface| cx.observe(surface, |_, _, cx| cx.notify()))
            })
            .collect();
    }

    pub fn update_sources(
        &mut self,
        sources: Vec<ConversationSource>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut choices = vec![ConversationChoice {
            id: None,
            title: self
                .i18n
                .tr(MessageId::SubagentsAllConversations, &[])
                .into(),
        }];
        choices.extend(sources.iter().map(|source| ConversationChoice {
            id: Some(source.id.clone()),
            title: source.title.clone().into(),
        }));
        // Keep the captured scope even when removed, without offering foreign or removed sessions.
        let changed = self
            .sources
            .iter()
            .map(|source| {
                (
                    &source.id,
                    &source.title,
                    source.surface.as_ref().map(Entity::entity_id),
                    source.loading,
                )
            })
            .ne(sources.iter().map(|source| {
                (
                    &source.id,
                    &source.title,
                    source.surface.as_ref().map(Entity::entity_id),
                    source.loading,
                )
            }));
        let arrived = sources.iter().any(|source| {
            !self.sources.iter().any(|old| old.id == source.id)
                && self.scope.as_ref().is_none_or(|scope| scope == &source.id)
        });
        self.sources = sources;
        if changed {
            self.observe_sources(cx);
        }
        let choices_changed = self.choices != choices;
        if choices_changed {
            self.choices = choices.clone();
            let scope = self.scope.clone();
            self.selector.update(cx, |selector, cx| {
                selector.set_items(choices, window, cx);
                selector.set_selected_value(&scope, window, cx);
            });
        }
        if arrived {
            // Late workspace discovery hydrates the currently chosen scope;
            // it never selects a newly arrived session on the user's behalf.
            (self.header.owner.hydrate)(self.scope.clone(), window, cx);
        }
        if changed || choices_changed {
            cx.notify();
        }
    }
}

impl Render for SubagentsBrowser {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = theme::MaterialTokens::current(cx);
        let mut body = div()
            .id("sa-conversations")
            .test_support()
            .v_flex()
            .flex_1()
            .min_h_0()
            .min_w_0();
        if let Some(id) = &self.scope {
            if let Some(source) = self.sources.iter().find(|source| &source.id == id) {
                if source.loading
                    && source
                        .surface
                        .as_ref()
                        .is_none_or(|surface| !surface.read(cx).available())
                {
                    body = body.child(self.i18n.tr(MessageId::SubagentsLoading, &[]));
                } else if let Some(surface) = &source.surface {
                    body = body.child(surface.clone());
                } else {
                    body = body.child(self.i18n.tr(MessageId::SubagentsOwnerUnavailable, &[]));
                }
            } else {
                body = body.child(self.i18n.tr(MessageId::SubagentsOwnerUnavailable, &[]));
            }
        } else {
            body = body.overflow_y_scroll().track_scroll(&self.scroll);
            let mut groups = 0;
            for source in &self.sources {
                let Some(surface) = &source.surface else {
                    continue;
                };
                let retained = surface.read(cx);
                let Some(height) = retained.browser_group_height() else {
                    continue;
                };
                groups += 1;
                let group = div()
                    .id(SharedString::from(format!(
                        "sa-conversation-{}",
                        source.id.0
                    )))
                    .test_support()
                    .v_flex()
                    .w_full()
                    .min_w_0()
                    .child(
                        div()
                            .id("sa-conversation-title")
                            .test_support()
                            .p(theme::spacing::SM)
                            .text_size(px(12.))
                            .bg(tokens.surface_container_low)
                            .truncate()
                            .role(gpui_kit::Role::Label)
                            .aria_value(source.title.clone())
                            .child(source.title.lines().collect::<Vec<_>>().join(" ")),
                    )
                    .child(div().h(px(height)).min_h_0().child(surface.clone()));
                body = body.child(group);
            }
            if groups == 0 {
                body = body.child(crate::empty::render(
                    self.i18n.tr(MessageId::SubagentsEmpty, &[]),
                    &tokens,
                ));
            }
        }
        let split = self.split_cards;
        let mut toolbar = div()
            .id("sa-browser-toolbar")
            .test_support()
            .h_flex()
            .items_center()
            .flex_shrink_0()
            .min_w_0()
            .p(theme::spacing::SM)
            .gap(theme::spacing::SM);
        toolbar = toolbar
            .child(
                div().flex_1().min_w_0().child(
                    minipi_ui::components::selector::select(
                        "sa-conversation-selector",
                        &self.selector,
                        self.i18n.tr(MessageId::SubagentsConversation, &[]),
                        cx,
                    )
                    .placeholder(self.i18n.tr(MessageId::SubagentsOwnerUnavailable, &[]))
                    .accessibility_label(self.i18n.tr(MessageId::SubagentsConversation, &[])),
                ),
            )
            .child(crate::controls::workspace_placement_controls(
                self.header.placement,
                self.header.owner.clone(),
                cx,
            ));
        if !split {
            return div()
                .id("sa-workspace-browser")
                .test_support()
                .v_flex()
                .size_full()
                .min_h_0()
                .min_w_0()
                .child(toolbar)
                .child(body);
        }
        let radius = theme::shape::APPEARANCE_PANEL;
        div()
            .id("sa-workspace-browser")
            .test_support()
            .v_flex()
            .size_full()
            .min_h_0()
            .min_w_0()
            // The panes' 8 px gutter, so the two cards read as one column.
            .gap(theme::spacing::SM)
            .child(
                div()
                    .id("sa-browser-tab-card")
                    .test_support()
                    .w_full()
                    .min_w_0()
                    .flex_shrink_0()
                    .overflow_hidden()
                    .rounded(radius)
                    .border_1()
                    .border_color(tokens.outline_variant)
                    .bg(tokens.surface_container_low)
                    .child(toolbar),
            )
            .child(
                div()
                    .id("sa-browser-content-card")
                    .test_support()
                    .v_flex()
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .overflow_hidden()
                    .rounded(radius)
                    .border_1()
                    .border_color(tokens.outline_variant)
                    .bg(tokens.surface)
                    .child(body),
            )
    }
}

#[cfg(test)]
mod split_card_tests {
    use super::SubagentsBrowser;
    use crate::WorkspaceBrowserActions;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{
        AppContext as _, IntoElement, ParentElement as _, Render, Styled as _, TestAppContext,
        Window, div, px,
    };
    use std::rc::Rc;

    struct Host(gpui_kit::Entity<SubagentsBrowser>);

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut gpui_kit::Context<Self>) -> impl IntoElement {
            div().size_full().child(self.0.clone())
        }
    }

    #[gpui_kit::test]
    fn sidebar_split_cards_stack_in_one_column_with_the_pane_gutter(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            cx.set_reduce_motion(true);
        });
        let (_, cx) = cx.add_window_view(|window, cx| {
            let actions = WorkspaceBrowserActions {
                hydrate: Rc::new(|_, _, _| {}),
                place: Rc::new(|_, _, _| {}),
                close: Rc::new(|_, _| {}),
            };
            let browser = cx.new(|cx| {
                SubagentsBrowser::new(
                    minipi_domain::SessionId::new("fixture"),
                    actions,
                    Vec::new(),
                    window,
                    cx,
                )
                .with_split_cards()
            });
            Host(browser)
        });
        cx.simulate_resize(gpui_kit::size(px(420.), px(700.)));
        cx.update(|window, cx| {
            window.render_frame(cx);
            let tab = window.find("sa-browser-tab-card").bounds();
            let content = window.find("sa-browser-content-card").bounds();
            assert_eq!(tab.left(), content.left(), "both cards share the column");
            assert_eq!(tab.size.width, content.size.width);
            assert_eq!(
                content.top() - tab.bottom(),
                minipi_ui::theme::spacing::SM,
                "the panes' gutter separates the tab card from the content card"
            );
            assert!(content.size.height > tab.size.height);
        });
    }
    #[gpui_kit::test]
    fn workspace_browser_keeps_source_and_scroll_when_placement_and_sources_change(
        cx: &mut TestAppContext,
    ) {
        use crate::SubagentPlacement;
        use gpui_kit::point;
        cx.update(gpui_kit::init);
        let (_, cx) = cx.add_window_view(|window, cx| {
            let actions = WorkspaceBrowserActions {
                hydrate: Rc::new(|_, _, _| {}),
                place: Rc::new(|_, _, _| {}),
                close: Rc::new(|_, _| {}),
            };
            Host(cx.new(|cx| SubagentsBrowser::new(None, actions, vec![], window, cx)))
        });
        cx.update(|window, cx| {
            // A retained workspace browser owns the All-conversations scroll;
            // moving its host never constructs a second handle or source choice.
            let actions = WorkspaceBrowserActions {
                hydrate: Rc::new(|_, _, _| {}),
                place: Rc::new(|_, _, _| {}),
                close: Rc::new(|_, _| {}),
            };
            let browser = cx.new(|cx| SubagentsBrowser::new(None, actions, vec![], window, cx));
            browser.update(cx, |browser, cx| {
                let offset = point(px(0.), px(-48.));
                browser.scroll.set_offset(offset);
                for placement in [SubagentPlacement::Sidebar, SubagentPlacement::Dock] {
                    browser.set_placement(placement, cx);
                    browser.update_sources(vec![], window, cx);
                    assert_eq!(browser.scroll.offset(), offset);
                    assert_eq!(browser.scope(), None);
                }
                let selected = minipi_domain::SessionId::new("chosen-source");
                browser.select_scope(Some(selected.clone()), cx);
                browser.set_placement(SubagentPlacement::Sidebar, cx);
                assert_eq!(browser.scope(), Some(&selected));
                assert_eq!(browser.scroll.offset(), offset);
            });
        });
    }
}
