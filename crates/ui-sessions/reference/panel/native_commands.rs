//! Native composer actions bypass prompt delivery. Completion only inserts text.
use octarium_api::{Command, CommandResult, RequestPoll};

use super::*;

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
    /// Application commands do not use the agent's prompt/queue admission. Keep
    /// their button eligibility aligned with Enter without granting prompt support.
    pub(in crate::panel) fn native_send_available(
        &self,
        prompt: &str,
        images: &[octarium_domain::session::PromptImage],
        cx: &Context<Self>,
    ) -> Option<bool> {
        use octarium_domain::session::prompt::{CommandTarget, targeted_command};
        let target = match targeted_command(prompt) {
            Ok(target) => target,
            Err(_) => return Some(false),
        };
        if target.is_some_and(|command| command.target() == CommandTarget::Agent) {
            return None;
        }
        let application = target.map(|command| command.native_text());
        let Some((name, args)) = parse(application.as_deref().unwrap_or(prompt)) else {
            return application.is_some().then_some(false);
        };
        let resource = self.resource.read(cx);
        if name == "compact" && !resource.supports_compaction() && application.is_none() {
            return None; // Bare Agent /compact still uses ordinary prompt admission.
        }
        Some(
            !resource.is_read_only_history()
                && !resource.transition_prepared()
                && matches!(resource.close_phase(), crate::resource::ClosePhase::Open)
                && (!self.composer_state.native_pending || name == "abort")
                && images.is_empty()
                && !self.attachments_loading()
                && (name == "compact" || args.is_empty())
                && match name {
                    "new" | "clear" => self.new_session_sink.is_some(),
                    "abort" => resource.runtime_generation().is_some() && self.stop_sink.is_some(),
                    "compact" => {
                        resource.supports_compaction()
                            && resource.runtime_generation().is_some()
                            && self.completion_backend.is_some()
                    }
                    _ => false,
                },
        )
    }

    pub fn set_new_session_sink(&mut self, sink: NewSessionSink) {
        self.new_session_sink = Some(sink);
    }
    fn native_error(&mut self, detail: impl Into<String>, cx: &mut Context<Self>) {
        self.show_command_failure(detail.into(), cx);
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
        self.set_notice(None, cx);
        self.load_draft(window, cx);
        cx.notify();
    }
    fn begin_compact(
        &mut self,
        instructions: Option<String>,
        clear: Option<(String, composer::DraftSlot)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.resource.read(cx).supports_compaction() {
            self.native_error(self.text(MessageId::SessionCompactUnsupported), cx);
            return false;
        }
        let Some((backend, session)) = self.completion_backend.clone() else {
            self.native_error("Session backend is unavailable", cx);
            return false;
        };
        let Some(generation) = self.resource.read(cx).runtime_generation() else {
            self.native_error("Start the session before compacting", cx);
            return false;
        };
        let lease = octarium_api::identity::RuntimeLease {
            service: backend.identity(),
            session: session.clone(),
            generation,
        };
        let handle = match backend.command(Command::CompactSession {
            lease,
            custom_instructions: instructions,
        }) {
            Ok(handle) => handle,
            Err(error) => {
                self.native_error(error.to_string(), cx);
                return false;
            }
        };
        self.composer_state.native_pending = true;
        // Actual compaction_start/end observations own the persistent Stream
        // item. Admission is not evidence of running; no transient banner here.
        cx.notify();
        let resource = self.resource.entity_id();
        let service = backend.identity();
        let mut clear = clear;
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
                        && panel
                            .completion_backend
                            .as_ref()
                            .is_some_and(|(backend, key)| {
                                backend.identity() == service && key == &session
                            });
                    if !current {
                        panel.native_error(
                            "Session changed before compaction completed; draft retained",
                            cx,
                        );
                        return;
                    }
                    match result {
                        Ok(RequestPoll::Ready(Ok(CommandResult::Applied { .. }))) => {
                            if let Some((prompt, slot)) = clear.take() {
                                panel.finish_native_draft(&prompt, slot, window, cx);
                            } else {
                                panel.set_notice(None, cx);
                                panel.load_draft(window, cx);
                                cx.notify();
                            }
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
        true
    }

    pub(super) fn maybe_dispatch_queued_compact(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.composer_state.native_pending {
            return;
        }
        let Some(queued) = self.composer_state.queued_compact.clone() else {
            return;
        };
        let ready = {
            let resource = self.resource.read(cx);
            !resource.is_read_only_history()
                && !resource.has_active_work()
                && resource.runtime_generation().is_some()
        };
        if !ready {
            return;
        }
        self.composer_state.queued_compact = None;
        if !self.begin_compact(queued.instructions.clone(), None, window, cx) {
            self.composer_state.queued_compact = Some(queued);
            cx.notify();
        }
    }

    pub(super) fn submit_native(
        &mut self,
        prompt: &str,
        images: &[octarium_domain::session::PromptImage],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        use octarium_domain::session::prompt::{CommandTarget, targeted_command};
        let target = match targeted_command(prompt) {
            Ok(target) => target,
            Err(_) => {
                self.native_error(self.text(MessageId::SessionCommandTargetInvalid), cx);
                return true;
            }
        };
        if target.is_some_and(|command| command.target() == CommandTarget::Agent) {
            // Never reinterpret an explicit Agent target as an application action.
            // The ordinary prompt owner revalidates capability, inventory and input.
            return false;
        }
        let application = target.map(|command| command.native_text());
        let Some((name, args)) = parse(application.as_deref().unwrap_or(prompt)) else {
            if application.is_some() {
                self.native_error(self.text(MessageId::SessionCommandTargetInvalid), cx);
                return true;
            }
            return false;
        };
        if name == "compact" && !self.resource.read(cx).supports_compaction() {
            if application.is_none() && self.agent_command_available("compact", cx) {
                // This Agent command is regular input, including attachments.
                // Keep normal draft custody, payload validation and delivery.
                return false;
            }
            self.native_error(self.text(MessageId::SessionCompactUnsupported), cx);
            return true;
        }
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
        if self.native_send_available(prompt, images, cx) != Some(true) {
            self.native_error(self.text(MessageId::SessionCommandRefused), cx);
            return true;
        }
        let slot = self.composer_state.draft_binding.slot();
        match name {
            "new" | "clear" => {
                self.composer_state.queued_compact = None;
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
                self.composer_state.queued_compact = None;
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
                // Pi has no queueable compact control command. Keep one local
                // intent visible while work is active, then send typed RPC only
                // after the retained resource is genuinely idle.
                let instructions = (!args.is_empty()).then(|| args.to_owned());
                if self.composer_state.queued_compact.is_some() {
                    if self.resource.read(cx).has_active_work() {
                        self.native_error("A context compaction is already queued", cx);
                        return true;
                    }
                    // The queued intent is already eligible; supersede it with
                    // this explicit idle submission rather than dispatching twice.
                    self.composer_state.queued_compact = None;
                }
                if self.resource.read(cx).has_active_work() {
                    if self.completion_backend.is_none()
                        || self.resource.read(cx).runtime_generation().is_none()
                    {
                        self.native_error("Start the session before compacting", cx);
                        return true;
                    }
                    self.composer_state.queued_compact = Some(QueuedCompact {
                        display: prompt.trim().to_owned(),
                        instructions,
                    });
                    self.finish_native_draft(prompt, slot, window, cx);
                    cx.notify();
                } else {
                    self.begin_compact(instructions, Some((prompt.to_owned(), slot)), window, cx);
                }
            }
            _ => unreachable!(),
        }
        true
    }
}

#[cfg(test)]
mod tests;
