//! Bounded child evidence, deliberately not a canonical conversation renderer.
use std::collections::HashSet;

use nsh_base::{button, theme};
use nsh_core::prelude::*;
use octarium_ui_subagents::subagents::model::inventory_rows;

use super::panel::{Identity, Source};
use crate::nsh::{controller::session::child_inspection::InspectionIntent, ui::state::ViewState};

pub(super) fn details(
    state: ViewState,
    source: Memo<Option<Source>>,
    selected: Signal<Option<Identity>>,
) -> impl IntoElement {
    let current = computed(move || {
        let source = source.get()?;
        let selected = selected.get()?;
        if selected.scope != source.scope {
            return None;
        }
        let row = inventory_rows(
            source.view.inventory.as_deref(),
            source.view.observed.as_deref(),
            &HashSet::new(),
        )
        .into_iter()
        .find(|row| row.key == selected.key && row.observation == selected.target)?;
        Some((source, selected, row.label))
    });
    let local_error = signal(None::<(Identity, u64, String)>);
    let disabled_state = state.clone();
    let dispatch_state = state;
    view().flex_col().flex_1().min_h_0().gap_2()
        .border_t_1().border_color(move || theme().border)
        .child(text(move || current.get().map_or_else(|| "Select a capture for details".into(), |(_, _, label)| label)).text_sm())
        .child(button()
            .disabled(move || disabled_state.composing.get() || disabled_state.file_composing.get() || current.get().is_none_or(|(source, selected, _)| selected.target.is_none() || !source.view.inspection.enabled || source.view.inspection.scope.as_ref().is_none_or(|scope| scope.connection != selected.scope.request || Some(scope.lease.generation) != selected.scope.runtime)))
            .on_press(move || {
                if dispatch_state.composing.get_untracked() || dispatch_state.file_composing.get_untracked() { return; }
                let Some((source, selected, _)) = current.get_untracked() else { return; };
                let view = source.view.inspection;
                let Some(scope) = view.scope.filter(|scope| scope.connection == selected.scope.request && Some(scope.lease.generation) == selected.scope.runtime) else { return; };
                let Some(target) = selected.target.clone() else { return; };
                if !view.enabled { return; }
                let result = dispatch_state.connection.as_ref().ok_or_else(|| "Connection unavailable; no inspection queued.".to_owned()).and_then(|connection| connection.inspect_child(source.scope.request, InspectionIntent { scope, target, generation: view.generation }));
                local_error.set(result.err().map(|error| (selected, view.generation, error)));
            })
            .px_3().py_2().rounded(move || theme().radius)
            .border_1().border_color(move || theme().border)
            .hover(|s| s.bg(move || theme().muted))
            .focus(|s| s.bg(move || theme().accent))
            .disabled_style(|s| s.opacity(0.5))
            .child(text(move || current.get().map_or("Inspect", |(source, selected, _)| if source.view.inspection.target == selected.target { "Refresh" } else { "Inspect" }))))
        .child(text(move || {
            let Some((source, selected, _)) = current.get() else { return String::new(); };
            if let Some((identity, generation, error)) = local_error.get() && identity == selected && generation == source.view.inspection.generation { return error; }
            let view = source.view.inspection;
            if let Some((target, error)) = view.error && selected.target.as_ref() == Some(&target) { return error; }
            if view.target == selected.target { view.status } else if !view.enabled { "Inspection unavailable or an original request still owns admission.".into() } else { String::new() }
        }).text_xs().text_color(move || theme().muted_foreground))
        .child(scroll().flex_1().min_h_0().child(view().gap_4().py_2()
            .child(text(move || {
                let Some((source, selected, _)) = current.get() else { return String::new(); };
                if source.view.inspection.target == selected.target && let Some(evidence) = source.view.inspection.evidence { return bounded(&evidence.facts); }
                "Model: Unavailable\nProvider: Unavailable\nThinking: Unavailable\nContext: Unavailable\nNo correlated inspection for this capture.".into()
            }).text_sm())
            .child(text(move || {
                let Some((source, selected, _)) = current.get() else { return String::new(); };
                if source.view.inspection.target == selected.target && let Some(evidence) = source.view.inspection.evidence {
                    return format!("Bounded/source evidence — not a complete child conversation\n\nTask\n{}\n\nTranscript / live evidence\n{}\n\nOutput (not conversation)\n{}\n\nRaw source\n{}", bounded(&evidence.task), bounded(&evidence.transcript), bounded(&evidence.output), bounded(&evidence.source));
                }
                if let Some(saved) = source.view.saved.iter().find(|saved| selected.target.as_ref().is_some_and(|target| target.identity == saved.identity)) {
                    return format!("Saved evidence — no inspection or command authority\nTruncated: {}\n\nTask\n{}\n\nOutput (not conversation)\n{}\n\nTranscript: Unavailable", saved.truncated, bounded(saved.task.as_deref().unwrap_or("Unavailable")), bounded(saved.output.as_deref().unwrap_or("Unavailable")));
                }
                "Task / Transcript / Output: Unavailable\nFull child conversation: not mounted; canonical native renderer is not compiled.".into()
            }).text_sm().text_color(move || theme().muted_foreground))))
}

fn bounded(value: &str) -> String {
    const MAX_CHARS: usize = 16_384;
    let mut chars = value.chars();
    let mut result: String = chars.by_ref().take(MAX_CHARS).collect();
    if chars.next().is_some() {
        result.push_str("\n[Display truncated at 16,384 characters; source evidence is larger.]");
    }
    result
}
