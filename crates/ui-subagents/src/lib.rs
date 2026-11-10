//! Renderer-neutral subagent presentation model.
//!
//! Compiled surface: [`subagents::model`] (ordered/folded row projection, task
//! cards, detail tabs, inspection mapping) and [`stream`]'s neutral half (child
//! message projection, coherence and content-loss checks, evidence keys). The
//! retained surfaces (browser, panels, controls, host, tree), the stream renderer
//! and their GPUI tests are kept as reference source but are not compiled.
pub mod stream;
pub mod subagents;

// Removed with the GPUI renderer (2026-11-09). Re-enabling needs `gpui-kit`,
// The reference source for these modules now lives under the crate's
// `reference/` directory (same relative paths), so it never compiles and is not
// mistaken for an orphaned module by tooling.
// `octarium-i18n`, `octarium-pi`, `octarium-service`, `octarium-sessions`,
// `octarium-test-support`, `octarium-ui-{framework,message,sessions,text,theme}`
// and `serde_json` back in Cargo.toml, plus `autotests` re-enabled.
//
// mod browser;
// mod controls;
// mod empty;
// pub mod host;
// mod panel;
//
// pub use browser::{ConversationSource, SubagentsBrowser};
// pub use panel::{SubagentDockPanel, WorkspaceBrowserPanel};
// pub use stream::render_subagent_stream;
// pub use subagents::{AgentSummary, OpenAgentSink, SubagentsSurface, agent_summary};
