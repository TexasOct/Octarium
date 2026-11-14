//! Retained pane headers. Session destinations follow model order.
use std::{cell::RefCell, rc::Rc};

use nsh_core::prelude::*;
use octarium_api::{ServiceId, SessionKey, WorkspaceKey};
use octarium_i18n::message::{MessageId, UiValue};
use octarium_ui_theme::style::{self, ColorRole, ModernStyled, dimension, shape, typography};

use crate::nsh::{
    model::Model,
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
                        let (identity, title, status) = match item {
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
                            ),
                            PaneItem::Terminal(request) => {
                                let (title, status) = terminal_projection.with(|p| p.get(request).map(|p| {
                                    if let Some(agent) = p.agent.get() {
                                        agent_label(copy, &agent)
                                    } else {
                                        (String::new(), tr(copy, terminal_state(p.state.get())))
                                    }
                                })).unwrap_or_else(|| (String::new(), tr(copy, MessageId::TerminalNotStarted)));
                                (None, title, status)
                            },
                        };
                        let label = file_label.get().filter(|_| {
                            matches!(item, PaneItem::File(_))
                                && matches!(item, PaneItem::File(file) if model.active_file.as_ref() == Some(file))
                        });
                        TabRow {
                            item: item.clone(),
                            identity,
                            scope: MenuScope::capture(model),
                            title: label.as_ref().map_or(title, |label| label.name.clone()),
                            status: label.as_ref().map_or(status, |label| label.directory.clone()),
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
            scroll().horizontal().flex_1().min_w(px(0.0)).child(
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
                                    tab_ref
                                        .reveal(nsh_core::RevealOptions::default().animated(false));
                                }
                            });
                            // Sibling buttons: close is never nested inside the tab target.
                            view()
                                .element_ref(&tab_ref)
                                .flex_row()
                                .items_center()
                                .flex_shrink_0()
                                .max_w(px(dimension::TAB_MAX))
                                .rounded(px(shape::TAB))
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
                                        .child(dynamic(move || match row.get().item {
                                            PaneItem::Session(_) => style::status_dot(
                                                if row.get().status == "crashed" {
                                                    style::StatusDot::Danger
                                                } else if row.get().status == "running" {
                                                    style::StatusDot::Running
                                                } else {
                                                    style::StatusDot::Idle
                                                },
                                            )
                                            .into_element(),
                                            PaneItem::File(_) => {
                                                style::icon("file-text").into_element()
                                            }
                                            PaneItem::Terminal(_) => {
                                                style::icon("terminal").into_element()
                                            }
                                        }))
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
                                                            &[("title", UiValue::Text(row.title))],
                                                        )
                                                    })
                                                    .into(),
                                                )
                                            })
                                            .on_press(move || {
                                                if !disabled.get_untracked() {
                                                    close.close(&row.get_untracked().item);
                                                }
                                            })
                                    },
                                ))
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
    let selected = options.selected();
    let terminal_projection = options_state.terminal_projection;
    let composition_blocked = options_state.composition_blocked();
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
    if let Some(PaneItem::Terminal(id)) = selected.get_untracked()
        && let Some(projection) = terminal_projection.with_untracked(|p| p.get(&id).cloned())
    {
        for (icon, caption, enabled, action) in [
            (
                "square-terminal",
                MessageId::TerminalStartAction,
                projection.actions.can_launch.get(),
                projection.actions.launch.clone(),
            ),
            (
                "import",
                MessageId::TerminalAttachAction,
                projection.actions.can_attach.get(),
                projection.actions.attach.clone(),
            ),
        ] {
            let scope = model.with_untracked(MenuScope::capture);
            let request = projection.request;
            let pane = options.clone();
            let origin = options_state.clone();
            menu.push(
                menu::action(icon, tr(copy, caption))
                    .disabled(!enabled)
                    .on_select(move || {
                        if !composition_blocked.get_untracked()
                            && origin
                                .topology
                                .with_untracked(|t| t.contains(origin.leaf_id()))
                            && !origin.leaf_close_locked()
                            && model.with_untracked(|model| scope.present(model))
                            && terminal_projection
                                .with_untracked(|current| current.contains_key(&request))
                        {
                            pane.select(PaneItem::Terminal(request));
                            action();
                        }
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

fn agent_label(
    copy: ReadSignal<Rc<RefCell<octarium_i18n::I18n>>>,
    agent: &octarium_api::terminal_agents::TerminalAgentSnapshot,
) -> (String, String) {
    use octarium_api::terminal_agents::{
        TerminalAgentCoverage as C, TerminalAgentKind as K, TerminalAgentLifecycle as L,
        TerminalAgentWork as W,
    };
    let product = match agent.kind {
        K::ClaudeCode => "Claude Code",
        K::Codex => "Codex",
        K::OpenCode => "OpenCode",
        K::Pi => "Pi",
    };
    let title = agent
        .session_name
        .as_ref()
        .map_or_else(|| product.to_owned(), |name| format!("{product} · {name}"));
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
    (title, status)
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
    match row.item {
        PaneItem::Session(_) => {
            session_label(copy, MessageId::SessionsOpen, &row.title, Some(&row.status))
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
pub(super) fn session_status(
    copy: ReadSignal<Rc<RefCell<octarium_i18n::I18n>>>,
    state: &str,
) -> String {
    tr(copy, status(state).1)
}
pub(super) fn session_label(
    copy: ReadSignal<Rc<RefCell<octarium_i18n::I18n>>>,
    id: MessageId,
    title: &str,
    state: Option<&str>,
) -> String {
    let mut args = vec![("title", UiValue::Text(session_title(copy, title)))];
    if let Some(state) = state {
        args.push(("state", UiValue::Text(session_status(copy, state))));
    }
    copy.with(|i18n| i18n.borrow_mut().tr(id, &args))
}
pub(super) fn status(state: &str) -> (&'static str, MessageId) {
    match state {
        "idle" => ("message-square", MessageId::SessionRuntimeIdle),
        "starting" => ("loader", MessageId::SessionRuntimeStarting),
        "ready" => ("check", MessageId::SessionRuntimeReady),
        "running" => ("loader", MessageId::SessionRuntimeRunning),
        "waiting" => ("clock", MessageId::SessionRuntimeWaiting),
        "retrying" => ("loader", MessageId::SessionRuntimeRetrying),
        "compacting" => ("loader", MessageId::SessionRuntimeCompacting),
        "stopping" => ("pause", MessageId::SessionRuntimeStopping),
        "crashed" => ("triangle-alert", MessageId::SessionRuntimeCrashed),
        _ => ("message-square", MessageId::SessionsStatusUnknown),
    }
}
#[cfg(test)]
mod tests;
