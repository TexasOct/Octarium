//! Frontend-only search of registered workspaces and actually mounted tabs.
//! Saved/unmounted sessions are deliberately not presented as a global index.
use gpui_kit::{
    App, AppContext as _, InteractiveElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _,
    component::{
        Icon, StyledExt as _, WindowExt as _,
        command::{Command, CommandItem, CommandState},
    },
    div,
};
use octarium_component::search::{PopupSearch, PopupSearchEvent};
use octarium_domain::workspace::WorkspaceId;
use octarium_i18n::message::MessageId;
use octarium_ui_framework::{DockHost, PanelKey};
use octarium_ui_theme::{self as theme, MaterialTokens};

use super::*;

#[derive(Clone)]
struct SearchTarget {
    workspace: WorkspaceId,
    panel: Option<PanelKey>,
}
impl SearchTarget {
    fn element_id(&self) -> String {
        // Length-prefix the domain coordinates and include kind: IDs may
        // themselves contain separators or the literal word "workspace".
        let workspace = self.workspace.as_str();
        match &self.panel {
            Some(panel) => format!(
                "search-result-{}:{workspace}-{}:{}-{}:{}",
                workspace.len(),
                panel.kind().as_str().len(),
                panel.kind().as_str(),
                panel.id().len(),
                panel.id()
            ),
            None => format!("search-result-{}:{workspace}-workspace", workspace.len()),
        }
    }
}
#[derive(Clone)]
struct SearchEntry {
    target: SearchTarget,
    label: String,
    context: String,
}

pub(super) struct WorkspaceSearch {
    command: Entity<CommandState>,
    search: Entity<PopupSearch>,
    _query_events: Subscription,
    entries: Vec<SearchEntry>,
    empty: String,
    scope: String,
}
enum SearchEvent {
    Confirm(SearchTarget),
    Cancel,
}
impl gpui_kit::EventEmitter<SearchEvent> for WorkspaceSearch {}

impl Render for WorkspaceSearch {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let weak = cx.weak_entity();
        let empty = self.empty.clone();
        let query = self.search.read(cx).query(cx).trim().to_lowercase();
        let entries = self
            .entries
            .iter()
            .filter(|entry| {
                entry.label.to_lowercase().contains(&query)
                    || entry.context.to_lowercase().contains(&query)
            })
            .cloned()
            .collect::<Vec<_>>();
        div()
            .id("workspace-search")
            .test_support()
            .w_full()
            .min_w_0()
            .capture_action(
                cx.listener(|_, _: &gpui_kit::component::dialog::Cancel, _, cx| {
                    cx.stop_propagation();
                    cx.emit(SearchEvent::Cancel);
                }),
            )
            .child(self.search.clone())
            .child(
                Command::new(&self.command)
                    .searchable(false)
                    .bordered(false)
                    .max_h(gpui_kit::rems(22.))
                    .items(entries.iter().map(|entry| {
                        let label = entry.label.clone();
                        let context = entry.context.clone();
                        let id = entry.target.element_id();
                        let icon = match entry.target.panel.as_ref().map(|key| key.kind().as_str())
                        {
                            Some("file") => gpui_kit::assets::IconName::FileText,
                            Some(_) => gpui_kit::assets::IconName::MessageSquare,
                            None => gpui_kit::assets::IconName::GitBranch,
                        };
                        CommandItem::new()
                            .label(label.clone())
                            .keywords([context.clone()])
                            .child(move |_, cx| {
                                let tokens = MaterialTokens::current(cx);
                                div()
                                    .id(id.clone())
                                    .test_support()
                                    .aria_label(label.clone())
                                    .h_flex()
                                    .min_w_0()
                                    .gap_2()
                                    .child(Icon::new(icon).size(theme::typography::NAVIGATION_ICON))
                                    .child(
                                        div()
                                            .v_flex()
                                            .flex_1()
                                            .min_w_0()
                                            .child(div().truncate().child(label.clone()))
                                            .child(
                                                div()
                                                    .truncate()
                                                    .text_xs()
                                                    .text_color(tokens.on_surface_variant)
                                                    .child(context.clone()),
                                            ),
                                    )
                            })
                    }))
                    .empty(move |_, _, cx| {
                        div()
                            .id("workspace-search-empty")
                            .test_support()
                            .p_4()
                            .text_sm()
                            .text_color(MaterialTokens::current(cx).on_surface_variant)
                            .child(empty.clone())
                    })
                    .footer({
                        let scope = self.scope.clone();
                        move |_, _, cx| {
                            div()
                                .px_3()
                                .py_2()
                                .text_xs()
                                .text_color(MaterialTokens::current(cx).on_surface_variant)
                                .child(scope.clone())
                        }
                    })
                    .on_confirm(move |index, _, cx| {
                        if let Some(entry) = entries.get(index.row) {
                            let _ = weak.update(cx, |_, cx| {
                                cx.emit(SearchEvent::Confirm(entry.target.clone()))
                            });
                        }
                    }),
            )
    }
}

impl<R: Send + 'static, T: octarium_ui_terminal::runtime::TerminalRuntime> AppView<R, T> {
    pub(super) fn open_workspace_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.closing
            || self.switching
            || self.removal.is_some()
            || self.native_close.is_some()
            || window.has_active_dialog(cx)
        {
            return;
        }
        let Some(nav) = &self.navigator else { return };
        let mut entries = Vec::new();
        for project in nav.read(cx).projects() {
            for workspace in &project.workspaces {
                entries.push(SearchEntry {
                    target: SearchTarget {
                        workspace: workspace.id.clone(),
                        panel: None,
                    },
                    label: workspace.name.clone(),
                    context: project.display_name.clone(),
                });
                let features = self
                    .selected
                    .as_ref()
                    .filter(|features| {
                        features
                            .sessions
                            .read()
                            .typed_client_scope()
                            .is_some_and(|(key, _)| key.workspace == workspace.id)
                    })
                    .or_else(|| {
                        self.residents
                            .get(&workspace.id)
                            .map(|resident| &resident.features)
                    });
                if let Some(features) = features {
                    for (panel, fallback) in mounted_tabs(&features.dock, cx) {
                        let label = if panel.kind().as_str() == "session" {
                            features
                                .sessions
                                .summary(&octarium_domain::SessionId::new(panel.id()), cx)
                                .map(|summary| summary.display_name_or(&fallback).to_owned())
                                .unwrap_or(fallback)
                        } else {
                            fallback
                        };
                        entries.push(SearchEntry {
                            target: SearchTarget {
                                workspace: workspace.id.clone(),
                                panel: Some(panel),
                            },
                            label,
                            context: format!("{} / {}", project.display_name, workspace.name),
                        });
                    }
                }
            }
        }
        let locale = crate::hosting::preference_locale(
            self.settings.read(cx).preferences(),
            self.system_locale.as_ref(),
        );
        let mut i18n = octarium_i18n::I18n::new(locale);
        let title = i18n.tr(MessageId::NavigatorSearch, &[]);
        let search = cx.new(|cx| {
            let command = cx.new(|cx| CommandState::new(window, cx));
            let target = command.clone();
            let field = cx.new(|cx| {
                PopupSearch::new(
                    i18n.tr(MessageId::NavigatorSearchPlaceholder, &[]),
                    move |cx| {
                        use gpui_kit::Focusable as _;
                        target.read(cx).focus_handle(cx)
                    },
                    window,
                    cx,
                )
            });
            let query_events =
                cx.subscribe(&field, |_, _, event: &PopupSearchEvent, cx| match event {
                    PopupSearchEvent::Query(_) => cx.notify(),
                    PopupSearchEvent::Cancel => cx.emit(SearchEvent::Cancel),
                });
            WorkspaceSearch {
                command,
                search: field,
                _query_events: query_events,
                entries,
                empty: i18n.tr(MessageId::NavigatorSearchEmpty, &[]),
                scope: i18n.tr(MessageId::NavigatorSearchScope, &[]),
            }
        });
        let subscription = cx.subscribe_in(
            &search,
            window,
            |root, _, event: &SearchEvent, window, cx| {
                // Root restores the previous focus first; selecting the result then
                // transfers it to the destination instead of back to the trigger.
                window.close_dialog(cx);
                root.workspace_search = None;
                let SearchEvent::Confirm(target) = event else {
                    return;
                };
                if let Some(request) = root.navigation_request {
                    request(
                        root,
                        octarium_ui_workspace::navigation::NavigationIntent::SelectWorkspace(
                            target.workspace.clone(),
                        ),
                        window,
                        cx,
                    );
                    root.pending_search = target
                        .panel
                        .clone()
                        .map(|panel| (target.workspace.clone(), panel));
                    root.complete_search(window, cx);
                }
            },
        );
        let close = cx.weak_entity();
        let content = search.clone();
        window.open_dialog(cx, move |dialog, window, cx| {
            octarium_component::dialog::surface(dialog, cx)
                .title(title.clone())
                .w(window.rem_size() * 36.)
                .overlay_closable(true)
                .child(content.clone())
                .on_close({
                    let close = close.clone();
                    move |_, _, cx| {
                        let _ = close.update(cx, |root, _| root.workspace_search = None);
                    }
                })
        });
        let field = search.read(cx).search.clone();
        field.update(cx, |field, cx| field.focus(window, cx));
        self.workspace_search = Some((search, subscription));
    }

    pub(super) fn complete_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.switching {
            return;
        }
        let Some((workspace, panel)) = self.pending_search.take() else {
            return;
        };
        if !self.closing
            && let Some(features) = &self.selected
            && features
                .sessions
                .read()
                .typed_client_scope()
                .is_some_and(|(key, _)| key.workspace == workspace)
        {
            features.dock.select(&panel, window, cx);
        }
    }
}

fn mounted_tabs(host: &DockHost, cx: &App) -> Vec<(PanelKey, String)> {
    fn visit(
        state: &gpui_kit::component::dock::PanelState,
        host: &DockHost,
        out: &mut Vec<(PanelKey, String)>,
    ) {
        if let Ok(Some(key)) = host.registry().decode_key(state) {
            if matches!(key.kind().as_str(), "session" | "file")
                && host.registry().get(&key).is_some()
            {
                let label = std::path::Path::new(key.id()).file_name().map_or_else(
                    || key.id().to_owned(),
                    |name| name.to_string_lossy().into_owned(),
                );
                out.push((key, label));
            }
        } else {
            for child in &state.children {
                visit(child, host, out);
            }
        }
    }
    let snapshot = host.capture(cx);
    let mut out = Vec::new();
    visit(&snapshot.center, host, &mut out);
    for dock in [
        snapshot.left_dock.as_ref(),
        snapshot.right_dock.as_ref(),
        snapshot.bottom_dock.as_ref(),
    ]
    .into_iter()
    .flatten()
    {
        visit(dock.panel(), host, &mut out);
    }
    out
}
