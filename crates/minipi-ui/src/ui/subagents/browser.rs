//! A workspace-scoped conversation selector. Each tree retains its own owning session.
use super::*;
use crate::{
    domain::workspace::WorkspaceId,
    ui::{
        app::AppView,
        workspace::subagents::{SubagentPlacement, placement_controls},
    },
};
use gpui_kit::component::IndexPath;
use gpui_kit::component::select::{SelectEvent, SelectItem, SelectState};
use gpui_kit::{AppContext as _, WeakEntity};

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
pub(in crate::ui) struct ConversationSource {
    pub id: SessionId,
    pub title: String,
    pub surface: Option<Entity<SubagentsSurface>>,
    pub loading: bool,
}

pub(in crate::ui) struct SubagentsBrowser {
    header: BrowserHeader,
    scope: Option<SessionId>,
    sources: Vec<ConversationSource>,
    choices: Vec<ConversationChoice>,
    selector: Entity<SelectState<Vec<ConversationChoice>>>,
    _selection: Subscription,
    source_observations: Vec<Subscription>,
    scroll: ScrollHandle,
    i18n: I18n,
}

struct BrowserHeader {
    id: SessionId,
    placement: SubagentPlacement,
    owner: WeakEntity<AppView>,
}

impl SubagentsBrowser {
    pub(in crate::ui) fn set_placement(
        &mut self,
        id: &SessionId,
        placement: SubagentPlacement,
        cx: &mut Context<Self>,
    ) {
        if self.header.id != *id || self.header.placement != placement {
            self.header.id = id.clone();
            self.header.placement = placement;
            cx.notify();
        }
    }
    #[cfg(test)]
    pub(in crate::ui) fn test_scope(&self) -> Option<SessionId> {
        self.scope.clone()
    }
    #[cfg(test)]
    pub(in crate::ui) fn test_choices(&self) -> Vec<(Option<SessionId>, String)> {
        self.choices
            .iter()
            .map(|choice| (choice.id.clone(), choice.title.to_string()))
            .collect()
    }
    pub(in crate::ui) fn set_locale(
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
    pub(in crate::ui) fn new(
        id: SessionId,
        workspace: WorkspaceId,
        owner: WeakEntity<AppView>,
        sources: Vec<ConversationSource>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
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
            .position(|choice| choice.id.as_ref() == Some(&id))
            .map(|row| IndexPath::default().row(row));
        let selector = cx.new(|cx| SelectState::new(choices.clone(), selected, window, cx));
        let header = BrowserHeader {
            id: id.clone(),
            placement: SubagentPlacement::Dock,
            owner: owner.clone(),
        };
        let selection = cx.subscribe(&selector, move |browser, _, event, cx| {
            if let SelectEvent::Confirm(Some(scope)) = event {
                browser.scope = scope.clone();
                let scope = scope.clone();
                let owner = owner.clone();
                let workspace = workspace.clone();
                cx.spawn(async move |_, cx| {
                    let _ = owner.update_in(cx, |view, window, cx| {
                        if view.saved.metadata.active_workspace.as_ref() == Some(&workspace) {
                            view.hydrate_subagent_scope(scope, window, cx);
                        }
                    });
                })
                .detach();
                cx.notify();
            }
        });
        let mut browser = Self {
            header,
            scope: Some(id),
            sources,
            choices,
            selector,
            _selection: selection,
            source_observations: vec![],
            scroll: ScrollHandle::new(),
            i18n,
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

    pub(in crate::ui) fn update_sources(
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
            for source in &self.sources {
                let Some(surface) = &source.surface else {
                    continue;
                };
                let retained = surface.read(cx);
                let rows = retained.rows(&retained.collapsed).len();
                if rows == 0 {
                    continue;
                }
                let height = ((rows as f32 * ROW_HEIGHT + 40.)
                    + if retained.selected.is_some() {
                        300.
                    } else {
                        0.
                    })
                .clamp(100., 620.);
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
        }
        div()
            .id("sa-workspace-browser")
            .test_support()
            .v_flex()
            .size_full()
            .min_h_0()
            .min_w_0()
            .child(
                div()
                    .id("sa-browser-toolbar")
                    .test_support()
                    .h_flex()
                    .items_center()
                    .flex_shrink_0()
                    .min_w_0()
                    .p(theme::spacing::SM)
                    .gap(theme::spacing::SM)
                    .child(
                        div().flex_1().min_w_0().child(
                            crate::ui::components::selector::select(
                                "sa-conversation-selector",
                                &self.selector,
                                self.i18n.tr(MessageId::SubagentsConversation, &[]),
                                cx,
                            )
                            .placeholder(self.i18n.tr(MessageId::SubagentsOwnerUnavailable, &[]))
                            .accessibility_label(
                                self.i18n.tr(MessageId::SubagentsConversation, &[]),
                            ),
                        ),
                    )
                    .child(placement_controls(
                        &self.header.id,
                        self.header.placement,
                        self.header.owner.clone(),
                        cx,
                    )),
            )
            .child(body)
    }
}
