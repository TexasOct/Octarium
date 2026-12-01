//! Wire an exact terminal binding into the Dock tab and menu.
use octarium_ui_surface::window::tab::Tab;

use super::{Context, DockTab, Mark, Menu, Presentation};

pub(super) struct TerminalTab(pub(super) u64);

impl DockTab for TerminalTab {
    fn project(self, cx: &Context<'_>) -> (Presentation, Menu) {
        let tab = octarium_ui_terminal::view::TerminalTab {
            projection: cx.terminals.with(|bindings| bindings.get(&self.0).cloned()),
            agent_kind: None,
            status: None,
            copy: cx.copy,
        };
        (
            Presentation {
                title: tab.title(),
                close_title: tab.close_title(),
                accessibility: tab.accessibility(),
                mark: Mark::Terminal(tab.agent()),
                dirty: false,
            },
            Menu::Terminal(self.0),
        )
    }
}
