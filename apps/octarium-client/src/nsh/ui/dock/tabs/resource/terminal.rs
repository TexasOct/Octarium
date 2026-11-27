//! Wire an exact terminal binding into the Dock tab and menu.
use octarium_ui_terminal::view::{TerminalTabState, terminal_tab_label};

use super::{Context, DockTab, Mark, Menu, Presentation};

pub(super) struct TerminalTab(pub(super) u64);

impl DockTab for TerminalTab {
    fn project(self, cx: &Context<'_>) -> (Presentation, Menu) {
        let (state, intent, observed) = cx.terminals.with(|bindings| {
            bindings
                .get(&self.0)
                .map_or((TerminalTabState::NotStarted, None, None), |binding| {
                    (binding.state.get(), binding.agent_kind, binding.agent.get())
                })
        });
        let label = cx.copy.with(|i18n| {
            terminal_tab_label(&mut i18n.borrow_mut(), state, intent, observed.as_deref())
        });
        (
            Presentation {
                title: label.title,
                close_title: label.close_title,
                accessibility: label.accessibility,
                mark: Mark::Terminal(label.agent.map(octarium_ui_theme::brand::adapted_mark)),
                dirty: false,
            },
            Menu::Terminal(self.0),
        )
    }
}
