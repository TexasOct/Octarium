//! One observer for the window, not one read receipt per mounted header.
use super::*;
use crate::nsh::{
    tab_activity::{NativeTab, Observation},
    ui::dock::pane::PaneItem,
};

impl ViewState {
    pub(in crate::nsh) fn observe_tab_foreground(&self) {
        let foreground = self.tab_foreground;
        effect(move || {
            foreground.set(
                nsh_core::element::lifecycle() == nsh_core::platform::Lifecycle::Active
                    && nsh_core::element::desktop::window_state().is_some_and(|window| {
                        window.focused && window.visible && !window.minimized
                    }),
            );
        });
    }
    pub(super) fn observe_tab_activity(&self) {
        let state = self.clone();
        effect(move || {
            let active = state.active();
            let workspace = state.model.with(|m| m.selected.clone());
            let item = if active.session_surface.get() {
                active.selected.get().map(PaneItem::Session)
            } else {
                workspace.as_ref().and_then(|workspace| {
                    state.placements.with(|p| {
                        p.destinations
                            .get(&(workspace.clone(), active.leaf_id()))
                            .and_then(|d| d.selected.clone())
                    })
                })
            };
            let available = state.model.with(|model| {
                model.connected
                    && model.service.is_some()
                    && matches!(model.status, crate::nsh::model::Status::Observing)
            });
            let reading = workspace
                .zip(item)
                .filter(|_| available && state.tab_foreground.get());
            let mut observations = Vec::new();
            state.model.with(|model| {
                if model.connected
                    && let Some(service) = &model.service
                {
                    for row in &model.sessions {
                        let fallback = NativeTab {
                            agent: None,
                            completion: None,
                            unread: false,
                        };
                        let facts = model.session_tabs.get(&row.key).unwrap_or(&fallback);
                        observations.push((
                            (
                                row.key.workspace.clone(),
                                PaneItem::Session(row.key.clone()),
                            ),
                            Observation::native(
                                service.clone(),
                                row.incarnation,
                                &row.state,
                                facts,
                            ),
                        ));
                    }
                }
            });
            state.terminal_projection.with(|projections| {
                for (&binding, projection) in projections {
                    if let Some(agent) = projection.agent.get() {
                        observations.push((
                            (agent.workspace.clone(), PaneItem::Terminal(binding)),
                            Observation::terminal(&agent),
                        ));
                    }
                }
            });
            let closed = state.closed_tabs.get();
            let mut next = state.tab_activity.get_untracked();
            let before = next.sequence;
            for (key, observed) in observations {
                // A closed logical tab still advances its read watermark, so
                // reopening it cannot replay an old backend unread flag.
                let is_reading = reading.as_ref() == Some(&key) || closed.contains(&key);
                next.observe(key, observed, is_reading);
            }
            for key in closed {
                if matches!(key.1, PaneItem::Terminal(_)) {
                    next.close(&key);
                } else {
                    next.read(&key);
                }
            }
            if next != state.tab_activity.get_untracked() {
                let through = next.sequence;
                state.tab_activity.set(next);
                if through != before {
                    let ledger = state.tab_activity;
                    // A bounded completion acknowledgement; the persistent
                    // green result remains independently until it is read.
                    set_timeout(Duration::from_millis(1800), move || {
                        ledger.update(|ledger| ledger.expire(through))
                    });
                }
            }
        });
    }
}
