//! Selected-session readonly inventory in the existing Modern auxiliary pane.
//! Shared inventory_rows owns correspondence, nesting, filtering and order.
use std::collections::HashSet;

use nsh_core::prelude::*;
use octarium_api::{ServiceId, SessionKey};
use octarium_domain::session::subagents::observation::ObservationTarget;
use octarium_ui_subagents::subagents::model::{Row, inventory_rows};

use super::{
    super::{
        shell::{
            layout::Layout,
            style::{ModernStyled, dimension, space, typography},
        },
        state::ViewState,
    },
    details,
};
use crate::nsh::{controller::session::subagents::SubagentsView, model::Model};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Scope {
    pub(super) request: u64,
    pub(super) runtime: Option<u64>,
    service: Option<ServiceId>,
    session: SessionKey,
    incarnation: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Identity {
    pub(super) scope: Scope,
    pub(super) key: String,
    pub(super) target: Option<ObservationTarget>,
}

// Copy shared facts for reactive equality; this is not a second row reducer.
#[derive(Clone, PartialEq)]
struct NativeRow {
    identity: Identity,
    generation: u64,
    label: String,
    facts: String,
    depth: usize,
    branch: bool,
}

impl NativeRow {
    fn from_shared(scope: &Scope, generation: u64, row: Row) -> Self {
        let mut facts = vec![format!("State: {:?}", row.state)];
        facts.push(format!(
            "Freshness: {}",
            row.freshness
                .map_or_else(|| "not reported".into(), |value| format!("{value:?}"))
        ));
        if let Some(elapsed) = row.elapsed {
            facts.push(format!("Reported elapsed: {:.1}s", elapsed.as_secs_f64()));
        }
        if let Some(updated) = row.updated_at {
            facts.push(format!("Updated at: {updated}"));
        }
        if let Some(activity) = row.activity {
            if let Some(state) = activity.state {
                facts.push(format!("Activity: {state}"));
            }
            if let Some(tool) = activity.current_tool {
                facts.push(format!("Tool: {tool}"));
            }
            if let Some(turns) = activity.turn_count {
                facts.push(format!("Reported turns: {turns}"));
            }
            if let Some(tools) = activity.tool_count {
                facts.push(format!("Reported tools: {tools}"));
            }
            if let Some(time) = activity.last_activity_at {
                facts.push(format!("Last activity at: {time}"));
            }
            if let Some(time) = activity.current_tool_started_at {
                facts.push(format!("Tool started at: {time}"));
            }
        }
        if let Some(host) = row.host {
            facts.push(format!("Host: {host:?}"));
        }
        Self {
            identity: Identity {
                scope: scope.clone(),
                key: row.key,
                target: row.observation,
            },
            generation,
            label: row.label,
            facts: facts.join(" · "),
            depth: row.depth,
            branch: row.branch,
        }
    }

    fn accessibility_label(&self) -> String {
        format!(
            "{} · row {} · target {:?} · service {:?} · session {:?} · incarnation {:?}",
            self.label,
            self.identity.key,
            self.identity.target,
            self.identity.scope.service,
            self.identity.scope.session,
            self.identity.scope.incarnation
        )
    }
}

#[derive(Clone, Default, PartialEq)]
struct Disclosure {
    scope: Option<Scope>,
    generation: u64,
    collapsed: HashSet<String>,
}

#[derive(Clone, PartialEq)]
pub(super) struct Source {
    pub(super) scope: Scope,
    pub(super) view: SubagentsView,
    connected: bool,
}

#[derive(Clone, Copy)]
struct Panel {
    source: Memo<Option<Source>>,
    disclosure: Signal<Disclosure>,
    rows: Memo<Vec<NativeRow>>,
    selected: Signal<Option<Identity>>,
}

impl Panel {
    fn bind(model: Signal<Model>, selected: Signal<Option<SessionKey>>) -> Self {
        let source = computed(move || {
            model.with(|model| {
                let selected = selected.get();
                let row = model
                    .sessions
                    .iter()
                    .find(|row| Some(&row.key) == selected.as_ref())?;
                Some(Source {
                    scope: Scope {
                        request: model.request,
                        runtime: row.generation,
                        service: model.service.clone(),
                        session: row.key.clone(),
                        incarnation: row.incarnation,
                    },
                    view: row.subagents.clone(),
                    connected: model.connected,
                })
            })
        });
        let disclosure = signal(Disclosure::default());
        effect(move || {
            let source = source.get();
            let scope = source.as_ref().map(|source| source.scope.clone());
            let mut next = disclosure.get_untracked();
            if next.scope != scope {
                next.scope = scope;
                next.generation = next.generation.wrapping_add(1);
                next.collapsed.clear();
            }
            let keys = source
                .as_ref()
                .map(|source| {
                    inventory_rows(
                        source.view.inventory.as_deref(),
                        source.view.observed.as_deref(),
                        &HashSet::new(),
                    )
                    .into_iter()
                    .map(|row| row.key)
                    .collect::<HashSet<_>>()
                })
                .unwrap_or_default();
            next.collapsed.retain(|key| keys.contains(key));
            if next != disclosure.get_untracked() {
                disclosure.set(next);
            }
        });
        let rows = computed(move || {
            let Some(source) = source.get() else {
                return Vec::new();
            };
            let disclosure = disclosure.get();
            let empty = HashSet::new();
            let collapsed = if disclosure.scope.as_ref() == Some(&source.scope) {
                &disclosure.collapsed
            } else {
                &empty
            };
            inventory_rows(
                source.view.inventory.as_deref(),
                source.view.observed.as_deref(),
                collapsed,
            )
            .into_iter()
            .map(|row| NativeRow::from_shared(&source.scope, disclosure.generation, row))
            .collect()
        });
        Self {
            source,
            disclosure,
            rows,
            selected: signal(None),
        }
    }

    fn toggle(&self, identity: &Identity, generation: u64) {
        let Some(source) = self.source.get_untracked() else {
            return;
        };
        let disclosure = self.disclosure.get_untracked();
        if source.scope != identity.scope
            || disclosure.scope.as_ref() != Some(&identity.scope)
            || disclosure.generation != generation
        {
            return;
        }
        // Revalidate the full target too: epoch rotation must reject an already
        // queued callback even when the shared display key survives reconnect.
        let eligible = inventory_rows(
            source.view.inventory.as_deref(),
            source.view.observed.as_deref(),
            &HashSet::new(),
        )
        .into_iter()
        .any(|row| row.branch && row.key == identity.key && row.observation == identity.target);
        if !eligible {
            return;
        }
        self.disclosure.update(|state| {
            if !state.collapsed.remove(&identity.key) {
                state.collapsed.insert(identity.key.clone());
            }
        });
    }

    fn element(self, state: ViewState) -> impl IntoElement {
        view()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .min_w(px(0.0))
            .child(text(move || status(self.source.get().as_ref())).modern_secondary())
            .child(scroll().flex_1().min_h(px(0.0)).min_w(px(0.0)).child(each(
                move || self.rows.get(),
                |row| (row.identity.clone(), row.generation),
                move |row, _| {
                    let captured = row.get_untracked();
                    let identity = captured.identity;
                    let generation = captured.generation;
                    let select = identity.clone();
                    let selected = identity.clone();
                    view()
                        .flex_col()
                        .w_full()
                        .min_w(px(0.0))
                        .pl(move || px(space::SM * row.get().depth as f32))
                        .label(move || row.get().accessibility_label())
                        .child(
                            when(
                                move || row.get().branch,
                                move || {
                                    let identity = identity.clone();
                                    nsh_base::button()
                                        .px_3()
                                        .py_2()
                                        .rounded(move || nsh_base::theme().radius)
                                        .hover(|s| s.bg(move || nsh_base::theme().muted))
                                        .focus(|s| s.bg(move || nsh_base::theme().accent))
                                        .accessibility_label(Some(SharedString::from(format!(
                                            "Toggle subagent {}",
                                            row.get_untracked().accessibility_label()
                                        ))))
                                        .child(text(move || row.get().label))
                                        .on_press(move || self.toggle(&identity, generation))
                                },
                            )
                            .otherwise(move || {
                                text(move || row.get().label).modern_type(typography::UI)
                            }),
                        )
                        .child(
                            nsh_base::button()
                                .selected(move || self.selected.get().as_ref() == Some(&selected))
                                .on_press(move || {
                                    if self
                                        .source
                                        .get_untracked()
                                        .is_some_and(|source| source.scope == select.scope)
                                    {
                                        self.selected.set(Some(select.clone()));
                                    }
                                })
                                .px_3()
                                .py_2()
                                .rounded(move || nsh_base::theme().radius)
                                .hover(|s| s.bg(move || nsh_base::theme().muted))
                                .selected_style(|s| s.bg(move || nsh_base::theme().muted))
                                .focus(|s| s.bg(move || nsh_base::theme().accent))
                                .child(text("Details").text_sm()),
                        )
                        .child(text(move || row.get().facts).modern_secondary())
                },
            )))
            .child(details::details(state, self.source, self.selected))
    }
}

fn status(source: Option<&Source>) -> String {
    let Some(source) = source else {
        return "Select a session to view its subagents.".into();
    };
    let view = &source.view;
    let mut facts =
        vec!["Observed captures · read-only evidence · explicit inspection only".to_owned()];
    if !source.connected {
        facts.push("Daemon disconnected; any rows below are retained evidence.".into());
    }
    if !view.connected {
        facts.push("Observer disconnected; any rows below are retained evidence.".into());
    }
    match view.observed.as_deref() {
        None => facts
            .push("Child observation undiscovered / not observed; no child count is known.".into()),
        Some(snapshot) => {
            if snapshot.roots.is_empty() {
                facts.push(
                    if snapshot.coverage.complete
                        && snapshot.omitted.roots == 0
                        && snapshot.omitted.nodes == 0
                    {
                        "Observed snapshot contains no capture rows; this is not a current global child count."
                    } else {
                        "Snapshot contains no displayable rows; child count unknown."
                    }
                    .into(),
                );
            }
            facts.push(format!(
                "Observation revision {} · coverage {} · modes: {} · limitations: {}",
                snapshot.revision,
                if snapshot.coverage.complete {
                    "complete"
                } else {
                    "incomplete"
                },
                snapshot.coverage.modes.join(", "),
                snapshot.coverage.limitations.join("; ")
            ));
            facts.push(format!("Observation omitted: {} roots, {} nodes, {} history · reported active executions: {}", snapshot.omitted.roots, snapshot.omitted.nodes, snapshot.omitted.history, snapshot.active_executions));
            if let Some(error) = &snapshot.history_error {
                facts.push(format!("Snapshot history error: {error}"));
            }
        }
    }
    if let Some(inventory) = &view.inventory {
        facts.push(format!(
            "Inventory omitted: {} runs, {} children · byte limit exceeded: {}",
            inventory.omitted.runs,
            inventory.omitted.children,
            inventory.omitted.byte_limit_exceeded
        ));
    } else {
        facts.push("Native inventory not observed.".into());
    }
    if view.status_uncertain {
        facts.push("Inventory status uncertain.".into());
    }
    if let Some(error) = &view.protocol_error {
        facts.push(format!("Inventory protocol error: {error}"));
    }
    if let Some(error) = &view.history_error {
        facts.push(format!("Observation history error: {error}"));
    }
    facts.join("\n")
}

pub(crate) fn subagents_panel(state: ViewState, layout: Layout) -> impl IntoElement {
    let panel = Panel::bind(state.model, state.selected);
    let subagents_visible = layout.subagents_visible;
    view()
        .flex_col()
        .flex_none()
        .w(px(dimension::AUXILIARY_MIN))
        .h_full()
        .gap(px(space::XS))
        .p(px(space::SM))
        .bg(move || nsh_base::theme().background)
        .style_when(move || !subagents_visible.get(), |s| s.hidden())
        .child(
            view()
                .flex_row()
                .items_center()
                .min_h(px(dimension::PANE_HEADER))
                .px(px(space::SM))
                .child(text("Subagents").modern_secondary()),
        )
        .child(panel.element(state))
}

#[cfg(test)]
mod tests;
