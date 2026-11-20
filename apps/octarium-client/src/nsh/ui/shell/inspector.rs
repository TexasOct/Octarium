//! Binds workspace navigation to the retained drawer.
use std::{cell::RefCell, rc::Rc};

use nsh_core::prelude::*;
use octarium_i18n::{I18n, message::MessageId};
use octarium_ui_files::view::files::FILES_DRAWER;
use octarium_ui_subagents::view::SUBAGENTS_DRAWER;
use octarium_ui_surface::drawer::{Drawer, OptionItem};

use crate::nsh::{
    ui::shell::layout::{AuxiliaryPage, Layout},
    window::ViewState,
};

pub(crate) fn inspector(
    state: ViewState,
    layout: Layout,
    copy: ReadSignal<Rc<RefCell<I18n>>>,
) -> View {
    let option = |page, icon, title, shown| {
        let layout = layout.clone();
        let state = state.clone();
        OptionItem {
            icon,
            title,
            shown,
            select: Rc::new(move || layout.show_auxiliary(&state, page)),
        }
    };
    let handle = layout.drawer_handle(
        octarium_ui_surface::drawer::resize::DrawerSide::Right,
        state.clone(),
        copy,
    );
    let selected = layout.auxiliary;
    Drawer {
        open: layout.inspector_open(),
        overlay: layout.inspector_overlay,
        width: layout.inspector_width,
        // Opening the menu doesn’t replace the editor. The page selection
        // callback above still goes through the live navigation guard.
        blocked: computed(|| false),
        segments: vec![
            option(
                AuxiliaryPage::Files,
                FILES_DRAWER.icon,
                FILES_DRAWER.title,
                layout.files_visible,
            ),
            option(
                AuxiliaryPage::Subagents,
                SUBAGENTS_DRAWER.icon,
                SUBAGENTS_DRAWER.title,
                layout.subagents_visible,
            ),
        ],
        overflow: option(
            AuxiliaryPage::Git,
            "git-branch",
            MessageId::ShellInspectorGit,
            computed(move || selected.get() == Some(AuxiliaryPage::Git)),
        ),
        copy,
    }
    .view(handle)
}

#[cfg(test)]
mod tests;
