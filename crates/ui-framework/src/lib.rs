//! Retained UI hosting and lossless layout adaptation.
#![doc = include_str!("../docs/adding-a-page.md")]
mod close;
mod dock;
mod identity;
mod panel;
mod registry;
mod snapshot;
mod window;

pub use window::{WindowCloseRequest, WindowCloseSink, WindowHost, WindowSpec};

pub use close::{CloseRequest, CloseResolution, CloseSink};
pub use dock::DockHost;
pub use dock::center_placeholder_card;
pub use dock::placeholder::PlaceholderPanel as UnavailablePanel;
pub use dock::restore::{RestoreOutcome, RestoreReport, RestoreRequest};
pub use dock::skin::{DockAction, DockActions, MaterialDockSkin};
pub use dock::strip::DockTabStrip;
pub use identity::{HostScope, PanelKey, PanelKind};
pub use panel::{PanelPresentation, PanelRegistration};
pub use registry::{PanelFactory, PanelRegistry};
pub use snapshot::{dock_from_gpui, dock_to_gpui};

#[cfg(test)]
use minipi_backend::{files, workspaces};
#[cfg(test)]
use minipi_domain as domain;
