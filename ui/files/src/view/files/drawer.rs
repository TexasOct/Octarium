use std::{cell::RefCell, rc::Rc};

use nsh_core::prelude::*;
use octarium_i18n::{I18n, message::MessageId};
use octarium_ui_surface::{DrawerPage, Page, PageDescriptor, PageId};

use super::{Create, FilesModel, InlineCreate, Open, Submit, files_panel};

pub const FILES_DRAWER: PageDescriptor = PageDescriptor {
    id: PageId("octarium.files/explorer"),
    title: MessageId::FilePanelHeading,
    icon: "file-text",
};

pub struct FilesDrawerPage<M> {
    pub model: Signal<M>,
    pub submit: Submit,
    pub open: Open,
    pub create: Create,
    pub inline: InlineCreate,
    pub visible: Memo<bool>,
    pub copy: ReadSignal<Rc<RefCell<I18n>>>,
}

impl<M: FilesModel + 'static> Page for FilesDrawerPage<M> {
    const DESCRIPTOR: PageDescriptor = FILES_DRAWER;

    fn mount(self) -> AnyElement {
        provide_context(self.inline);
        files_panel(
            self.model,
            self.submit,
            self.open,
            self.create,
            self.visible,
            self.copy,
        )
        .into_element()
    }
}

impl<M: FilesModel + 'static> DrawerPage for FilesDrawerPage<M> {}
