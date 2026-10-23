//! Native composer actions bypass prompt delivery. Completion only inserts text.
use super::*;
use minipi_api::{Command, CommandResult, RequestPoll};

pub(super) const NATIVE_COMMANDS: &[(&str, &str)] = &[
    ("compact", "Compact context; optional instructions"),
    ("clear", "Start a blank session; keep previous history"),
    ("new", "Start a blank session; keep previous history"),
    ("abort", "Stop current work and restore queued text"),
];
fn parse(text: &str) -> Option<(&str, &str)> {
    let text = text.trim();
    let (name, args) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
    let name = name.strip_prefix('/')?;
    NATIVE_COMMANDS
        .iter()
        .any(|(n, _)| *n == name)
        .then_some((name, args.trim()))
}
impl SessionPanel {
    pub fn set_new_session_sink(&mut self, sink: NewSessionSink) {
        self.new_session_sink = Some(sink);
    }
    fn native_error(&mut self, detail: impl Into<String>, cx: &mut Context<Self>) {
        self.notice = Some(SessionNotice::error(UiText::verbatim(detail.into())));
        cx.notify();
    }
    fn finish_native_draft(
        &mut self,
        prompt: &str,
        slot: composer::DraftSlot,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.resource.update(cx, |resource, _| {
            resource.drafts_mut().replace_if_matches(
                slot.image_mode(),
                prompt,
                &[],
                String::new(),
                Vec::new(),
            );
        });
        let editor = self.composer_state.composer.read(cx).value().to_string();
        if let Some(value) = self
            .composer_state
            .draft_binding
            .accepted(slot, prompt, &editor)
        {
            self.set_composer_value(value, window, cx);
        }
        self.notice = None;
        self.load_draft(window, cx);
        cx.notify();
    }
    pub(super) fn submit_native(
        &mut self,
        prompt: &str,
        images: &[minipi_domain::session::PromptImage],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some((name, args)) = parse(prompt) else {
            return false;
        };
        if self.composer_state.native_pending && name != "abort" {
            return true;
        }
        if !images.is_empty() || self.attachments_loading() {
            self.native_error("Remove attachments before running a native command; attachments remain in this draft", cx);
            return true;
        }
        if name != "compact" && !args.is_empty() {
            self.native_error(format!("/{name} does not accept arguments"), cx);
            return true;
        }
        let slot = self.composer_state.draft_binding.slot();
        match name {
            "new" | "clear" => {
                let Some(sink) = self.new_session_sink.clone() else {
                    self.native_error("Cannot create a session in this workspace", cx);
                    return true;
                };
                self.composer_state.native_pending = true;
                let prompt = prompt.to_owned();
                let resource = self.resource.entity_id();
                let weak = cx.weak_entity();
                sink(
                    Box::new(move |result, window, cx| {
                        let _ = weak.update(cx, |panel, cx| {
                            panel.composer_state.native_pending = false;
                            if panel.resource.entity_id() != resource {
                                return;
                            }
                            match result {
                                Ok(()) => panel.finish_native_draft(&prompt, slot, window, cx),
                                Err(error) => panel.native_error(error, cx),
                            }
                        });
                    }),
                    window,
                    cx,
                );
            }
            "abort" => {
                if self.resource.read(cx).runtime_generation().is_none() {
                    self.native_error("No running session to stop", cx);
                } else if let Some(stop) = self.stop_sink.clone() {
                    stop(&self.session_id, cx);
                    self.finish_native_draft(prompt, slot, window, cx);
                } else {
                    self.native_error("Session stop is unavailable", cx);
                }
            }
            "compact" => {
                let Some((backend, session)) = self.completion_backend.clone() else {
                    self.native_error("Session backend is unavailable", cx);
                    return true;
                };
                let Some(generation) = self.resource.read(cx).runtime_generation() else {
                    self.native_error("Start the session before compacting", cx);
                    return true;
                };
                let lease = minipi_api::identity::RuntimeLease {
                    service: backend.identity(),
                    session: session.clone(),
                    generation,
                };
                let handle = match backend.command(Command::CompactSession {
                    lease,
                    custom_instructions: (!args.is_empty()).then(|| args.to_owned()),
                }) {
                    Ok(handle) => handle,
                    Err(error) => {
                        self.native_error(error.to_string(), cx);
                        return true;
                    }
                };
                self.composer_state.native_pending = true;
                self.notice = Some(SessionNotice::warning(UiText::verbatim(
                    "Compacting context…",
                )));
                cx.notify();
                let prompt = prompt.to_owned();
                let resource = self.resource.entity_id();
                let service = backend.identity();
                cx.spawn_in(window, async move |weak, cx| {
                    loop {
                        let result = handle.try_poll();
                        if matches!(result, Ok(RequestPoll::Pending)) {
                            cx.background_executor()
                                .timer(std::time::Duration::from_millis(30))
                                .await;
                            continue;
                        }
                        let _ = weak.update_in(cx, |panel, window, cx| {
                            panel.composer_state.native_pending = false;
                            let current = panel.resource.entity_id() == resource
                                && panel.resource.read(cx).runtime_generation() == Some(generation)
                                && panel.completion_backend.as_ref().is_some_and(
                                    |(backend, key)| {
                                        backend.identity() == service && key == &session
                                    },
                                );
                            if !current {
                                panel.native_error(
                                    "Session changed before compaction completed; draft retained",
                                    cx,
                                );
                                return;
                            }
                            match result {
                                Ok(RequestPoll::Ready(Ok(CommandResult::Applied { .. }))) => {
                                    panel.finish_native_draft(&prompt, slot, window, cx)
                                }
                                Ok(RequestPoll::Ready(Err(error))) | Err(error) => {
                                    panel.native_error(error.to_string(), cx)
                                }
                                _ => panel.native_error("Unexpected compaction response", cx),
                            }
                        });
                        break;
                    }
                })
                .detach();
            }
            _ => unreachable!(),
        }
        true
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn native_commands_match_complete_tokens_only() {
        assert_eq!(
            super::parse("/compact keep APIs"),
            Some(("compact", "keep APIs"))
        );
        assert_eq!(super::parse(" /clear "), Some(("clear", "")));
        for text in [
            "/compactness",
            "/newspaper",
            "explain /clear",
            "/skill:compact",
        ] {
            assert!(super::parse(text).is_none());
        }
    }
}
