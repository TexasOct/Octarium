//! The composer's retained provider-grouped model popup.
use super::*;
use gpui_kit::component::IndexPath;
use gpui_kit::component::list::{ListDelegate, ListItem, ListState};
use gpui_kit::{AppContext as _, SharedString, Task, WeakEntity};
use minipi_api::{commands::ModelChoice, snapshots::ModelOption};
use std::collections::BTreeMap;

pub(in crate::panel) type ModelList = ListState<ModelDelegate>;
pub(in crate::panel) struct ModelDelegate {
    owner: WeakEntity<SessionPanel>,
    pub(super) models: Vec<ModelOption>,
    groups: Vec<(String, Vec<ModelOption>)>,
    query: String,
    selected: Option<IndexPath>,
    pub(super) confirmed: Option<ModelChoice>,
    pub(super) empty: String,
    pub(super) enabled: bool,
}
impl ModelDelegate {
    pub(super) fn filter(&mut self) {
        let mut groups = BTreeMap::<String, Vec<ModelOption>>::new();
        let query = self.query.to_lowercase();
        for model in &self.models {
            if [&model.identity.provider, &model.identity.id, &model.name]
                .iter()
                .any(|value| value.to_lowercase().contains(&query))
            {
                groups
                    .entry(model.identity.provider.clone())
                    .or_default()
                    .push(model.clone());
            }
        }
        self.groups = groups.into_iter().collect();
    }
}
impl ListDelegate for ModelDelegate {
    type Item = ListItem;
    fn perform_search(
        &mut self,
        query: &str,
        _: &mut Window,
        cx: &mut Context<ModelList>,
    ) -> Task<()> {
        self.query = query.to_owned();
        self.filter();
        self.selected = None;
        cx.notify();
        Task::ready(())
    }
    fn sections_count(&self, _: &App) -> usize {
        self.groups.len().max(1)
    }
    fn items_count(&self, section: usize, _: &App) -> usize {
        self.groups.get(section).map_or(0, |group| group.1.len())
    }
    fn render_section_header(
        &mut self,
        section: usize,
        _: &mut Window,
        cx: &mut Context<ModelList>,
    ) -> Option<impl IntoElement> {
        self.groups.get(section).map(|group| {
            div()
                .px(theme::spacing::MD)
                .py(theme::spacing::XS)
                .text_size(theme::typography::LABEL_SMALL.size)
                .line_height(theme::typography::LABEL_SMALL.line_height)
                .text_color(MaterialTokens::current(cx).on_surface_variant)
                .child(group.0.clone())
        })
    }
    fn render_item(
        &mut self,
        index: IndexPath,
        window: &mut Window,
        cx: &mut Context<ModelList>,
    ) -> Option<ListItem> {
        let tokens = MaterialTokens::current(cx);
        let model = self.groups.get(index.section)?.1.get(index.row)?;
        let pair = model.identity.clone();
        let confirmed = self.confirmed.as_ref() == Some(&pair);
        let owner = self.owner.clone();
        let enabled = self.enabled;
        Some(
            ListItem::new(SharedString::from(format!(
                "session-model-option-{}-{}-{}",
                model.identity.provider.len(),
                model.identity.provider,
                model.identity.id
            )))
            .role(gpui_kit::Role::ListBoxOption)
            .aria_label(format!(
                "{} / {} ({})",
                model.identity.provider, model.name, model.identity.id
            ))
            .aria_selected(confirmed)
            .check_icon(gpui_kit::assets::IconName::Check)
            .confirmed(confirmed)
            .disabled(!enabled)
            .px(theme::spacing::MD)
            .py(theme::spacing::SM)
            .rounded(theme::shape::ROW)
            .when(confirmed, |row| row.bg(tokens.primary_container))
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                if enabled {
                    let _ = owner.update(cx, |panel, cx| {
                        panel.confirm_setting(SettingsIntent::Model(pair.clone()), window, cx)
                    });
                }
            })
            .child(
                div()
                    .v_flex()
                    .w_full()
                    .min_w_0()
                    .max_w(
                        model_popup_width(window)
                            - theme::spacing::SM
                            - theme::spacing::MD * 2.
                            - theme::spacing::XL,
                    )
                    .child(
                        div()
                            .text_sm()
                            .line_height(theme::typography::BODY_SMALL.line_height)
                            .text_color(if enabled {
                                tokens.on_surface
                            } else {
                                tokens.on_surface_variant
                            })
                            .truncate()
                            .child(model.name.clone()),
                    )
                    .child(
                        div()
                            .text_size(theme::typography::LABEL_SMALL.size)
                            .line_height(theme::typography::LABEL_SMALL.line_height)
                            .text_color(tokens.on_surface_variant)
                            .truncate()
                            .child(model.identity.id.clone()),
                    ),
            ),
        )
    }
    fn render_empty(&mut self, _: &mut Window, cx: &mut Context<ModelList>) -> impl IntoElement {
        div()
            .px(theme::spacing::MD)
            .py(theme::spacing::SM)
            .text_sm()
            .line_height(theme::typography::BODY_SMALL.line_height)
            .text_color(MaterialTokens::current(cx).on_surface_variant)
            .child(self.empty.clone())
    }
    fn set_selected_index(
        &mut self,
        index: Option<IndexPath>,
        _: &mut Window,
        _: &mut Context<ModelList>,
    ) {
        self.selected = index;
    }
    fn confirm(&mut self, _: bool, window: &mut Window, cx: &mut Context<ModelList>) {
        if !self.enabled {
            return;
        }
        let pair = self
            .selected
            .and_then(|index| self.groups.get(index.section)?.1.get(index.row))
            .map(|model| model.identity.clone());
        if let Some(pair) = pair {
            let _ = self.owner.update(cx, |panel, cx| {
                panel.confirm_setting(SettingsIntent::Model(pair), window, cx)
            });
        }
    }
    fn cancel(&mut self, window: &mut Window, cx: &mut Context<ModelList>) {
        cx.stop_propagation();
        let _ = self.owner.update(cx, |panel, cx| {
            panel.model_open = false;
            panel.clear_model_search_later(window, cx);
            panel.model_trigger_focus.focus(window, cx);
            cx.notify();
        });
    }
}

pub(in crate::panel) fn new_model_list(
    owner: WeakEntity<SessionPanel>,
    window: &mut Window,
    cx: &mut Context<SessionPanel>,
) -> Entity<ModelList> {
    cx.new(|cx| {
        ListState::new(
            ModelDelegate {
                owner,
                models: vec![],
                groups: vec![],
                query: String::new(),
                selected: None,
                confirmed: None,
                empty: String::new(),
                enabled: true,
            },
            window,
            cx,
        )
        .searchable(true)
    })
}
