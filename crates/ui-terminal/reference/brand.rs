//! Official terminal-agent marks, kept outside the product outline icon family.
//!
//! These are identity marks, not interface glyphs: they keep their own grids and
//! fills instead of the 24-unit outline contract in `octarium-ui-theme`.

use gpui_kit::component::Icon;
use octarium_api::terminal_agents::TerminalAgentKind;

const CLAUDE_CODE: &[u8] = include_bytes!("../resources/brand/claude-code.svg");
const CODEX: &[u8] = include_bytes!("../resources/brand/codex.svg");
const OPENCODE: &[u8] = include_bytes!("../resources/brand/opencode.svg");
const PI: &[u8] = include_bytes!("../resources/brand/pi.svg");

/// Raw SVG for a Dock menu row. The bytes are static so the menu can keep them.
pub fn svg(kind: TerminalAgentKind) -> &'static [u8] {
    match kind {
        TerminalAgentKind::ClaudeCode => CLAUDE_CODE,
        TerminalAgentKind::Codex => CODEX,
        TerminalAgentKind::OpenCode => OPENCODE,
        TerminalAgentKind::Pi => PI,
    }
}

/// A tintable mark for tabs and status surfaces.
pub fn icon(kind: TerminalAgentKind) -> Icon {
    Icon::default().data(svg(kind))
}

/// Small, consistent tab/status size for the product marks.
pub const SIZE: f32 = 14.;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_agent_has_an_embedded_svg() {
        for kind in [
            TerminalAgentKind::ClaudeCode,
            TerminalAgentKind::OpenCode,
            TerminalAgentKind::Codex,
            TerminalAgentKind::Pi,
        ] {
            let svg = std::str::from_utf8(svg(kind)).expect("brand SVG is UTF-8");
            assert!(svg.starts_with("<svg"), "{} must be an SVG", kind.name());
            assert!(svg.contains("viewBox="), "{} must scale", kind.name());
            assert!(
                svg.contains("currentColor") || svg.contains("#D97757") || svg.contains("#F09082")
            );
        }
    }
}
