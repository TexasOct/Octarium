//! Retained pane headers. Session destinations follow model order.
use std::{cell::RefCell, rc::Rc};

use nsh_core::prelude::*;
use octarium_api::{ServiceId, SessionKey, WorkspaceKey};
use octarium_i18n::message::{MessageId, UiValue};
use octarium_ui_theme::style::{
    self, ColorRole, ModernStyled, dimension, shape, space, typography,
};

use crate::nsh::{
    model::Model,
    tab_activity::{Indicator, Outcome},
    ui::{
        dock::{
            pane::{Pane, PaneItem},
            tree::Edge,
        },
        shell::{layout::Layout, menu},
    },
    window::ViewState,
};

#[derive(Clone, PartialEq)]
struct Identity {
    key: SessionKey,
    request: u64,
    service: Option<ServiceId>,
    incarnation: Option<u64>,
}
impl Identity {
    fn present(&self, model: &Model) -> bool {
        model.connected
            && model.request == self.request
            && model.service == self.service
            && self
                .service
                .as_ref()
                .is_some_and(|service| service.backend == self.key.workspace.backend)
            && model.selected.as_ref() == Some(&self.key.workspace)
            && model
                .sessions
                .iter()
                .any(|row| row.key == self.key && row.incarnation == self.incarnation)
    }
}
// Menus can outlive the frame that opened them. Admission is fenced
// again at dispatch, never against whichever workspace happens to be current.
#[derive(Clone, PartialEq)]
struct MenuScope {
    workspace: Option<WorkspaceKey>,
    request: u64,
    service: Option<ServiceId>,
}
impl MenuScope {
    fn capture(model: &Model) -> Self {
        Self {
            workspace: model.selected.clone(),
            request: model.request,
            service: model.service.clone(),
        }
    }
    fn present(&self, model: &Model) -> bool {
        self.workspace.is_some()
            && model.selected == self.workspace
            && model.request == self.request
            && model.service == self.service
    }
}
#[derive(Clone, PartialEq)]
struct TabRow {
    item: PaneItem,
    identity: Option<Identity>,
    scope: MenuScope,
    title: String,
    status: String,
    agent: Option<octarium_api::terminal_agents::TerminalAgentKind>,
    indicator: Indicator,
    dirty: bool,
}

pub(crate) fn tabs(
    state: ViewState,
    _layout: Layout,
    pane: Pane,
    copy: ReadSignal<Rc<RefCell<octarium_i18n::I18n>>>,
) -> impl IntoElement {
    let model = state.model;
    let items = pane.items();
    let selected = pane.selected();
    let connection = state.connection.clone();
    let terminal_projection = state.terminal_projection;
    let activity = state.tab_activity;
    let file_label = octarium_ui_files::view::editor::editor_tab_label(Rc::new(move || {
        let workspace = model.with_untracked(|model| model.selected.clone())?;
        connection.as_ref()?.editor(&workspace)
    }));
    let rows = computed(move || {
        items.with(|items| {
            model.with(|model| {
                items
                    .iter()
                    .map(|item| {
                        let (identity, title, status, agent) = match item {
                            PaneItem::Session(key) => {
                                let row = model.sessions.iter().find(|row| &row.key == key);
                                (
                                    row.map(|row| Identity {
                                        key: key.clone(),
                                        request: model.request,
                                        service: model.service.clone(),
                                        incarnation: row.incarnation,
                                    }),
                                    row.map(|row| row.title.clone()).unwrap_or_default(),
                                    row.map(|row| {
                                        tr(copy, octarium_ui_message::locale::runtime(&row.state))
                                    })
                                    .unwrap_or_default(),
                                    model.session_tabs.get(key).and_then(|facts| facts.agent),
                                )
                            }
                            PaneItem::File(file) => (
                                None,
                                file.as_path()
                                    .file_name()
                                    .unwrap_or(file.as_path().as_os_str())
                                    .to_string_lossy()
                                    .into_owned(),
                                String::new(),
                                None,
                            ),
                            PaneItem::Terminal(request) => {
                                let (title, status, agent) = terminal_projection
                                    .with(|p| terminal_label(copy, p.get(request)));
                                (None, title, status, agent)
                            },
                        };
                        let label = file_label.get().filter(|_| {
                            matches!(item, PaneItem::File(_))
                                && matches!(item, PaneItem::File(file) if model.active_file.as_ref() == Some(file))
                        });
                        let indicator = model.selected.as_ref().map_or(Indicator::default(), |workspace| {
                            activity.with(|ledger| ledger.indicator(&(workspace.clone(), item.clone())))
                        });
                        TabRow {
                            item: item.clone(),
                            identity,
                            scope: MenuScope::capture(model),
                            title: label.as_ref().map_or(title, |label| label.name.clone()),
                            status: label.as_ref().map_or(status, |label| label.directory.clone()),
                            agent,
                            indicator,
                            dirty: label.is_some_and(|label| label.dirty),
                        }
                    })
                    .collect::<Vec<_>>()
            })
        })
    });
    let create = state.clone();
    let create_pane = pane.clone();
    let options_state = state.clone();
    let options = pane.clone();

    view()
        .flex_row()
        .items_center()
        .h(px(dimension::PANE_HEADER))
        .flex_shrink_0()
        .min_w(px(0.0))
        // Header inset follows its top breathing room, not the document gutter.
        .px(px(dimension::TAB_INSET_Y))
        .gap(px(dimension::TABS_GAP))
        .child(
            octarium_ui_theme::style::quiet_scroll()
                .horizontal()
                .flex_1()
                .min_w(px(0.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(dimension::TABS_GAP))
                        .child(each(
                            move || rows.get(),
                            |row| row.item.clone(),
                            move |row, _| {
                                let guard = state.clone();
                                let disabled = computed(move || {
                                    guard.navigation_blocked()
                                        || row.with(|row| {
                                            !model.with(|model| row.scope.present(model))
                                                || row.identity.as_ref().is_some_and(|identity| {
                                                    !model.with(|model| identity.present(model))
                                                })
                                        })
                                });
                                let select = pane.clone();
                                let close = pane.clone();
                                let closable = true;
                                let tab_ref = element_ref();
                                state.dock_drag.register_tab(
                                    state.leaf_id(),
                                    row.get_untracked().item,
                                    tab_ref,
                                );
                                effect(move || {
                                    if selected.get().as_ref() == Some(&row.get().item) {
                                        tab_ref.reveal(
                                            nsh_core::RevealOptions::default().animated(false),
                                        );
                                    }
                                });
                                // Sibling buttons: close is never nested inside the tab target.
                                // The close overlays the label instead of reserving space; a
                                // gradient fade keeps the truncated text readable underneath.
                                let hovered = signal(false);
                                view()
                                    .element_ref(&tab_ref)
                                    .relative()
                                    .group()
                                    .flex_row()
                                    .items_center()
                                    .flex_shrink_0()
                                    .max_w(px(dimension::TAB_MAX))
                                    .rounded(px(shape::TAB))
                                    .on_mouse_enter(move |_: &MouseEvent| hovered.set(true))
                                    .on_mouse_leave(move |_: &MouseEvent| hovered.set(false))
                                    .style_when(
                                        move || selected.get().as_ref() == Some(&row.get().item),
                                        |s| s.bg(style::color(ColorRole::Raised)),
                                    )
                                    .child(crate::nsh::window::drag::tab(
                                        state.clone(),
                                        move || row.get_untracked().item,
                                        style::tab()
                                            .flex_shrink(1.0)
                                            .selected(move || {
                                                selected.get().as_ref() == Some(&row.get().item)
                                            })
                                            .disabled(move || disabled.get())
                                            .accessibility_label(move || {
                                                Some(tab_label(copy, &row.get()).into())
                                            })
                                            .on_press(move || {
                                                if !disabled.get_untracked() {
                                                    select.select(row.get_untracked().item);
                                                }
                                            })
                                            .child(marks::leading(row))
                                            .child(when(
                                                move || row.get().dirty,
                                                || {
                                                    view()
                                                        .flex_none()
                                                        .w(px(dimension::TAB_STATUS_DOT))
                                                        .h(px(dimension::TAB_STATUS_DOT))
                                                        .rounded_full()
                                                        .bg(style::color(ColorRole::Quiet))
                                                        .accessibility_elements_hidden(true)
                                                },
                                            ))
                                            .child(
                                                text(move || tab_title(copy, &row.get()))
                                                    .modern_type(typography::TAB)
                                                    .min_w(px(0.0))
                                                    .flex_shrink(1.0)
                                                    .truncate(),
                                            ),
                                    ))
                                    .child(
                                        view()
                                            .absolute()
                                            .right(px(0.0))
                                            .top(px(0.0))
                                            .bottom(px(0.0))
                                            .w(px(
                                                dimension::TAB_CLOSE_TARGET
                                                    + space::LG
                                                    + dimension::TAB_CLOSE_INSET,
                                            ))
                                            .flex_row()
                                            .items_center()
                                            .pl(px(space::LG))
                                            .pr(px(dimension::TAB_CLOSE_INSET))
                                            .rounded_r(px(shape::TAB))
                                            .bg_linear_to_r()
                                            // Fade the tab's own surface to zero alpha rather
                                            // than an unrelated transparent stop, so the veil
                                            // never shifts the tab's tone.
                                            .gradient_from(move || {
                                                style::color(
                                                    if selected.get().as_ref()
                                                        == Some(&row.get().item)
                                                    {
                                                        ColorRole::Raised
                                                    } else {
                                                        ColorRole::Pane
                                                    },
                                                )
                                                .opacity(0.0)
                                            })
                                            // Reach full opacity before the X starts:
                                            // the close must never sit on legible text.
                                            .gradient_to_position(percentage(0.30))
                                            .gradient_to(move || {
                                                style::color(
                                                    if selected.get().as_ref()
                                                        == Some(&row.get().item)
                                                    {
                                                        ColorRole::Raised
                                                    } else {
                                                        ColorRole::Pane
                                                    },
                                                )
                                            })
                                            .opacity(move || {
                                                if hovered.get() { 1.0_f32 } else { 0.0_f32 }
                                            })
                                            .group_focus_within(|s| s.opacity(1.0_f32))
                                            .pointer_events(move || {
                                                if hovered.get() {
                                                    PointerEvents::Auto
                                                } else {
                                                    PointerEvents::None
                                                }
                                            })
                                            .child(when(
                                                move || closable,
                                                move || {
                                                    let close = close.clone();
                                                    style::tab_close()
                                                        .disabled(move || disabled.get())
                                                        .accessibility_label(move || {
                                                            let row = row.get();
                                                            Some(
                                                                copy.with(|i18n| {
                                                                    i18n.borrow_mut().tr(
                                                                        MessageId::WorkspaceCloseTabNamed,
                                                                        &[(
                                                                            "title",
                                                                            UiValue::Text(row.title),
                                                                        )],
                                                                    )
                                                                })
                                                                .into(),
                                                            )
                                                        })
                                                        .on_press(move || {
                                                            if !disabled.get_untracked() {
                                                                close.close(
                                                                    &row.get_untracked().item,
                                                                );
                                                            }
                                                        })
                                                },
                                            )),
                                    )
                            },
                        )),
                ),
        )
        .child(menu::panel_menu(
            "plus",
            move || tr(copy, MessageId::ShellAddTab),
            {
                let state = create.clone();
                move || state.navigation_blocked() || model.with(|m| m.selected.is_none())
            },
            || false,
            move || add_menu(create.clone(), create_pane.clone(), copy),
        ))
        .child(menu::panel_menu(
            "ellipsis",
            move || tr(copy, MessageId::WorkspacePanelOptions),
            {
                let state = options_state.clone();
                move || state.navigation_blocked()
            },
            || false,
            move || options_menu(options_state.clone(), options.clone(), copy),
        ))
}

/// Capture a menu's original targets once per opening. Every command still
/// revalidates its transaction before dispatch.
fn options_menu(
    options_state: ViewState,
    options: Pane,
    copy: ReadSignal<Rc<RefCell<octarium_i18n::I18n>>>,
) -> Vec<AnyElement> {
    let model = options_state.model;
    let close = options.clone();
    let close_scope = model.with_untracked(MenuScope::capture);
    let current = options.selected().get_untracked();
    let current_close = current.clone();
    let mut menu = vec![
        menu::action("close", tr(copy, MessageId::ShellCloseCurrentTab))
            .disabled(current.is_none())
            .on_select(move || {
                if model.with_untracked(|model| close_scope.present(model))
                    && let Some(item) = &current_close
                {
                    close.close(item);
                }
            })
            .into_element(),
    ];
    // An explicit, keyboard-accessible equivalent uses the exact
    // same captured transaction and size admission as pointer drop.
    if let Some(capture) = current
        .clone()
        .and_then(|item| options_state.capture_tab_drag(item))
    {
        for (edge, caption) in tab_edges() {
            let origin = options_state.clone();
            let captured = capture.clone();
            let target = capture.source;
            menu.push(
                menu::action(split_icon(edge), tr(copy, caption))
                    .disabled(!capture.can_drop(target, edge))
                    .on_select(move || {
                        origin.drop_tab_at(&captured, target, edge);
                    })
                    .into_element(),
            );
        }
    }
    menu
}

/// Creation commands share the original pane actions and capture the workspace
/// at popup time. A delayed selection cannot target a newer workspace.
fn add_menu(
    state: ViewState,
    pane: Pane,
    copy: ReadSignal<Rc<RefCell<octarium_i18n::I18n>>>,
) -> Vec<AnyElement> {
    use octarium_api::terminal_agents::TerminalAgentKind as Kind;
    let model = state.model;
    let scope = model.with_untracked(MenuScope::capture);
    let session_scope = scope.clone();
    let create = state.clone();
    let terminal = pane.clone();
    let mut menu = vec![
        menu::action("message-square", tr(copy, MessageId::ShellCreateSession))
            .disabled(state.creating_blocked().get_untracked())
            .on_select(move || {
                if model.with_untracked(|m| session_scope.present(m)) {
                    create.create_session();
                }
            })
            .into_element(),
        menu::action("terminal", tr(copy, MessageId::ShellOpenTerminal))
            .disabled(scope.workspace.is_none())
            .on_select(move || {
                if model.with_untracked(|m| scope.present(m)) {
                    terminal.open_terminal();
                }
            })
            .into_element(),
        menu::separator().into_element(),
        menu::action("bot", tr(copy, MessageId::ShellTerminalProfiles))
            .disabled(true)
            .into_element(),
    ];
    for (kind, name) in [
        (Kind::ClaudeCode, "Claude Code"),
        (Kind::Codex, "Codex"),
        (Kind::OpenCode, "OpenCode"),
        (Kind::Pi, "Pi"),
    ] {
        let pane = pane.clone();
        let scope = model.with_untracked(MenuScope::capture);
        menu.push(
            menu::action_with_icon(octarium_ui_terminal::view::agent_icon(kind), name)
                .disabled(scope.workspace.is_none())
                .on_select(move || {
                    if model.with_untracked(|m| scope.present(m)) {
                        pane.open_agent(kind);
                    }
                })
                .into_element(),
        );
    }
    menu
}

fn split_icon(edge: Edge) -> &'static str {
    match edge {
        Edge::Left => "panel-left",
        Edge::Right => "panel-right",
        Edge::Top => "arrow-up",
        Edge::Bottom => "panel-bottom",
    }
}

fn tab_edges() -> [(Edge, MessageId); 4] {
    [
        (Edge::Left, MessageId::WorkspaceSplitTabLeft),
        (Edge::Right, MessageId::WorkspaceSplitTabRight),
        (Edge::Top, MessageId::WorkspaceSplitTabTop),
        (Edge::Bottom, MessageId::WorkspaceSplitTabBottom),
    ]
}

fn agent_product_name(kind: octarium_api::terminal_agents::TerminalAgentKind) -> &'static str {
    use octarium_api::terminal_agents::TerminalAgentKind as K;
    match kind {
        K::ClaudeCode => "Claude Code",
        K::Codex => "Codex",
        K::OpenCode => "OpenCode",
        K::Pi => "Pi",
    }
}

// Both entry points resolve title and brand together. Intent supplies identity,
// never evidence of an agent's work state before its first observation.
fn terminal_label(
    copy: ReadSignal<Rc<RefCell<octarium_i18n::I18n>>>,
    projection: Option<&crate::nsh::ui::hosts::terminal::Projection>,
) -> (
    String,
    String,
    Option<octarium_api::terminal_agents::TerminalAgentKind>,
) {
    if let Some(agent) = projection.and_then(|p| p.agent.get()) {
        let (title, status) = agent_label(copy, &agent);
        return (title, status, Some(agent.kind));
    }
    let kind = projection.and_then(|p| p.agent_kind);
    (
        kind.map(agent_product_name).unwrap_or_default().into(),
        tr(
            copy,
            projection.map_or(MessageId::TerminalNotStarted, |p| {
                terminal_state(p.state.get())
            }),
        ),
        kind,
    )
}

fn agent_label(
    copy: ReadSignal<Rc<RefCell<octarium_i18n::I18n>>>,
    agent: &octarium_api::terminal_agents::TerminalAgentSnapshot,
) -> (String, String) {
    use octarium_api::terminal_agents::{
        TerminalAgentCoverage as C, TerminalAgentLifecycle as L, TerminalAgentWork as W,
    };
    let title = agent
        .session_name
        .clone()
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| agent_product_name(agent.kind).into());
    let work = match agent.lifecycle {
        L::Starting => MessageId::TerminalAgentStarting,
        L::Stopping => MessageId::TerminalAgentStopping,
        L::Exited => MessageId::TerminalAgentExited,
        L::StartFailed => MessageId::TerminalAgentStartFailed,
        L::Alive => {
            if matches!(agent.coverage, C::Disconnected | C::Unsupported) {
                MessageId::TerminalAgentUnknown
            } else {
                match agent.work {
                    W::Unknown => MessageId::TerminalAgentUnknown,
                    W::Ready => MessageId::TerminalAgentReady,
                    W::Working => MessageId::TerminalAgentWorking,
                    W::WaitingForInput => MessageId::TerminalAgentWaitingForInput,
                    W::WaitingForPermission => MessageId::TerminalAgentWaitingForPermission,
                }
            }
        }
    };
    let coverage = match agent.coverage {
        C::Healthy => None,
        C::Partial => Some(MessageId::TerminalAgentPartial),
        C::Disconnected => Some(MessageId::TerminalAgentDisconnected),
        C::Unsupported => Some(MessageId::TerminalAgentUnsupported),
    };
    let status = coverage.map_or_else(
        || tr(copy, work),
        |c| format!("{} · {}", tr(copy, work), tr(copy, c)),
    );
    use octarium_api::terminal_agents::TerminalAgentTurn as T;
    let turn = match agent.last_turn {
        T::Unknown => MessageId::TerminalAgentTurnUnknown,
        T::InProgress => MessageId::TerminalAgentTurnInProgress,
        T::Ended => MessageId::TerminalAgentTurnEnded,
        T::Failed => MessageId::TerminalAgentTurnFailed,
        T::Interrupted => MessageId::TerminalAgentTurnInterrupted,
    };
    (title, format!("{status} · {}", tr(copy, turn)))
}

fn terminal_state(state: octarium_ui_terminal::view::TerminalTabState) -> MessageId {
    use octarium_ui_terminal::view::TerminalTabState as T;
    match state {
        T::NotStarted => MessageId::TerminalNotStarted,
        T::Starting => MessageId::TerminalStarting,
        T::Running => MessageId::TerminalRunning,
        T::Closing => MessageId::TerminalClosing,
        T::Exited => MessageId::TerminalExited,
        T::Failed => MessageId::TerminalObservationFailed,
    }
}

fn tr(copy: ReadSignal<Rc<RefCell<octarium_i18n::I18n>>>, id: MessageId) -> String {
    copy.with(|i18n| i18n.borrow_mut().tr(id, &[]))
}
fn tab_title(copy: ReadSignal<Rc<RefCell<octarium_i18n::I18n>>>, row: &TabRow) -> String {
    match row.item {
        PaneItem::Session(_) => session_title(copy, &row.title),
        PaneItem::File(_) => row.title.clone(),
        PaneItem::Terminal(_) => {
            if row.title.is_empty() {
                tr(copy, MessageId::TerminalTitle)
            } else {
                row.title.clone()
            }
        }
    }
}
fn tab_label(copy: ReadSignal<Rc<RefCell<octarium_i18n::I18n>>>, row: &TabRow) -> String {
    let label = match row.item {
        PaneItem::Session(_) => {
            let title = session_title(copy, &row.title);
            copy.with(|i18n| {
                i18n.borrow_mut().tr(
                    MessageId::SessionsOpen,
                    &[
                        ("title", UiValue::Text(title)),
                        ("state", UiValue::Text(row.status.clone())),
                    ],
                )
            })
        }
        PaneItem::File(_) => copy.with(|i18n| {
            i18n.borrow_mut().tr(
                if row.dirty {
                    MessageId::FileTabDirty
                } else {
                    MessageId::ShellSelectFile
                },
                &[(
                    if row.dirty { "name" } else { "title" },
                    UiValue::Text(if row.status.is_empty() {
                        row.title.clone()
                    } else {
                        format!("{} · {}", row.title, row.status)
                    }),
                )],
            )
        }),
        PaneItem::Terminal(_) => format!("{} · {}", tab_title(copy, row), row.status),
    };
    if let Some(outcome) = row.indicator.unread {
        let result = match outcome {
            Outcome::Success => MessageId::TerminalAgentTurnEnded,
            Outcome::Error => MessageId::TerminalAgentTurnFailed,
        };
        format!(
            "{label} · {} · {}",
            tr(copy, result),
            tr(copy, MessageId::SessionUnreadActivity)
        )
    } else {
        label
    }
}
pub(super) fn session_title(
    copy: ReadSignal<Rc<RefCell<octarium_i18n::I18n>>>,
    title: &str,
) -> String {
    if title.trim().is_empty() || title == "Untitled session" {
        tr(copy, MessageId::SessionsUntitled)
    } else {
        title.to_owned()
    }
}
mod marks;
#[cfg(test)]
mod tests;
