//! Dock tab contract, shared presentation types, and dispatch by resource.
use std::collections::HashMap;

use octarium_ui_files::view::editor::FileTabLabel;
use octarium_ui_surface::window::tab::Tab;
use octarium_ui_theme::style::StatusLight;

use super::*;
use crate::nsh::window::pane::terminal::Projection;

type Locale = ReadSignal<Rc<RefCell<octarium_i18n::I18n>>>;

pub(super) struct Context<'a> {
    pub(super) copy: Locale,
    pub(super) model: &'a Model,
    pub(super) saved_session_labels: Option<&'a (
        octarium_api::WorkspaceKey,
        Rc<crate::nsh::window::SessionTabLabels>,
    )>,
    pub(super) file_label: Option<&'a FileTabLabel>,
    pub(super) terminals: Signal<HashMap<u64, Projection>>,
    pub(super) tab_kinds: &'a octarium_ui_surface::window::tab::TabKinds,
}

#[derive(Clone, PartialEq)]
pub(super) struct Presentation {
    pub(super) title: String,
    pub(super) close_title: String,
    pub(super) accessibility: String,
    pub(super) dirty: bool,
}

/// The command target a row exposes: a session fence, a terminal request, or
/// just the item. Presentation is owned by the feature tab, not mirrored here.
#[derive(Clone, PartialEq)]
pub(super) struct Target {
    pub(super) session: bool,
    pub(super) identity: Option<Identity>,
    pub(super) terminal: Option<u64>,
}

impl Target {
    /// Sessions and terminals keep a Rename entry; terminals show it disabled.
    pub(super) fn offers_rename(&self) -> bool {
        self.session || self.terminal.is_some()
    }
}

/// Build the tab from the registered kind, then hand back only the `Tab`
/// capability the Dock needs.
pub(super) fn tab<'a>(
    item: &'a PaneItem,
    cx: &Context<'_>,
    status: Option<Memo<StatusLight>>,
) -> Option<Box<dyn Tab + 'a>> {
    use octarium_ui_surface::window::tab::TabKind;

    let host: Box<dyn std::any::Any> = match item {
        PaneItem::Session(key) => {
            let cached = cx
                .saved_session_labels
                .filter(|(workspace, _)| workspace == &key.workspace)
                .and_then(|(_, labels)| labels.get(&key.session.0));
            Box::new(octarium_ui_sessions::tab::TabHost {
                facts: cx.model.session_tab_facts(key, cached),
                state: cx
                    .model
                    .sessions
                    .iter()
                    .find(|row| &row.key == key)
                    .map(|row| row.state.clone()),
                status,
                copy: Some(cx.copy),
            })
        }
        PaneItem::File(file) => Box::new(octarium_ui_files::view::files::TabHost {
            label: cx
                .file_label
                .filter(|_| cx.model.active_file.as_ref() == Some(file))
                .cloned(),
            connected: cx.model.connected,
            copy: Some(cx.copy),
        }),
        PaneItem::Terminal(request) => Box::new(octarium_ui_terminal::view::TabHost {
            projection: cx.terminals.with(|bindings| bindings.get(request).cloned()),
            agent_kind: None,
            status,
            copy: Some(cx.copy),
        }),
    };
    cx.tab_kinds.tab(item.kind(), item.identity(), Some(host))
}

/// The Dock row's data plus the command target for this item.
pub(super) fn project(item: &PaneItem, cx: &Context<'_>) -> (Presentation, Target) {
    let target = match item {
        PaneItem::Session(key) => {
            let identity = cx
                .model
                .sessions
                .iter()
                .find(|row| &row.key == key)
                .map(|row| Identity {
                    key: key.clone(),
                    request: cx.model.request,
                    service: cx.model.service.clone(),
                    incarnation: row.incarnation,
                });
            Target {
                session: true,
                identity,
                terminal: None,
            }
        }
        PaneItem::File(_) => Target {
            session: false,
            identity: None,
            terminal: None,
        },
        PaneItem::Terminal(request) => Target {
            session: false,
            identity: None,
            terminal: Some(*request),
        },
    };
    let tab = tab(item, cx, None);
    let (title, close_title, accessibility, dirty) = match tab {
        Some(tab) => (
            tab.title(),
            tab.close_title(),
            tab.accessibility(),
            tab.dirty(),
        ),
        None => (String::new(), String::new(), String::new(), false),
    };
    (
        Presentation {
            title,
            close_title,
            accessibility,
            dirty,
        },
        target,
    )
}
