//! Retained UI hosting and lossless layout adaptation.
#![doc = include_str!("../docs/adding-a-page.md")]
mod close;
mod dock;
mod identity;
mod panel;
mod registry;
mod snapshot;
mod window;

pub use close::{CloseRequest, CloseResolution, CloseSink};
pub use dock::{
    DockHost, center_placeholder_card,
    placeholder::PlaceholderPanel as UnavailablePanel,
    restore::{RestoreOutcome, RestoreReport, RestoreRequest},
    skin::{DockAction, DockActions, MaterialDockSkin},
    strip::DockTabStrip,
};
pub use identity::{HostScope, PanelKey, PanelKind};
pub use panel::{PanelPresentation, PanelRegistration};
pub use registry::{PanelFactory, PanelRegistry};
pub use snapshot::{dock_from_gpui, dock_to_gpui, encode_panel_state};
pub use window::{WindowCloseRequest, WindowCloseSink, WindowHost, WindowSpec};
