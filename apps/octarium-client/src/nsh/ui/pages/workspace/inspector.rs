//! Files, Subagents and Git panels mounted inside the workspace inspector.
use std::{cell::RefCell, rc::Rc};

use nsh_core::prelude::*;

use crate::nsh::{
    ui::shell::{inspector, layout::Layout},
    window::{ViewState, model::Status},
};

/// Keep the measured dock width while a docked inspector is hidden during
/// the switch. An overlay never participates in the split geometry.
pub(in crate::nsh) fn opening_inspector_space(state: &ViewState, layout: &Layout) -> View {
    let model = state.model;
    let open = layout.inspector_open();
    let overlay = layout.inspector_overlay;
    let width = layout.inspector_width;
    view().flex_none().w(move || px(width.get())).style_when(
        move || {
            overlay.get()
                || !open.get()
                || model.with(|model| model.status != Status::OpeningWorkspace)
        },
        |style| style.hidden(),
    )
}

pub(in crate::nsh) fn workspace_inspector(
    state: ViewState,
    layout: Layout,
    copy: ReadSignal<Rc<RefCell<octarium_i18n::I18n>>>,
) -> View {
    let model = state.model;
    let opening = computed(move || model.with(|model| model.status == Status::OpeningWorkspace));
    use octarium_ui_files::view::{files::FILES_DRAWER, git::GIT_DRAWER};
    use octarium_ui_subagents::view::SUBAGENTS_DRAWER;
    use octarium_ui_surface::{Registry, Surface};

    let mut pages = Registry::default();
    register_files(&mut pages, state.clone(), layout.clone(), copy);
    register_subagents(&mut pages, state.clone(), layout.clone(), copy);
    register_git(&mut pages, state.clone(), layout.clone(), copy);

    inspector::inspector(state, layout, copy)
        .style_when(move || opening.get(), |s| s.hidden())
        .children(
            [FILES_DRAWER.id, SUBAGENTS_DRAWER.id, GIT_DRAWER.id].map(|id| {
                pages
                    .mount(Surface::Drawer, id)
                    .expect("registered drawer page")
            }),
        )
}

/// Supply the selected session's exact scope and route Inspect to its request owner.
fn register_subagents(
    pages: &mut octarium_ui_surface::Registry,
    state: ViewState,
    layout: Layout,
    copy: ReadSignal<Rc<RefCell<octarium_i18n::I18n>>>,
) {
    use octarium_ui_subagents::view::{Inspect, Scope, Source, SubagentsDrawerPage};

    let model = state.model;
    let selected = state.active_session();
    let source = computed(move || {
        let selected = selected.get();
        model.with(|model| {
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
    let connection = state.connection.clone();
    let inspect: Inspect = Rc::new(move |request, intent| {
        connection
            .as_ref()
            .ok_or_else(|| "Connection unavailable; no inspection queued.".to_owned())
            .and_then(|connection| connection.sessions().inspect_child(request, intent))
    });
    pages
        .register_drawer(move || SubagentsDrawerPage {
            source,
            visible: layout.subagents_visible,
            composing: computed(|| false),
            inspect: inspect.clone(),
            copy,
        })
        .expect("the Subagents drawer is registered once");
}

/// Mount the Files tree. Opening a file is App navigation: it refuses during
/// composition, hands the file to the selected workspace's editor and shows
/// the retained file destination.
fn register_files(
    pages: &mut octarium_ui_surface::Registry,
    state: ViewState,
    layout: Layout,
    copy: ReadSignal<Rc<RefCell<octarium_i18n::I18n>>>,
) {
    use octarium_i18n::message::{MessageId, UiText};
    use octarium_ui_files::view::files::{FilesDrawerPage, Submit};

    let connection = state.connection.clone();
    let submit: Submit = Rc::new(move |intent| {
        connection
            .as_ref()
            .ok_or_else(|| UiText::message(MessageId::ShellFilesUnavailable))?
            .files(intent)
            .map_err(UiText::verbatim)
    });
    let open = state.files_open_callback();
    let create = state.files_create_callback();
    let inline = crate::nsh::ui::shell::naming::inline_file_create(state.clone(), copy);
    pages
        .register_drawer(move || FilesDrawerPage {
            model: state.model,
            submit: submit.clone(),
            open: open.clone(),
            create: create.clone(),
            inline: inline.clone(),
            visible: layout.files_visible,
            copy,
        })
        .expect("the Files drawer is registered once");
}

fn register_git(
    pages: &mut octarium_ui_surface::Registry,
    state: ViewState,
    layout: Layout,
    copy: ReadSignal<Rc<RefCell<octarium_i18n::I18n>>>,
) {
    use octarium_ui_files::view::git::{GitDrawerPage, Submit};

    let connection = state.connection.clone();
    let admit: Submit = Rc::new(move |intent| {
        connection
            .as_ref()
            .ok_or_else(|| "Git connection unavailable".to_owned())
            .and_then(|connection| connection.git_intent(intent))
    });
    let open = state.git_workspace_callback(layout.navigation_overlay_open);
    pages
        .register_drawer(move || {
            provide_context(open.clone());
            GitDrawerPage {
                model: state.model,
                submit: admit.clone(),
                blocked: computed(|| false),
                visible: layout.git_visible,
                copy,
            }
        })
        .expect("unique Git drawer");
}
