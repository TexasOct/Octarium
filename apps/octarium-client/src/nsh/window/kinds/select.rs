//! Selection side effects per built-in kind. The pane only dispatches by kind
//! id; each kind owns what selecting its tab means.
use crate::nsh::window::{
    ViewState,
    pane::{item::PaneItem, projection::Pane},
};

pub(crate) struct KindSelect {
    pub(crate) id: &'static str,
    pub(crate) on_select: fn(&ViewState, &PaneItem),
}

pub(crate) fn all() -> Vec<KindSelect> {
    vec![
        KindSelect {
            id: "session",
            on_select: session,
        },
        KindSelect {
            id: "file",
            on_select: file,
        },
        KindSelect {
            id: "terminal",
            on_select: terminal,
        },
    ]
}

#[derive(Default)]
pub(crate) struct TabSelects(Vec<KindSelect>);

impl TabSelects {
    pub(crate) fn new() -> Self {
        Self(all())
    }

    pub(crate) fn for_kind(&self, kind: &str) -> Option<&KindSelect> {
        self.0.iter().find(|select| select.id == kind)
    }
}

fn session(state: &ViewState, item: &PaneItem) {
    let Some(key) = item.as_session().cloned() else {
        return;
    };
    if !state.select_unobserved_session_tab(&key) {
        state.select_session(key);
    }
}

fn file(state: &ViewState, item: &PaneItem) {
    let Some(file) = item.as_file().cloned() else {
        return;
    };
    state.select_file(file);
}

fn terminal(state: &ViewState, item: &PaneItem) {
    let Some(request) = item.as_terminal() else {
        return;
    };
    let pane = Pane::new(state);
    if let Some(next) = pane.plan_navigation(item.clone()) {
        pane.publish_navigation(next);
        pane.launch_idle_terminal(request);
        state.request_terminal_focus(request);
    }
}
