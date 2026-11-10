//! Renderer-neutral panel and host identity.
//!
//! Only [`identity`] is compiled: `HostScope`, `PanelKey` and `PanelKind` name a
//! dock panel/leaf losslessly and are what persisted snapshots and restore
//! validation compare. Hosting, the dock views, panel registry, window close
//! transactions and the GPUI↔domain snapshot conversion are kept as reference
//! source but no longer compiled.

mod identity;

pub use identity::{HostScope, PanelKey, PanelKind};

// Removed with the GPUI renderer (2026-11-09); re-enabling needs `gpui-kit` and
// The reference source for these modules now lives under the crate's
// `reference/` directory (same relative paths), so it never compiles and is not
// mistaken for an orphaned module by tooling.
// `octarium-domain` back in Cargo.toml, plus removing `autotests = false` (which
// keeps `tests/` — dock hosting, material actions, hosted tab rows — as reference
// source instead of failing to build). `snapshot.rs` mixes a GPUI-typed
// `encode_panel_state` with panels_from/to_gpui; the neutral half
// (`octarium_domain::workspace::encode_panel_payload`) already lives in domain.
//
// mod close;
// mod dock;
// mod panel;
// mod registry;
// mod snapshot;
// mod window;
//
// pub use close::{CloseRequest, CloseResolution, CloseSink};
// pub use dock::{
//     DockHost, center_placeholder_card,
//     placeholder::PlaceholderPanel as UnavailablePanel,
//     restore::{RestoreOutcome, RestoreReport, RestoreRequest},
//     skin::{DockAction, DockActions, MaterialDockSkin},
//     strip::DockTabStrip,
// };
// pub use panel::{PanelPresentation, PanelRegistration};
// pub use registry::{PanelFactory, PanelRegistry};
// pub use snapshot::{dock_from_gpui, dock_to_gpui, encode_panel_state};
// pub use window::{WindowCloseRequest, WindowCloseSink, WindowHost, WindowSpec};
