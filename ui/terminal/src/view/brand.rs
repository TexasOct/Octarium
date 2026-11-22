//! Official terminal-agent artwork, kept separate from the product icon family.
use nsh_core::{element::ImageSrc, prelude::*};
use octarium_api::terminal_agents::TerminalAgentKind;
use octarium_ui_theme::style::dimension;

/// A decorative agent mark. The containing control supplies its accessible name.
/// Authored brand colors are preserved; monochrome marks inherit the foreground.
pub fn agent_icon(kind: TerminalAgentKind) -> Svg {
    let markup = match kind {
        TerminalAgentKind::ClaudeCode => {
            include_str!("../../../../assets/icons/brand/claude-code.svg")
        }
        TerminalAgentKind::Codex => include_str!("../../../../assets/icons/brand/codex.svg"),
        TerminalAgentKind::OpenCode => include_str!("../../../../assets/icons/brand/opencode.svg"),
        TerminalAgentKind::Pi => include_str!("../../../../assets/icons/brand/pi.svg"),
    };
    svg(ImageSrc::svg_markup(markup))
        .flex_none()
        .w(px(dimension::ICON))
        .h(px(dimension::ICON))
        // Intrinsic SVG dimensions must not inflate an ancestor's scroll range.
        .overflow_hidden()
}

#[cfg(test)]
mod tests;
