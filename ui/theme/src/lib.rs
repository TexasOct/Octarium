//! Shared product design roles and toolkit-independent values.
//!
//! [`design`] is the Modern contract every NSH view consumes; [`style`] is its
//! one NSH adapter (tokens, `ModernStyled` and recipes shared across features).
//! [`fonts`] and [`icons`] hold the data and measured constraints the retired
//! GPUI renderer used to own, in neutral form.
//!
//! [`style`] maps into NSH; [`design::weight`] names its exact font weights.
//! Neither holds reactive or window state. Application state, persisted
//! appearance choices and business policy stay in their owners. [`viewport`] is
//! the one exception: the host that draws describes how it resolves geometry,
//! and the client installs that description above the shell.

pub mod brand;
pub mod design;
pub mod fonts;
pub mod icons;
pub mod native;
pub mod occlusion;
pub mod style;
pub mod viewport;
