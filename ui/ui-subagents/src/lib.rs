//! The Subagents feature: observed child inventory, bounded evidence, the
//! canonical child conversation reading and their NSH views.
//!
//! - [`subagents::model`]: ordered/folded inventory rows, task cards, detail tabs and inspection
//!   mapping.
//! - [`stream`]: child message projection, coherence, content-loss checks, evidence keys and the
//!   canonical child ancestry replay with its live tail.
//! - [`reading`]: the retained child reader over the shared `octarium_ui_message` presentation and
//!   row DTO.
//! - [`evidence`]: bounded producer evidence for one adopted inspection.
//! - [`view_model`]: immutable records the pane reads and the intents it emits.
//! - [`view`]: the NSH pane, details and child reading.
//!
//! This crate does not depend on `ui-sessions`: it emits exact
//! [`view_model::InspectionIntent`]s and the request owner admits them.
//! Older GPUI reference sources have been removed; Git history retains them.
pub mod evidence;
pub mod reading;
pub mod stream;
pub mod subagents;
pub mod view;
pub mod view_model;
