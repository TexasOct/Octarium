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
                        Button::new("retry-composer-completion")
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
                Button::new("retry-composer-completion")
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
mod tests {
    use super::trigger;
    #[test]
    fn completion_triggers_are_cursor_scoped_and_utf8_safe() {
        assert_eq!(
            trigger("请看 @src/文", "请看 @src/文".len()),
            Some(('@', 7..15, "src/文".into()))
        );
        assert_eq!(trigger("/agent tail", 6), Some(('/', 0..6, "agent".into())));
        assert!(trigger("text /agent", 11).is_none());
        assert!(trigger("email@example", 13).is_none());
    }
}

#[cfg(test)]
mod interaction_tests {
    use crate::panel::tests::{activate, focus_composer, paint, setup};
    use gpui_kit::{TestAppContext, test::TestWindowExt as _};

    #[gpui_kit::test]
    fn slash_completion_multiline_metadata_stays_inside_single_line_rows(cx: &mut TestAppContext) {
        use crate::theme;
        use gpui_kit::{px, size};
        use minipi_api::queries::SessionCommand;

        let (_, panel, cx) = setup(cx, 0);
        activate(&panel, true, cx);
        panel.update_in(cx, |panel, window, cx| {
            panel.set_composer_value("/".into(), window, cx);
            panel.composer_state.composer.update(cx, |editor, cx| {
                editor.set_selected_range(1..1, cx);
            });
        });
        cx.run_until_parked();
        focus_composer(&panel, cx);

        let metadata = [
            ("ctx-doctor", "Inspect\ncontext\nhealth\nnow"),
            ("index", " Index\r\nsource\tfiles "),
            ("insight", "洞察\u{3000}项目\n状态"),
            ("purge", "\tPurge\u{a0}cache\nentries"),
            (
                "a-very-long-extension-command-name-for-narrow-panes",
                "Status\nready",
            ),
            ("sixth", "Sixth command"),
            ("seventh", "Seventh command"),
            ("tail-command", "Tail\ncommand"),
        ]
        .into_iter()
        .map(|(name, description)| SessionCommand {
            name: name.into(),
            description: Some(description.into()),
            source: "extension".into(),
        })
        .collect::<Vec<_>>();
        panel.update(cx, |panel, cx| {
            let completion = &mut panel.composer_state.completion;
            completion.entries = metadata
                .iter()
                .map(|command| command.name.clone())
                .collect();
            completion.metadata = metadata.clone();
            completion.query = Some(('/', 0..1, String::new()));
            completion.selected = 0;
            completion.loading = false;
            completion.error = None;
            cx.notify();
        });

        let body = theme::typography::BODY_MEDIUM;
        let label = theme::typography::LABEL_MEDIUM;
        let epsilon = px(1.);
        for appearance in [
            theme::AppearancePreference::Light,
            theme::AppearancePreference::Dark,
        ] {
            cx.update(|window, cx| {
                theme::register_themes(cx);
                theme::apply_theme(theme::ThemePreset::Teal, appearance, window, cx);
            });
            for width in [360., 470., 1200.] {
                // The stock Root harness gives each session pane half the window.
                cx.simulate_resize(size(px(width * 2.), px(1600.)));
                for _ in 0..4 {
                    paint(&panel, cx);
                }
                cx.update(|window, _| {
                    let mut previous_bottom = None;
                    for ix in 0usize..5 {
                        let row = window.find(("composer-completion-item", ix)).bounds();
                        let name = window.find(("composer-completion-name", ix)).bounds();
                        let description = window
                            .find(("composer-completion-description", ix))
                            .bounds();
                        assert!(
                            description.size.height > px(0.)
                                && description.size.height <= label.line_height + epsilon,
                            "pane {width}, row {ix}: description must occupy one physical line; \
                             description={description:?}, row={row:?}"
                        );
                        assert!(
                            name.size.height > px(0.)
                                && name.size.height <= body.line_height + epsilon,
                            "pane {width}, row {ix}: name must occupy one physical line; \
                             name={name:?}, row={row:?}"
                        );
                        for bounds in [name, description] {
                            assert!(
                                bounds.top() >= row.top() - epsilon
                                    && bounds.bottom() <= row.bottom() + epsilon,
                                "pane {width}, row {ix}: text box {bounds:?} exceeds {row:?}"
                            );
                        }
                        if let Some(bottom) = previous_bottom {
                            assert!(row.top() >= bottom - epsilon);
                        }
                        previous_bottom = Some(row.bottom());
                    }
                    let detail = window
                        .find("composer-completion-detail-description")
                        .bounds();
                    assert!(
                        detail.size.height > label.line_height
                            && detail.size.height <= label.line_height * 3. + epsilon,
                        "selected command's original multiline detail must remain bounded \
                         separately from the list summary: {detail:?}"
                    );
                });
                panel.read_with(cx, |panel, cx| {
                    assert_eq!(panel.composer_state.completion.metadata, metadata);
                    assert_eq!(panel.composer_state.composer.read(cx).value().as_ref(), "/");
                });
            }
        }

        for _ in 0..7 {
            cx.update(|window, cx| window.press("down", cx));
        }
        for _ in 0..4 {
            paint(&panel, cx);
        }
        panel.read_with(cx, |panel, _| {
            assert_eq!(panel.composer_state.completion.selected, 7);
            assert_eq!(panel.composer_state.completion.metadata, metadata);
        });
        cx.update(|window, _| {
            let list = window.find("composer-completion-list").bounds();
            let row = window.find(("composer-completion-item", 7usize)).bounds();
            assert!(
                row.top() >= list.top() - epsilon && row.bottom() <= list.bottom() + epsilon,
                "keyboard-selected row must scroll fully into view: {row:?} in {list:?}"
            );
            for id in [
                ("composer-completion-name", 7_usize),
                ("composer-completion-description", 7_usize),
            ] {
                let text = window.find(id).bounds();
                assert!(
                    text.top() >= row.top() - epsilon && text.bottom() <= row.bottom() + epsilon,
                    "selected row text {text:?} exceeds {row:?}"
                );
            }
        });
        cx.update(|window, cx| window.press("tab", cx));
        panel.read_with(cx, |panel, cx| {
            assert_eq!(
                panel.composer_state.composer.read(cx).value().as_ref(),
                "/tail-command "
            );
            assert_eq!(panel.composer_state.completion.metadata, metadata);
        });
    }

    #[gpui_kit::test]
    fn completion_replaces_entire_token_preserving_following_prompt(cx: &mut TestAppContext) {
        let (_, panel, cx) = setup(cx, 0);
        for (text, cursor, name, expected) in [
            ("/agent tail", 3, "agent", "/agent tail"),
            ("@src/main.rs tail", 7, "src/main.rs", "@src/main.rs tail"),
        ] {
            panel.update_in(cx, |panel, window, cx| {
                panel.set_composer_value(text.into(), window, cx);
                panel.composer_state.completion.query = super::trigger(text, cursor);
                panel.composer_state.completion.entries = vec![name.into()];
                panel.composer_state.completion.selected = 0;
                panel.accept_completion(window, cx);
                assert_eq!(
                    panel.composer_state.composer.read(cx).value().as_ref(),
                    expected
                );
            });
        }
    }

    #[gpui_kit::test]
    fn marked_composition_keeps_every_completion_key_with_the_input(cx: &mut TestAppContext) {
        use gpui_kit::InputHandler as _;
        let (_, panel, cx) = setup(cx, 0);
        activate(&panel, true, cx);
        focus_composer(&panel, cx);
        panel.update_in(cx, |panel, window, cx| {
            let mut handler = gpui_kit::ElementInputHandler::new(
                panel.composer_state.composer.read(cx).input_bounds(),
                panel.composer_state.composer.clone(),
            );
            handler.replace_and_mark_text_in_range(None, "/ag", Some(3..3), window, cx);
            assert!(handler.marked_text_range(window, cx).is_some());
            panel.composer_state.completion.query = Some(('/', 0..3, "ag".into()));
            panel.composer_state.completion.entries = vec!["agent".into(), "agents".into()];
            for key in ["down", "up", "tab", "enter", "escape"] {
                panel.completion_action(key, window, cx);
                assert_eq!(panel.composer_state.completion.selected, 0);
                assert!(panel.composer_state.completion.query.is_some());
                assert_eq!(
                    panel.composer_state.composer.read(cx).value().as_ref(),
                    "/ag"
                );
            }
        });
    }

    #[gpui_kit::test]
    fn completion_tab_edits_without_submitting_and_escape_dismisses(cx: &mut TestAppContext) {
        let (_, panel, cx) = setup(cx, 0);
        activate(&panel, true, cx);
        focus_composer(&panel, cx);
        cx.update(|window, cx| window.input("/ag", cx));
        panel.update(cx, |panel, cx| {
            panel.composer_state.completion.query = Some(('/', 0..3, "ag".into()));
            panel.composer_state.completion.entries = vec!["agent".into(), "agents".into()];
            panel.composer_state.completion.loading = false;
            panel.composer_state.completion.error = None;
            cx.notify();
        });
        paint(&panel, cx);
        cx.update(|window, cx| window.press("down", cx));
        cx.update(|window, cx| window.press("tab", cx));
        assert_eq!(
            panel.update(cx, |panel, cx| panel
                .composer_state
                .composer
                .read(cx)
                .value()
                .to_string()),
            "/agents "
        );
        panel.update(cx, |panel, cx| {
            panel.composer_state.completion.query = Some(('@', 0..1, String::new()));
            cx.notify();
        });
        paint(&panel, cx);
        cx.update(|window, cx| window.press("escape", cx));
        assert!(panel.update(cx, |panel, _| {
            panel.composer_state.completion.query.is_none()
        }));
    }
}

#[cfg(test)]
mod lazy_start_tests {
    use super::*;
    use minipi_api::requests::{RequestQueue, RequestReceiver};
    use minipi_api::{
        Backend, BackendError, BackendId, Command, CommandResult, Query, QueryResult,
        RequestHandle, ServiceId, SessionKey, WorkspaceKey,
    };
    use std::sync::{Arc, Mutex};

    struct DiscoveryBackend {
        service: ServiceId,
        commands: RequestQueue<Command, CommandResult>,
        command_rx: Mutex<RequestReceiver<Command, CommandResult>>,
        queries: RequestQueue<Query, QueryResult>,
        query_rx: Mutex<RequestReceiver<Query, QueryResult>>,
    }
    impl DiscoveryBackend {
        fn new() -> Arc<Self> {
            let service = ServiceId {
                backend: BackendId::parse("completion").unwrap(),
                epoch: 1,
            };
            let (commands, command_rx) =
                RequestQueue::bounded(service.clone(), std::num::NonZeroUsize::new(16).unwrap());
            let (queries, query_rx) =
                RequestQueue::bounded(service.clone(), std::num::NonZeroUsize::new(16).unwrap());
            Arc::new(Self {
                service,
                commands,
                command_rx: Mutex::new(command_rx),
                queries,
                query_rx: Mutex::new(query_rx),
            })
        }
        fn key(&self) -> SessionKey {
            SessionKey {
                workspace: WorkspaceKey {
                    backend: self.service.backend.clone(),
                    workspace: minipi_domain::workspace::WorkspaceId::parse("workspace").unwrap(),
                },
                session: SessionId::new("completion"),
            }
        }
    }
    impl Backend for DiscoveryBackend {
        fn identity(&self) -> ServiceId {
            self.service.clone()
        }
        fn capabilities(&self) -> minipi_api::Capabilities {
            unreachable!()
        }
        fn command(&self, command: Command) -> Result<RequestHandle<CommandResult>, BackendError> {
            self.commands.submit(command)
        }
        fn query(&self, query: Query) -> Result<RequestHandle<QueryResult>, BackendError> {
            self.queries.submit(query)
        }
        fn snapshot_subscribe(
            &self,
            _: Vec<minipi_api::identity::ResourceKey>,
            _: Option<minipi_api::Wake>,
        ) -> Result<minipi_api::SnapshotSubscription, BackendError> {
            unreachable!()
        }
        fn cancel(
            &self,
            _: &minipi_api::RequestId,
        ) -> Result<minipi_api::Cancellation, BackendError> {
            panic!("UI dismissal must not cancel owned startup")
        }
    }

    #[gpui_kit::test]
    fn dormant_slash_typing_coalesces_startup_and_filters_actual_catalog(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        let (_, panel, cx) = crate::panel::tests::setup(cx, 0);
        let backend = DiscoveryBackend::new();
        panel.update(cx, |p, _| {
            p.completion_backend = Some((backend.clone(), backend.key()))
        });
        crate::panel::tests::activate(&panel, true, cx);
        crate::panel::tests::focus_composer(&panel, cx);
        use gpui_kit::test::TestWindowExt as _;
        for text in ["/", "a", "g"] {
            cx.update(|window, cx| window.input(text, cx));
        }
        let ensure = backend
            .command_rx
            .lock()
            .unwrap()
            .try_recv()
            .expect("first slash ensures runtime");
        assert!(matches!(
            ensure.payload,
            Command::EnsureSessionRuntime { .. }
        ));
        assert!(backend.command_rx.lock().unwrap().try_recv().is_err());
        assert!(backend.query_rx.lock().unwrap().try_recv().is_err());
        assert!(ensure.completion.begin_execution().unwrap());
        ensure
            .completion
            .complete(Ok(CommandResult::RuntimeAttached {
                lease: minipi_api::identity::RuntimeLease {
                    service: backend.service.clone(),
                    session: backend.key(),
                    generation: 7,
                },
            }))
            .unwrap();
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(60));
        cx.run_until_parked();
        let discovery = backend
            .query_rx
            .lock()
            .unwrap()
            .try_recv()
            .expect("discover after attach");
        assert!(matches!(
            discovery.payload,
            Query::SessionCommandCatalog { .. }
        ));
        assert!(discovery.completion.begin_execution().unwrap());
        discovery
            .completion
            .complete(Ok(QueryResult::SessionCommandCatalog(vec![
                "agent".into(),
                "help".into(),
            ])))
            .unwrap();
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(60));
        cx.run_until_parked();
        panel.update(cx, |p, _| {
            assert_eq!(p.composer_state.completion.entries, ["agent"]);
            assert!(!p.composer_state.completion.loading);
        });
        panel.update_in(cx, |p, window, cx| {
            p.set_composer_value("/h".into(), window, cx);
            p.composer_state
                .composer
                .update(cx, |e, cx| e.set_selected_range(2..2, cx));
            p.refresh_completion(cx);
            assert_eq!(p.composer_state.completion.entries, ["help"]);
        });
        assert!(
            backend.command_rx.lock().unwrap().try_recv().is_err(),
            "no Prompt or redundant Ensure"
        );
        assert!(
            backend.query_rx.lock().unwrap().try_recv().is_err(),
            "catalog reused"
        );
    }
    #[gpui_kit::test]
    fn slash_failure_retry_and_dismissal_keep_owned_startup_without_late_popup(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        let (_, panel, cx) = crate::panel::tests::setup(cx, 0);
        let backend = DiscoveryBackend::new();
        panel.update(cx, |p, _| {
            p.completion_backend = Some((backend.clone(), backend.key()))
        });
        crate::panel::tests::activate(&panel, true, cx);
        crate::panel::tests::focus_composer(&panel, cx);
        use gpui_kit::test::TestWindowExt as _;
        cx.update(|window, cx| window.input("/", cx));
        let first = backend.command_rx.lock().unwrap().try_recv().unwrap();
        first.completion.begin_execution().unwrap();
        first
            .completion
            .complete(Err(BackendError::new(
                minipi_api::ErrorCode::WorkerFailed,
                "start failed",
            )))
            .unwrap();
        cx.run_until_parked();
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(60));
        cx.run_until_parked();
        panel.update(cx, |p, cx| {
            assert!(
                p.composer_state
                    .completion
                    .error
                    .as_ref()
                    .unwrap()
                    .contains("start failed")
            );
            p.composer_state.completion.query = None;
            p.refresh_completion(cx);
        });
        let retry = backend.command_rx.lock().unwrap().try_recv().unwrap();
        panel.update_in(cx, |p, window, cx| {
            p.completion_action("escape", window, cx)
        });
        retry.completion.begin_execution().unwrap();
        retry
            .completion
            .complete(Ok(CommandResult::RuntimeAttached {
                lease: minipi_api::identity::RuntimeLease {
                    service: backend.service.clone(),
                    session: backend.key(),
                    generation: 7,
                },
            }))
            .unwrap();
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(60));
        cx.run_until_parked();
        let discovery = backend.query_rx.lock().unwrap().try_recv().unwrap();
        discovery.completion.begin_execution().unwrap();
        discovery
            .completion
            .complete(Ok(QueryResult::SessionCommandCatalog(vec![
                "actual".into(),
            ])))
            .unwrap();
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(60));
        cx.run_until_parked();
        panel.update(cx, |p, _| {
            assert!(p.composer_state.completion.query.is_none());
            assert!(p.composer_state.completion.entries.is_empty());
        });
        assert!(backend.command_rx.lock().unwrap().try_recv().is_err());
    }

    #[gpui_kit::test]
    fn slash_target_replacement_rejects_late_startup_before_discovery(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        let (_, panel, cx) = crate::panel::tests::setup(cx, 0);
        let backend = DiscoveryBackend::new();
        panel.update(cx, |p, _| {
            p.completion_backend = Some((backend.clone(), backend.key()))
        });
        crate::panel::tests::activate(&panel, true, cx);
        crate::panel::tests::focus_composer(&panel, cx);
        use gpui_kit::test::TestWindowExt as _;
        cx.update(|window, cx| window.input("/", cx));
        let first = backend.command_rx.lock().unwrap().try_recv().unwrap();
        panel.update(cx, |p, _| p.completion_backend = None);
        first.completion.begin_execution().unwrap();
        first
            .completion
            .complete(Ok(CommandResult::RuntimeAttached {
                lease: minipi_api::identity::RuntimeLease {
                    service: backend.service.clone(),
                    session: backend.key(),
                    generation: 7,
                },
            }))
            .unwrap();
        cx.run_until_parked();
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(60));
        cx.run_until_parked();
        assert!(backend.query_rx.lock().unwrap().try_recv().is_err());
        panel.update(cx, |p, _| {
            assert!(p.composer_state.completion.query.is_none());
            assert!(p.composer_state.completion.catalog.is_none());
        });
    }
    #[gpui_kit::test]
    fn attached_catalog_is_direct_and_runtime_exit_rejects_late_discovery(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        let (mut source, resource, panel, cx) = crate::panel::tests::setup_source(cx, 0);
        source.resource.attach_runtime(7).unwrap();
        source.publish(&resource, cx);
        let backend = DiscoveryBackend::new();
        panel.update(cx, |p, _| {
            p.completion_backend = Some((backend.clone(), backend.key()))
        });
        crate::panel::tests::activate(&panel, true, cx);
        crate::panel::tests::focus_composer(&panel, cx);
        use gpui_kit::test::TestWindowExt as _;
        cx.update(|window, cx| window.input("/", cx));
        cx.run_until_parked();
        assert!(backend.command_rx.lock().unwrap().try_recv().is_err());
        let discovery = backend.query_rx.lock().unwrap().try_recv().unwrap();
        source.resource.note_exit(Some(0));
        source.publish(&resource, cx);
        discovery.completion.begin_execution().unwrap();
        discovery
            .completion
            .complete(Ok(QueryResult::SessionCommandCatalog(vec![
                "old-generation".into(),
            ])))
            .unwrap();
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(60));
        cx.run_until_parked();
        panel.update(cx, |p, _| {
            assert!(p.composer_state.completion.catalog.is_none());
            assert!(p.composer_state.completion.query.is_none());
        });
    }
    #[gpui_kit::test]
    fn newer_runtime_before_ensure_receipt_cannot_leave_slash_loading(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        let (mut source, resource, panel, cx) = crate::panel::tests::setup_source(cx, 0);
        let backend = DiscoveryBackend::new();
        panel.update(cx, |p, _| {
            p.completion_backend = Some((backend.clone(), backend.key()))
        });
        crate::panel::tests::activate(&panel, true, cx);
        crate::panel::tests::focus_composer(&panel, cx);
        use gpui_kit::test::TestWindowExt as _;
        cx.update(|window, cx| window.input("/", cx));
        cx.run_until_parked();
        let ensure = backend.command_rx.lock().unwrap().try_recv().unwrap();
        ensure.completion.begin_execution().unwrap();
        ensure
            .completion
            .complete(Ok(CommandResult::RuntimeAttached {
                lease: minipi_api::identity::RuntimeLease {
                    service: backend.service.clone(),
                    session: backend.key(),
                    generation: 7,
                },
            }))
            .unwrap();
        // The newer runtime observation wins before the old Ensure receipt is polled.
        source.resource.attach_runtime(8).unwrap();
        source.publish(&resource, cx);
        cx.run_until_parked();
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(60));
        cx.run_until_parked();
        assert!(
            backend.query_rx.lock().unwrap().try_recv().is_err(),
            "no discovery from the old receipt"
        );
        panel.update(cx, |p, _| {
            assert!(
                !p.composer_state.completion.catalog_loading,
                "rejected owned task must release its pending catalog"
            );
            assert!(!p.composer_state.completion.loading);
            assert!(p.composer_state.completion.catalog.is_none());
        });
        cx.update(|window, cx| window.input("a", cx));
        cx.run_until_parked();
        let discovery = backend
            .query_rx
            .lock()
            .unwrap()
            .try_recv()
            .expect("next slash edit discovers the current generation");
        assert!(matches!(
            discovery.payload,
            Query::SessionCommandCatalog { .. }
        ));
        discovery.completion.begin_execution().unwrap();
        discovery
            .completion
            .complete(Ok(QueryResult::SessionCommandCatalog(vec![
                "actual".into(),
                "help".into(),
            ])))
            .unwrap();
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(60));
        cx.run_until_parked();
        panel.update(cx, |p, _| {
            assert!(
                p.composer_state
                    .completion
                    .entries
                    .contains(&"actual".into())
            );
            assert!(!p.composer_state.completion.loading);
            assert!(!p.composer_state.completion.catalog_loading);
            assert_eq!(p.composer_state.completion.catalog_generation, Some(8));
        });
        assert!(
            backend.command_rx.lock().unwrap().try_recv().is_err(),
            "attached replacement needs no Ensure or Prompt"
        );
        assert!(backend.query_rx.lock().unwrap().try_recv().is_err());
    }
    #[gpui_kit::test]
    fn rejected_old_ensure_cannot_clear_a_newer_catalog_load(cx: &mut gpui_kit::TestAppContext) {
        let (mut source, resource, panel, cx) = crate::panel::tests::setup_source(cx, 0);
        let backend = DiscoveryBackend::new();
        panel.update(cx, |p, _| {
            p.completion_backend = Some((backend.clone(), backend.key()))
        });
        crate::panel::tests::activate(&panel, true, cx);
        crate::panel::tests::focus_composer(&panel, cx);
        use gpui_kit::test::TestWindowExt as _;
        cx.update(|window, cx| window.input("/", cx));
        cx.run_until_parked();
        let ensure = backend.command_rx.lock().unwrap().try_recv().unwrap();
        ensure.completion.begin_execution().unwrap();
        ensure
            .completion
            .complete(Ok(CommandResult::RuntimeAttached {
                lease: minipi_api::identity::RuntimeLease {
                    service: backend.service.clone(),
                    session: backend.key(),
                    generation: 7,
                },
            }))
            .unwrap();
        source.resource.attach_runtime(8).unwrap();
        source.publish(&resource, cx);
        cx.run_until_parked();
        // A subsequent lifecycle change invalidates the old task and permits a new load.
        source.resource.note_exit(Some(0));
        source.resource.attach_runtime(9).unwrap();
        source.publish(&resource, cx);
        cx.run_until_parked();
        cx.update(|window, cx| window.input("a", cx));
        cx.run_until_parked();
        let discovery = backend.query_rx.lock().unwrap().try_recv().unwrap();
        let revision = panel.update(cx, |p, _| p.composer_state.completion.catalog_revision);
        // The old task now wakes and rejects its receipt while the new query is pending.
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(60));
        cx.run_until_parked();
        panel.update(cx, |p, _| {
            assert_eq!(p.composer_state.completion.catalog_revision, revision);
            assert!(p.composer_state.completion.catalog_loading);
            assert!(p.composer_state.completion.loading);
            assert_eq!(p.composer_state.completion.catalog_generation, Some(9));
        });
        assert!(matches!(
            discovery.payload,
            Query::SessionCommandCatalog { .. }
        ));
        discovery.completion.begin_execution().unwrap();
        discovery
            .completion
            .complete(Ok(QueryResult::SessionCommandCatalog(vec![
                "actual".into(),
            ])))
            .unwrap();
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(60));
        cx.run_until_parked();
        panel.update(cx, |p, _| {
            assert!(
                p.composer_state
                    .completion
                    .entries
                    .contains(&"actual".into())
            );
            assert!(!p.composer_state.completion.catalog_loading);
            assert!(!p.composer_state.completion.loading);
        });
        assert!(backend.command_rx.lock().unwrap().try_recv().is_err());
        assert!(backend.query_rx.lock().unwrap().try_recv().is_err());
    }
    #[gpui_kit::test]
    fn native_submission_uses_typed_compact_and_preserves_failed_draft(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        let (mut source, resource, panel, cx) = crate::panel::tests::setup_source(cx, 0);
        source.resource.attach_runtime(7).unwrap();
        source.publish(&resource, cx);
        let backend = DiscoveryBackend::new();
        panel.update_in(cx, |p, window, cx| {
            p.completion_backend = Some((backend.clone(), backend.key()));
            p.set_composer_value("/compact keep APIs".into(), window, cx);
            p.submit_draft(window, cx);
        });
        let command = backend.command_rx.lock().unwrap().try_recv().unwrap();
        assert!(
            matches!(&command.payload, Command::CompactSession { lease, custom_instructions: Some(text) } if lease.generation == 7 && text == "keep APIs")
        );
        assert!(backend.command_rx.lock().unwrap().try_recv().is_err());
        command.completion.begin_execution().unwrap();
        command
            .completion
            .complete(Err(BackendError::new(
                minipi_api::ErrorCode::Busy,
                "Stop work before compacting",
            )))
            .unwrap();
        cx.run_until_parked();
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(60));
        cx.run_until_parked();
        panel.update_in(cx, |p, window, cx| {
            assert_eq!(
                p.composer_state.composer.read(cx).value().as_ref(),
                "/compact keep APIs"
            );
            assert!(p.notice.is_some());
            p.submit_draft(window, cx);
        });
        let retry = backend.command_rx.lock().unwrap().try_recv().unwrap();
        retry.completion.begin_execution().unwrap();
        retry
            .completion
            .complete(Ok(CommandResult::Applied { revision: 0 }))
            .unwrap();
        cx.run_until_parked();
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(60));
        cx.run_until_parked();
        panel.update(cx, |p, cx| {
            assert!(p.composer_state.composer.read(cx).value().is_empty())
        });
    }

    #[gpui_kit::test]
    fn native_clear_acceptance_only_edits_and_submit_calls_new_session(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        let (_, panel, cx) = crate::panel::tests::setup(cx, 0);
        let created = std::rc::Rc::new(std::cell::Cell::new(0));
        let count = created.clone();
        panel.update_in(cx, |p, window, cx| {
            p.set_new_session_sink(std::rc::Rc::new(move |done, window, cx| {
                count.set(count.get() + 1);
                window.defer(cx, move |w, cx| done(Ok(()), w, cx));
            }));
            p.set_composer_value("/cl".into(), window, cx);
            p.composer_state.completion.query = Some(('/', 0..3, "cl".into()));
            p.composer_state.completion.entries = vec!["clear".into()];
            p.accept_completion(window, cx);
            assert_eq!(created.get(), 0);
            assert_eq!(
                p.composer_state.composer.read(cx).value().as_ref(),
                "/clear "
            );
            p.submit_draft(window, cx);
            assert_eq!(created.get(), 1);
            assert_eq!(
                p.composer_state.composer.read(cx).value().as_ref(),
                "/clear "
            );
        });
        cx.run_until_parked();
        panel.update_in(cx, |p, window, cx| {
            assert!(p.composer_state.composer.read(cx).value().is_empty());
            p.set_composer_value("/new unexpected".into(), window, cx);
            p.submit_draft(window, cx);
            assert_eq!(created.get(), 1);
            assert_eq!(
                p.composer_state.composer.read(cx).value().as_ref(),
                "/new unexpected"
            );
        });
    }

    #[gpui_kit::test]
    fn native_menu_precedence_and_abort_during_compact_preserve_routing(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        let (mut source, resource, panel, cx) = crate::panel::tests::setup_source(cx, 0);
        source.resource.attach_runtime(7).unwrap();
        source.publish(&resource, cx);
        let stopped = std::rc::Rc::new(std::cell::Cell::new(false));
        let stop = stopped.clone();
        panel.update_in(cx, |p, window, cx| {
            p.composer_state.completion.catalog = Some(vec![
                "compact".into(),
                "skill:design".into(),
                "extension".into(),
            ]);
            p.composer_state.completion.query = Some(('/', 0..1, "".into()));
            p.filter_commands();
            assert_eq!(
                &p.composer_state.completion.entries[..4],
                &["compact", "clear", "new", "abort"]
            );
            assert_eq!(
                p.composer_state
                    .completion
                    .entries
                    .iter()
                    .filter(|name| *name == "compact")
                    .count(),
                1
            );
            p.set_stop_sink(std::rc::Rc::new(move |_, _| stop.set(true)));
            p.composer_state.native_pending = true;
            p.set_composer_value("/abort".into(), window, cx);
            p.submit_draft(window, cx);
            assert!(stopped.get());
            assert!(p.composer_state.composer.read(cx).value().is_empty());
            p.composer_state.native_pending = false;
            p.set_composer_value("/clear".into(), window, cx);
            let image = minipi_domain::session::PromptImage {
                mime_type: "image/png".into(),
                data: "bytes".into(),
                display_name: None,
            };
            assert!(p.submit_native("/clear", &[image], window, cx));
            assert_eq!(
                p.composer_state.composer.read(cx).value().as_ref(),
                "/clear"
            );
            assert!(p.notice.is_some());
        });
    }
    #[gpui_kit::test]
    fn native_new_receipt_preserves_latest_editor_for_success_and_refusal(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        for accepted in [true, false] {
            let (_, panel, cx) = crate::panel::tests::setup(cx, 0);
            let pending = std::rc::Rc::new(std::cell::RefCell::new(
                None::<crate::panel::NewSessionCompletion>,
            ));
            let sink = pending.clone();
            panel.update_in(cx, |p, w, cx| {
                p.set_new_session_sink(std::rc::Rc::new(move |done, _, _| {
                    *sink.borrow_mut() = Some(done)
                }));
                p.set_composer_value("/new  ".into(), w, cx);
                p.submit_draft(w, cx);
                assert_eq!(
                    p.composer_state.composer.read(cx).value().as_ref(),
                    "/new  "
                );
                p.set_composer_value("latest edit".into(), w, cx);
                p.store_draft(cx);
            });
            let done = pending.borrow_mut().take().unwrap();
            cx.update(|w, cx| {
                done(
                    if accepted {
                        Ok(())
                    } else {
                        Err("registration refused".into())
                    },
                    w,
                    cx,
                )
            });
            panel.update(cx, |p, cx| {
                assert_eq!(
                    p.composer_state.composer.read(cx).value().as_ref(),
                    "latest edit"
                );
                assert!(!p.composer_state.native_pending);
                assert_eq!(p.notice.is_some(), !accepted);
            });
        }
    }
}
