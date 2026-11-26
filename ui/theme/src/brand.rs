//! Official agent artwork shared across product surfaces.
use crate::style::dimension;
use nsh_core::{element::ImageSrc, prelude::*};
use octarium_domain::workspace::TerminalAgentKind;

/// Stable registered keys, never display labels. Unknown agents have no mark.
pub fn agent_brand(key: &str) -> Option<TerminalAgentKind> {
    match key.trim().to_ascii_lowercase().as_str() {
        "pi" => Some(TerminalAgentKind::Pi),
        "claude" | "claude-code" | "claude_code" | "claude-acp" => {
            Some(TerminalAgentKind::ClaudeCode)
        }
        "codex" | "codex-acp" => Some(TerminalAgentKind::Codex),
        "opencode" | "opencode-acp" => Some(TerminalAgentKind::OpenCode),
        _ => None,
    }
}

pub fn composer_agent_mark(kind: TerminalAgentKind) -> Svg {
    agent_icon(kind)
        .w(px(dimension::COMPOSER_AGENT_MARK))
        .h(px(dimension::COMPOSER_AGENT_MARK))
}

/// A decorative agent mark. The containing control supplies its accessible name.
/// Authored brand colors are preserved; monochrome marks inherit the foreground.
pub fn agent_icon(kind: TerminalAgentKind) -> Svg {
    let markup = match kind {
        TerminalAgentKind::ClaudeCode => {
            include_str!("../../../assets/icons/brand/claude-code.svg")
        }
        TerminalAgentKind::Codex => include_str!("../../../assets/icons/brand/codex.svg"),
        TerminalAgentKind::OpenCode => include_str!("../../../assets/icons/brand/opencode.svg"),
        TerminalAgentKind::Pi => include_str!("../../../assets/icons/brand/pi.svg"),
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
