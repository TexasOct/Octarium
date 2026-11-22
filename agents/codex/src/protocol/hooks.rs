//! Codex lifecycle observations are not tool receipts or approval authority.
use std::collections::VecDeque;

use octarium_domain::session::hook::{HookEntry, HookEntryKind, HookObservation, HookState};

use super::*;

#[cfg(test)]
mod tests;

const MAX_HOOKS: usize = 128;
const MAX_HOOK_BYTES: usize = 512 * 1024;

/// Internal hook bookkeeping never becomes a neutral transcript fact.
/// Keep a bounded FIFO of exact envelopes for adapter diagnostics only. Unlike
/// published run retention, evicting this log claims nothing about run state.
#[derive(Default)]
pub(super) struct InternalHooks {
    records: VecDeque<(Value, usize)>,
    bytes: usize,
    omitted: u64,
}

impl InternalHooks {
    fn record(&mut self, method: &str, params: &Value) {
        let envelope = json!({"method": method, "params": params});
        let Ok(bytes) = serde_json::to_vec(&envelope).map(|encoded| encoded.len()) else {
            self.omitted = self.omitted.saturating_add(1);
            return;
        };
        if bytes > 64 * 1024 {
            self.omitted = self.omitted.saturating_add(1);
            return;
        }
        while self.records.len() >= MAX_HOOKS || self.bytes + bytes > MAX_HOOK_BYTES {
            let Some((_, removed)) = self.records.pop_front() else {
                break;
            };
            self.bytes -= removed;
            self.omitted = self.omitted.saturating_add(1);
        }
        self.records.push_back((envelope, bytes));
        self.bytes += bytes;
    }
}

fn decode(params: &Value, thread: &str, live: bool) -> Option<HookObservation> {
    if params["threadId"].as_str() != Some(thread) {
        return None;
    }
    let turn = match params.get("turnId") {
        None | Some(Value::Null) => None,
        Some(value) => Some(token(value)?),
    };
    let run = &params["run"];
    let id = token(&run["id"])?;
    let event = token(&run["eventName"])?;
    if !matches!(
        event,
        "preModelRequest"
            | "postModelRequest"
            | "permissionRequest"
            | "preCompact"
            | "postCompact"
            | "sessionStart"
            | "sessionEnd"
            | "subagentStart"
            | "subagentStop"
            | "interrupt"
    ) || !matches!(
        run["handlerType"].as_str()?,
        "command" | "mcpTool" | "prompt" | "agent"
    ) || !matches!(run["executionMode"].as_str()?, "sync" | "async")
        || !matches!(run["scope"].as_str()?, "thread" | "turn")
        || run["sourcePath"]
            .as_str()
            .is_none_or(|path| !std::path::Path::new(path).is_absolute())
        || run["displayOrder"].as_u64().is_none()
        || run["startedAt"].as_i64().is_none()
    {
        return None;
    }
    for field in ["completedAt", "durationMs"] {
        if run
            .get(field)
            .is_some_and(|value| !value.is_null() && value.as_u64().is_none())
        {
            return None;
        }
    }
    let status_message = match run.get("statusMessage") {
        None | Some(Value::Null) => None,
        Some(value) => Some(value.as_str()?.to_owned()),
    };
    let state = match run["status"].as_str()? {
        "running" => HookState::Running,
        "completed" => HookState::Completed,
        "failed" => HookState::Failed,
        "blocked" => HookState::Blocked,
        "stopped" => HookState::Stopped,
        _ => return None,
    };
    let entries = run["entries"].as_array()?;
    if entries.len() > 128 {
        return None;
    }
    let entries = entries
        .iter()
        .map(|entry| {
            Some(HookEntry {
                kind: match entry["kind"].as_str()? {
                    "warning" => HookEntryKind::Warning,
                    "stop" => HookEntryKind::Stop,
                    "feedback" => HookEntryKind::Feedback,
                    "context" => HookEntryKind::Context,
                    "error" => HookEntryKind::Error,
                    _ => return None,
                },
                text: entry["text"].as_str()?.to_owned(),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    if serde_json::to_vec(params).ok()?.len() > 64 * 1024 {
        return None;
    }
    Some(HookObservation {
        id: serde_json::to_string(&json!([thread, turn, id])).ok()?,
        event_name: event.into(),
        state,
        entries,
        status_message,
        duration: run["durationMs"]
            .as_u64()
            .map(std::time::Duration::from_millis),
        live,
        raw: params.clone(),
    })
}

/// Hook-injected context is content, not a hook outcome or tool invocation.
/// Keep fragment identities and residual fields in Source; never join them to
/// execution by spelling or read a referenced file.
pub(super) fn prompt(item: &Value) -> Option<NormalizedMessage> {
    token(&item["id"])?;
    let fragments = item["fragments"].as_array()?;
    if fragments.len() > 128 || serde_json::to_vec(item).ok()?.len() > MAX_FRAME {
        return None;
    }
    let mut blocks = Vec::with_capacity(fragments.len());
    let mut residual = item.as_object()?.clone();
    residual.remove("id");
    residual.remove("type");
    let mut extra = Vec::with_capacity(fragments.len());
    for fragment in fragments {
        token(&fragment["hookRunId"])?;
        blocks.push(ContentBlock::Text(fragment["text"].as_str()?.to_owned()));
        let mut fields = fragment.as_object()?.clone();
        fields.remove("text");
        extra.push(Value::Object(fields));
    }
    residual.insert("fragments".into(), Value::Array(extra));
    let mut message = NormalizedMessage::new(MessageRole::System, blocks, item.clone());
    message.annotation = true;
    message.state = Some(octarium_domain::ActivityState::Succeeded);
    message.coverage = PayloadCoverage::normalized(vec![Value::Object(residual)]);
    Some(message)
}

/// Roll terminal evidence only; never evict a last-observed running run to
/// make room for another observation. Saturation is reported, not worker death.
fn trim_terminal(records: &mut Vec<Value>, thread: &str) -> Result<u64, String> {
    let mut omitted = 0u64;
    while records.len() > MAX_HOOKS
        || serde_json::to_vec(records)
            .map_err(|e| e.to_string())?
            .len()
            > MAX_HOOK_BYTES
    {
        let Some(index) = records.iter().position(|raw| {
            decode(raw, thread, false).is_some_and(|hook| hook.state != HookState::Running)
        }) else {
            return Err("Codex active hook observation capacity exceeded".into());
        };
        records.remove(index);
        omitted = omitted.saturating_add(1);
    }
    Ok(omitted)
}

impl Projection {
    pub(super) fn hook_retention(
        &self,
        live: bool,
    ) -> octarium_domain::session::hook::HookRetention {
        octarium_domain::session::hook::HookRetention {
            source_id: self.thread.clone(),
            revision: self.hook_revision,
            retained_ids: self
                .hooks
                .iter()
                .filter_map(|raw| decode(raw, &self.thread, false).map(|hook| hook.id))
                .collect(),
            omitted_observations: self.hook_omitted,
            live,
        }
    }

    pub(super) fn hook_notification(
        &mut self,
        method: &str,
        params: &Value,
    ) -> Result<Vec<SessionEvent>, String> {
        // Classify before decoding: even malformed/future internal hook payloads
        // must not reappear as Unknown/raw transcript rows. Foreign thread
        // admission is still enforced by notification() before this boundary.
        if matches!(
            params["run"]["eventName"].as_str(),
            Some("preToolUse" | "postToolUse" | "userPromptSubmit" | "stop")
        ) {
            self.internal_hooks.record(method, params);
            return Ok(vec![]);
        }
        let Some(hook) = decode(params, &self.thread, true) else {
            return Ok(vec![SessionEvent::Unknown {
                event_type: Some(method.into()),
                raw: params.clone(),
            }]);
        };
        if (method == "hook/started") != (hook.state == HookState::Running) {
            return Ok(vec![SessionEvent::Unknown {
                event_type: Some(method.into()),
                raw: params.clone(),
            }]);
        }
        if let Some(previous) = self.hooks.iter().find_map(|raw| {
            decode(raw, &self.thread, self.live_hooks.contains(&hook.id))
                .filter(|old| old.id == hook.id)
        }) {
            if previous == hook {
                return Ok(vec![]);
            }
            if !previous.live && previous.raw == hook.raw {
                self.live_hooks.insert(hook.id.clone());
                self.hook_revision = self.hook_revision.saturating_add(1);
                return Ok(vec![
                    SessionEvent::HookRetentionUpdated(self.hook_retention(true)),
                    SessionEvent::HookObserved(hook),
                ]);
            }
            if previous.state != HookState::Running {
                // Do not reopen or overwrite a terminal native observation.
                return Ok(vec![SessionEvent::Unknown {
                    event_type: Some(method.into()),
                    raw: params.clone(),
                }]);
            }
        }
        let mut retained = self.hooks.clone();
        if let Some(index) = retained
            .iter()
            .position(|raw| decode(raw, &self.thread, true).is_some_and(|old| old.id == hook.id))
        {
            retained[index] = params.clone();
        } else {
            retained.push(params.clone());
        }
        let omitted = match trim_terminal(&mut retained, &self.thread) {
            Ok(omitted) => omitted,
            Err(_) => {
                // Preserve every retained active run. The lost observation is
                // counted explicitly without claiming its execution outcome.
                self.hook_omitted = self.hook_omitted.saturating_add(1);
                self.hook_revision = self.hook_revision.saturating_add(1);
                return Ok(vec![SessionEvent::HookRetentionUpdated(
                    self.hook_retention(true),
                )]);
            }
        };
        let published = retained
            .iter()
            .any(|raw| decode(raw, &self.thread, false).is_some_and(|old| old.id == hook.id));
        self.hooks = retained;
        self.live_hooks.retain(|id| {
            self.hooks
                .iter()
                .any(|raw| decode(raw, &self.thread, false).is_some_and(|hook| &hook.id == id))
        });
        if published {
            self.live_hooks.insert(hook.id.clone());
        }
        self.hook_omitted = self.hook_omitted.saturating_add(omitted);
        self.hook_revision = self.hook_revision.saturating_add(1);
        let mut events = vec![SessionEvent::HookRetentionUpdated(
            self.hook_retention(true),
        )];
        if published {
            events.push(SessionEvent::HookObserved(hook));
        }
        Ok(events)
    }

    pub(super) fn hook_history(&self) -> Vec<HookObservation> {
        self.hooks
            .iter()
            .filter_map(|raw| decode(raw, &self.thread, false))
            .collect()
    }
}
