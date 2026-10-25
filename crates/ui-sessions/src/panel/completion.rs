//! Completion reads the contained backend; accepting a command edits the draft only.
use super::*;
use gpui_kit::TestSupportExt as _;
use minipi_api::{Query, QueryResult, RequestPoll};

#[derive(Default)]
pub(super) struct Completion {
    owner: Option<(
        minipi_api::ServiceId,
        minipi_api::SessionKey,
        gpui_kit::EntityId,
    )>,
    generation: Option<u64>,
    catalog: Option<Vec<String>>,
    metadata: Vec<minipi_api::queries::SessionCommand>,
    catalog_generation: Option<u64>,
    catalog_loading: bool,
    catalog_revision: u64,
    query: Option<(char, std::ops::Range<usize>, String)>,
    revision: u64,
    entries: Vec<String>,
    selected: usize,
    loading: bool,
    scroll: gpui_kit::ScrollHandle,
    error: Option<String>,
}

fn trigger(text: &str, cursor: usize) -> Option<(char, std::ops::Range<usize>, String)> {
    let before = text.get(..cursor)?;
    let start = before
        .rfind(char::is_whitespace)
        .map_or(0, |ix| ix + before[ix..].chars().next().unwrap().len_utf8());
    let token = &before[start..];
    let kind = token.chars().next()?;
    if (kind == '/' && start == 0) || kind == '@' {
        let end = text[cursor..]
            .find(char::is_whitespace)
            .map_or(text.len(), |offset| cursor + offset);
        Some((kind, start..end, token[1..].to_owned()))
    } else {
        None
    }
}

impl SessionPanel {
    /// The retained panel/resource identifies an opening; text edits only change the filter.
    pub(super) fn sync_completion_runtime(&mut self, cx: &mut Context<Self>) {
        let owner = self
            .completion_backend
            .as_ref()
            .filter(|_| {
                matches!(
                    self.resource.read(cx).close_phase(),
                    crate::resource::ClosePhase::Open
                )
            })
            .map(|(backend, session)| {
                (
                    backend.identity(),
                    session.clone(),
                    self.resource.entity_id(),
                )
            });
        let generation = self.resource.read(cx).runtime_generation();
        let changed = self.composer_state.completion.owner != owner
            || (self.composer_state.completion.generation != generation
                && !(self.composer_state.completion.generation.is_none()
                    && generation.is_some()
                    && ((self.composer_state.completion.catalog_loading
                        && self.composer_state.completion.catalog_generation.is_none())
                        || generation == self.composer_state.completion.catalog_generation)));
        if changed {
            self.composer_state.completion.catalog_revision += 1;
            self.composer_state.completion.catalog = None;
            self.composer_state.completion.metadata.clear();
            self.composer_state.completion.catalog_generation = None;
            self.composer_state.completion.catalog_loading = false;
            self.composer_state.completion.query = None;
            self.composer_state.completion.entries.clear();
            self.composer_state.completion.error = None;
            self.composer_state.completion.loading = false;
            self.composer_state.completion.revision += 1;
        }
        self.composer_state.completion.owner = owner;
        self.composer_state.completion.generation = generation;
    }

    fn filter_commands(&mut self) {
        if let Some(('/', _, filter)) = &self.composer_state.completion.query {
            let mut names: Vec<String> = super::native_commands::NATIVE_COMMANDS
                .iter()
                .map(|(name, _)| (*name).into())
                .collect();
            if let Some(catalog) = &self.composer_state.completion.catalog {
                for name in catalog {
                    if !names.contains(name) {
                        names.push(name.clone());
                    }
                }
            }
            self.composer_state.completion.entries = names
                .into_iter()
                .filter(|name| name.to_lowercase().contains(&filter.to_lowercase()))
                .collect();
            self.composer_state.completion.loading = self.composer_state.completion.catalog_loading;
        }
    }

    fn load_commands(&mut self, cx: &mut Context<Self>) {
        self.filter_commands();
        if self.composer_state.completion.catalog.is_some()
            || self.composer_state.completion.catalog_loading
        {
            return;
        }
        let Some((backend, session)) = self.completion_backend.clone() else {
            return;
        };
        // Admission owns startup. Dropping this UI observer never cancels that work.
        let ensure = if self.resource.read(cx).runtime_generation().is_none() {
            match backend.command(minipi_api::Command::EnsureSessionRuntime {
                session: session.clone(),
            }) {
                Ok(handle) => Some(handle),
                Err(error) => {
                    self.composer_state.completion.error = Some(error.to_string());
                    return;
                }
            }
        } else {
            None
        };
        self.composer_state.completion.catalog_generation =
            self.resource.read(cx).runtime_generation();
        self.composer_state.completion.catalog_loading = true;
        self.composer_state.completion.loading = true;
        self.composer_state.completion.catalog_revision += 1;
        let revision = self.composer_state.completion.catalog_revision;
        let owner = self.composer_state.completion.owner.clone();
        cx.spawn(async move |weak, cx| {
            let current = |panel: &mut SessionPanel, cx: &mut Context<SessionPanel>| {
                panel.sync_completion_runtime(cx);
                panel.composer_state.completion.catalog_revision == revision
                    && panel.composer_state.completion.owner == owner
            };
            let result = async {
                if let Some(handle) = ensure {
                    loop {
                        if !weak.update(cx, current).unwrap_or(false) {
                            return None;
                        }
                        match handle.try_poll() {
                            Ok(RequestPoll::Pending) => {
                                cx.background_executor()
                                    .timer(std::time::Duration::from_millis(30))
                                    .await
                            }
                            Ok(RequestPoll::Ready(Ok(
                                minipi_api::CommandResult::RuntimeAttached { lease },
                            ))) => {
                                let valid = weak
                                    .update(cx, |panel, cx| {
                                        if !current(panel, cx)
                                            || panel
                                                .resource
                                                .read(cx)
                                                .runtime_generation()
                                                .is_some_and(|generation| {
                                                    generation != lease.generation
                                                })
                                        {
                                            return false;
                                        }
                                        panel.composer_state.completion.catalog_generation =
                                            Some(lease.generation);
                                        true
                                    })
                                    .unwrap_or(false);
                                if !valid {
                                    return None;
                                }
                                break;
                            }
                            Ok(RequestPoll::Ready(Err(error))) | Err(error) => {
                                return Some(Err(error.to_string()));
                            }
                            _ => return Some(Err("Unexpected runtime response".into())),
                        }
                    }
                }
                if !weak.update(cx, current).unwrap_or(false) {
                    return None;
                }
                let handle = match backend.query(Query::SessionCommandCatalog { session }) {
                    Ok(handle) => handle,
                    Err(error) => return Some(Err(error.to_string())),
                };
                loop {
                    if !weak.update(cx, current).unwrap_or(false) {
                        return None;
                    }
                    match handle.try_poll() {
                        Ok(RequestPoll::Pending) => {
                            cx.background_executor()
                                .timer(std::time::Duration::from_millis(30))
                                .await
                        }
                        Ok(RequestPoll::Ready(Ok(QueryResult::SessionCommandCatalog(
                            commands,
                        )))) => {
                            return Some(Ok(commands));
                        }
                        Ok(RequestPoll::Ready(Err(error))) | Err(error) => {
                            return Some(Err(error.to_string()));
                        }
                        _ => return Some(Err("Unexpected discovery response".into())),
                    }
                }
            }
            .await;
            let _ = weak.update(cx, |panel, cx| {
                // A rejected receipt may still own the pending slot. Only that
                // owner may release it; an older task cannot clear a newer load.
                if !current(panel, cx) {
                    return;
                }
                panel.composer_state.completion.catalog_loading = false;
                let slash = panel
                    .composer_state
                    .completion
                    .query
                    .as_ref()
                    .is_some_and(|q| q.0 == '/');
                if slash {
                    panel.composer_state.completion.loading = false;
                }
                match result {
                    Some(Ok(names)) => {
                        panel.composer_state.completion.catalog =
                            Some(names.iter().map(|c| c.name.clone()).collect());
                        panel.composer_state.completion.metadata = names;
                        panel.filter_commands();
                    }
                    Some(Err(error)) if slash => {
                        panel.composer_state.completion.error = Some(error)
                    }
                    Some(Err(_)) => {}
                    None => {
                        panel.composer_state.completion.catalog_revision += 1;
                        panel.composer_state.completion.catalog = None;
                        panel.composer_state.completion.catalog_generation = None;
                        if slash {
                            panel.composer_state.completion.query = None;
                            panel.composer_state.completion.entries.clear();
                            panel.composer_state.completion.error = None;
                            panel.composer_state.completion.revision += 1;
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn refresh_completion(&mut self, cx: &mut Context<Self>) {
        self.sync_completion_runtime(cx);
        if self.composer_state.completion.owner.is_none() {
            return;
        }
        let editor = self.composer_state.composer.read(cx);
        let query = trigger(&editor.value(), editor.cursor());
        if self.composer_state.completion.query == query {
            return;
        }
        self.composer_state.completion.revision += 1;
        self.composer_state.completion.query = query.clone();
        self.composer_state.completion.entries.clear();
        self.composer_state.completion.selected = 0;
        self.composer_state.completion.error = None;
        self.composer_state.completion.loading = false;
        let Some((kind, _, filter)) = query else {
            return;
        };
        let Some((backend, session)) = self.completion_backend.clone() else {
            self.composer_state.completion.error = Some("Session discovery is unavailable".into());
            return;
        };
        if kind == '/' {
            self.load_commands(cx);
            return;
        }
        let (query, prefix) = {
            let parent = filter.rsplit_once('/').map(|(parent, _)| parent.to_owned());
            let path = match parent
                .as_ref()
                .map(minipi_domain::workspace::WorkspaceFileId::new)
                .transpose()
            {
                Ok(path) => path,
                Err(error) => {
                    self.composer_state.completion.error = Some(error.to_string());
                    return;
                }
            };
            (
                Query::ListDirectory {
                    workspace: session.workspace,
                    path,
                },
                parent.map(|p| format!("{p}/")).unwrap_or_default(),
            )
        };
        let handle = match backend.query(query) {
            Ok(handle) => handle,
            Err(error) => {
                self.composer_state.completion.error = Some(error.to_string());
                return;
            }
        };
        self.composer_state.completion.loading = true;
        let revision = self.composer_state.completion.revision;
        cx.spawn(async move |weak, cx| {
            loop {
                let result = handle.try_poll();
                if matches!(result, Ok(RequestPoll::Pending)) {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(30))
                        .await;
                    if weak
                        .update(cx, |panel, _| {
                            panel.composer_state.completion.revision != revision
                        })
                        .unwrap_or(true)
                    {
                        break;
                    }
                    continue;
                }
                let _ = weak.update(cx, |panel, cx| {
                    if panel.composer_state.completion.revision != revision {
                        return;
                    }
                    panel.composer_state.completion.loading = false;
                    match result {
                        Ok(RequestPoll::Ready(Ok(QueryResult::Directory(entries)))) => {
                            panel.composer_state.completion.entries = entries
                                .into_iter()
                                .map(|entry| {
                                    format!(
                                        "{}{}{}",
                                        prefix,
                                        entry.name,
                                        if entry.is_directory { "/" } else { "" }
                                    )
                                })
                                .filter(|name| name.to_lowercase().contains(&filter.to_lowercase()))
                                .collect();
                            panel.composer_state.completion.entries.sort();
                        }
                        Ok(RequestPoll::Ready(Err(error))) | Err(error) => {
                            panel.composer_state.completion.error = Some(error.to_string())
                        }
                        _ => {
                            panel.composer_state.completion.error =
                                Some("Unexpected discovery response".into())
                        }
                    }
                    cx.notify();
                });
                break;
            }
        })
        .detach();
    }

    fn accept_completion(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(value) = self
            .composer_state
            .completion
            .entries
            .get(self.composer_state.completion.selected)
            .cloned()
        else {
            return;
        };
        let Some((kind, range, _)) = self.composer_state.completion.query.clone() else {
            return;
        };
        let mut text = self.composer_state.composer.read(cx).value().to_string();
        let insert = format!(
            "{kind}{value}{}",
            if value.ends_with('/') || text[range.end..].starts_with(char::is_whitespace) {
                ""
            } else {
                " "
            }
        );
        text.replace_range(range.clone(), &insert);
        let cursor = range.start + insert.len();
        self.set_composer_value(text, window, cx);
        self.composer_state.composer.update(cx, |editor, cx| {
            editor.set_selected_range(cursor..cursor, cx)
        });
        self.composer_state.completion.query = None;
        self.composer_state.completion.entries.clear();
        self.composer_state.completion.revision += 1;
        self.composer_focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    pub(super) fn completion_key(
        &mut self,
        event: &gpui_kit::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.completion_action(&event.keystroke.key, window, cx);
    }

    pub(super) fn completion_action(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.composer_state.completion.query.is_none() {
            return;
        }
        {
            use gpui_kit::InputHandler as _;
            let mut handler = gpui_kit::ElementInputHandler::new(
                self.composer_state.composer.read(cx).input_bounds(),
                self.composer_state.composer.clone(),
            );
            if handler.marked_text_range(window, cx).is_some() {
                return;
            }
        }
        match key {
            "escape" => {
                self.composer_state.completion.entries.clear();
                self.composer_state.completion.query = None;
                self.composer_state.completion.revision += 1;
            }
            "up" if !self.composer_state.completion.entries.is_empty() => {
                self.composer_state.completion.selected =
                    self.composer_state.completion.selected.saturating_sub(1)
            }
            "down" if !self.composer_state.completion.entries.is_empty() => {
                self.composer_state.completion.selected = (self.composer_state.completion.selected
                    + 1)
                .min(self.composer_state.completion.entries.len() - 1)
            }
            "tab" | "enter" if !self.composer_state.completion.entries.is_empty() => {
                self.accept_completion(window, cx)
            }
            _ => return,
        }
        self.composer_state
            .completion
            .scroll
            .scroll_to_item(self.composer_state.completion.selected);
        cx.stop_propagation();
        window.prevent_default();
        cx.notify();
    }

    pub(super) fn render_completion(
        &self,
        tokens: &MaterialTokens,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mut menu = div()
            .id("composer-completion")
            .test_support()
            .v_flex()
            .min_w_0();
        if self.composer_state.completion.query.is_none() {
            return menu;
        }
        if self
            .composer_state
            .completion
            .query
            .as_ref()
            .is_some_and(|query| query.0 == '/')
        {
            use gpui_kit::component::scroll::ScrollableElement as _;

            let completion = &self.composer_state.completion;
            let body = theme::typography::BODY_MEDIUM;
            let metadata = theme::typography::LABEL_MEDIUM;
            let description = |name: &str| {
                super::native_commands::NATIVE_COMMANDS
                    .iter()
                    .find(|(native, _)| *native == name)
                    .map(|(_, description)| *description)
                    .or_else(|| {
                        completion
                            .metadata
                            .iter()
                            .find(|command| command.name == name)
                            .and_then(|command| command.description.as_deref())
                    })
                    .unwrap_or("")
                    .to_owned()
            };
            let card = || {
                div()
                    .v_flex()
                    .w_full()
                    .min_w_0()
                    .overflow_hidden()
                    .rounded(theme::shape::ROW)
                    .border_1()
                    .border_color(tokens.outline_variant)
                    .bg(tokens.surface_container_low)
                    .text_color(tokens.on_surface)
            };
            menu = menu
                .w_full()
                .max_w(theme::sizing::SESSION_CONTENT_MAX_WIDTH)
                .mx_auto()
                .flex_shrink_0()
                .gap(theme::spacing::XS)
                .on_mouse_down_out(cx.listener(|panel, _, _, cx| {
                    panel.composer_state.completion.query = None;
                    panel.composer_state.completion.revision += 1;
                    cx.notify();
                }));
            if let Some(name) = completion.entries.get(completion.selected) {
                menu = menu.child(
                    card()
                        .id("composer-completion-detail")
                        .test_support()
                        .flex_shrink_0()
                        .p(theme::spacing::MD)
                        .child(
                            div()
                                .min_w_0()
                                .text_size(body.size)
                                .line_height(body.line_height)
                                .truncate()
                                .child(format!("/{name}")),
                        )
                        .child(
                            div()
                                .id("composer-completion-detail-description")
                                .test_support()
                                .min_w_0()
                                .max_h(metadata.line_height * 3.)
                                .text_size(metadata.size)
                                .line_height(metadata.line_height)
                                .text_color(tokens.on_surface_variant)
                                .line_clamp(3)
                                .overflow_hidden()
                                .child(description(name)),
                        ),
                );
            }
            if completion.loading && completion.entries.is_empty() {
                return menu.child(
                    card()
                        .p(theme::spacing::MD)
                        .child(self.locale.text(MessageId::SessionSettingsLoading)),
                );
            }
            if let Some(error) = &completion.error {
                menu = menu.child(
                    card().p(theme::spacing::MD).child(error.clone()).child(
                        minipi_component::controls::button("retry-composer-completion")
                            .label(self.locale.text(MessageId::SessionSettingsRetry))
                            .on_click(cx.listener(|panel, _, _, cx| {
                                panel.composer_state.completion.query = None;
                                panel.refresh_completion(cx);
                                cx.notify();
                            })),
                    ),
                );
            }
            if completion.entries.is_empty() {
                return menu.child(card().p(theme::spacing::MD).child("No matches"));
            }
            let mut list = card()
                .id("composer-completion-list")
                .test_support()
                .flex_shrink_0()
                .max_h(px(220.))
                .overflow_y_scroll()
                .track_scroll(&completion.scroll);
            for (ix, name) in completion.entries.iter().enumerate() {
                // No-wrap still preserves hard line breaks; normalize only the list summary.
                let summary = description(name)
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ");
                list = list.child(
                    div()
                        .id(("composer-completion-item", ix))
                        .test_support()
                        .w_full()
                        .min_w_0()
                        .h(px(36.))
                        .flex_shrink_0()
                        .overflow_hidden()
                        .px(theme::spacing::MD)
                        .h_flex()
                        .items_center()
                        .bg(if ix == completion.selected {
                            tokens.surface_container_high
                        } else {
                            tokens.surface_container_low
                        })
                        .child(
                            div()
                                .h_flex()
                                .items_baseline()
                                .w_full()
                                .min_w_0()
                                .gap(theme::spacing::SM)
                                .child(
                                    div()
                                        .id(("composer-completion-name", ix))
                                        .test_support()
                                        .min_w_0()
                                        .flex_shrink_0()
                                        .max_w(gpui_kit::relative(0.6))
                                        .text_size(body.size)
                                        .line_height(body.line_height)
                                        .truncate()
                                        .child(format!("/{name}")),
                                )
                                .child(
                                    div()
                                        .id(("composer-completion-description", ix))
                                        .test_support()
                                        .flex_1()
                                        .min_w_0()
                                        .text_size(metadata.size)
                                        .line_height(metadata.line_height)
                                        .text_color(tokens.on_surface_variant)
                                        .truncate()
                                        .child(summary),
                                ),
                        )
                        .on_mouse_down(
                            gpui_kit::MouseButton::Left,
                            cx.listener(move |panel, _, window, cx| {
                                panel.composer_state.completion.selected = ix;
                                panel.accept_completion(window, cx);
                                cx.stop_propagation();
                            }),
                        ),
                );
            }
            return menu.child(list.vertical_scrollbar(&completion.scroll));
        }
        menu = menu
            .w_full()
            .max_h(gpui_kit::px(160.))
            .overflow_y_scroll()
            .track_scroll(&self.composer_state.completion.scroll)
            .rounded(theme::shape::ROW)
            .bg(tokens.surface_container_low)
            .p(theme::spacing::XS)
            .on_mouse_down_out(cx.listener(|panel, _, _, cx| {
                panel.composer_state.completion.query = None;
                panel.composer_state.completion.revision += 1;
                cx.notify();
            }));
        if self.composer_state.completion.loading
            && self.composer_state.completion.entries.is_empty()
        {
            return menu.child(self.locale.text(MessageId::SessionSettingsLoading));
        }
        if let Some(error) = &self.composer_state.completion.error {
            menu = menu.child(error.clone()).child(
                minipi_component::controls::button("retry-composer-completion")
                    .label(self.locale.text(MessageId::SessionSettingsRetry))
                    .on_click(cx.listener(|panel, _, _, cx| {
                        panel.composer_state.completion.query = None;
                        panel.refresh_completion(cx);
                        cx.notify();
                    })),
            );
        }
        if self.composer_state.completion.entries.is_empty() {
            return menu.child("No matches");
        }
        for (ix, name) in self.composer_state.completion.entries.iter().enumerate() {
            menu = menu.child(
                div()
                    .id(("composer-completion-item", ix))
                    .test_support()
                    .px(theme::spacing::SM)
                    .py(theme::spacing::XS)
                    .rounded(theme::shape::CONTROL)
                    .bg(if ix == self.composer_state.completion.selected {
                        tokens.primary_container
                    } else {
                        tokens.surface_container_low
                    })
                    .h_flex()
                    .gap(theme::spacing::SM)
                    .child(
                        gpui_kit::component::Icon::new(
                            if self
                                .composer_state
                                .completion
                                .query
                                .as_ref()
                                .is_some_and(|q| q.0 == '/')
                            {
                                if super::native_commands::NATIVE_COMMANDS
                                    .iter()
                                    .any(|(n, _)| n == name)
                                {
                                    gpui_kit::assets::IconName::Settings2
                                } else if self
                                    .composer_state
                                    .completion
                                    .metadata
                                    .iter()
                                    .any(|c| &c.name == name && c.source == "skill")
                                {
                                    gpui_kit::assets::IconName::FileText
                                } else if self
                                    .composer_state
                                    .completion
                                    .metadata
                                    .iter()
                                    .any(|c| &c.name == name && c.source == "prompt")
                                {
                                    gpui_kit::assets::IconName::File
                                } else {
                                    gpui_kit::assets::IconName::Terminal
                                }
                            } else if name.ends_with('/') {
                                gpui_kit::assets::IconName::Folder
                            } else {
                                gpui_kit::assets::IconName::File
                            },
                        )
                        .size_4(),
                    )
                    .child(div().v_flex().child(name.clone()).child({
                        let builtin = super::native_commands::NATIVE_COMMANDS
                            .iter()
                            .find(|(n, _)| n == name);
                        let metadata = self
                            .composer_state
                            .completion
                            .metadata
                            .iter()
                            .find(|c| &c.name == name);
                        if let Some((_, description)) = builtin {
                            format!("Native · {description}")
                        } else if let Some(command) = metadata {
                            format!(
                                "{} · {}",
                                command.source,
                                command.description.as_deref().unwrap_or("")
                            )
                        } else {
                            String::new()
                        }
                    }))
                    .on_mouse_down(
                        gpui_kit::MouseButton::Left,
                        cx.listener(move |panel, _, window, cx| {
                            panel.composer_state.completion.selected = ix;
                            panel.accept_completion(window, cx);
                            cx.stop_propagation();
                        }),
                    ),
            );
        }
        menu
    }
}

#[cfg(test)]
mod tests;
