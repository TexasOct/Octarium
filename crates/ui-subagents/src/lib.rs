#![recursion_limit = "512"]
use minipi_domain as domain;
use minipi_i18n as i18n;
use minipi_ui_theme as theme;
mod browser;
mod empty;
pub mod host;
mod panel;
mod stream;
mod subagents;
use std::rc::Rc;

pub use browser::{ConversationSource, SubagentsBrowser};
use domain::SessionId;
use gpui_kit::{App, Window};
#[cfg(test)]
use minipi_pi as pi;
#[cfg(test)]
use minipi_test_support as test_support;
pub use panel::{SubagentDockPanel, WorkspaceBrowserPanel};
pub use stream::render_subagent_stream;
pub use subagents::{AgentSummary, OpenAgentSink, SubagentsSurface, agent_summary};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubagentPlacement {
    Dock,
    Sidebar,
}
#[derive(Clone)]
pub struct BrowserActions {
    pub hydrate: HydrateScope,
    pub place: PlaceSurface,
    pub close: CloseSurface,
}
pub type HydrateScope = Rc<dyn Fn(Option<SessionId>, &mut Window, &mut App)>;
pub type PlaceSurface = Rc<dyn Fn(SessionId, SubagentPlacement, &mut Window, &mut App)>;
pub type CloseSurface = Rc<dyn Fn(&SessionId, &mut Window, &mut App)>;
mod controls;
use controls::placement_controls;

/// Workspace presentation commands carry no session identity. The retained host
/// captures its own workspace lifetime when constructing these callbacks.
#[derive(Clone)]
pub struct WorkspaceBrowserActions {
    pub hydrate: HydrateScope,
    pub place: PlaceBrowser,
    pub close: CloseBrowser,
}

pub type PlaceBrowser = Rc<dyn Fn(SubagentPlacement, &mut Window, &mut App)>;
pub type CloseBrowser = Rc<dyn Fn(&mut Window, &mut App)>;
