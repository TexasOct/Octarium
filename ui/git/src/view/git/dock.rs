//! The registered Dock page for a Git window. The Dock mounts it through the
//! surface registry; the page owns only its own body and reads its window
//! identity from the props the dock card provides.
use nsh_core::prelude::*;
use octarium_i18n::message::MessageId;
use octarium_ui_surface::{DockPage, Page, PageDescriptor, PageId};

use super::{
    GitCopy, Submit,
    tiled::{self, GitTile, TileControls},
};
use crate::view::GitModel;

pub const GIT_DOCK: PageDescriptor = PageDescriptor {
    id: PageId("octarium.git/window"),
    title: MessageId::ShellInspectorGit,
    icon: "git-branch",
};

/// Everything a Git window needs from the leaf that hosts it.
#[derive(Clone)]
pub struct GitDockProps<M: GitModel> {
    pub model: Signal<M>,
    pub tile: Memo<Option<GitTile>>,
    pub submit: Submit,
    pub active: Memo<bool>,
    pub maximized: Memo<bool>,
    pub controls: TileControls,
    pub copy: GitCopy,
}

pub struct GitDockPage<M: GitModel> {
    pub props: GitDockProps<M>,
}

impl<M: GitModel> GitDockPage<M> {
    /// Build the page under the dock card's provided props.
    pub fn from_context() -> Self {
        Self {
            props: use_context::<GitDockProps<M>>()
                .expect("the dock card provides Git window props"),
        }
    }
}

impl<M: GitModel> Page for GitDockPage<M> {
    const DESCRIPTOR: PageDescriptor = GIT_DOCK;

    fn mount(self) -> AnyElement {
        self.props.mount()
    }
}

impl<M: GitModel> DockPage for GitDockPage<M> {}

impl<M: GitModel> GitDockProps<M> {
    pub fn mount(self) -> AnyElement {
        tiled::pane(
            self.model,
            self.tile,
            self.submit,
            self.active,
            self.maximized,
            self.controls,
            self.copy,
        )
        .into_element()
    }
}
