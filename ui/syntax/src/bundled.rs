//! Unmodified upstream resources. See the workspace’s assets/syntax/README.md for revisions.
use std::io::Cursor;

use syntect::{
    highlighting::{Theme, ThemeSet},
    parsing::{SyntaxDefinition, SyntaxSetBuilder},
};

// build.rs discovers files recursively and embeds their bytes in the binary.
include!(concat!(env!("OUT_DIR"), "/bundled_syntax.rs"));

#[cfg(test)]
mod tests;

pub fn definitions() -> Result<Vec<SyntaxDefinition>, String> {
    let mut builder = SyntaxSetBuilder::new();
    builder.add_plain_text_syntax();
    let mut definitions = builder.syntaxes().to_vec();
    for (name, source) in GRAMMARS {
        definitions.push(
            SyntaxDefinition::load_from_str(source, true, Some(name))
                .map_err(|e| format!("{name}: {e}"))?,
        );
    }
    // C, C++ and Objective-C all claim .h. This is a detection tie-break,
    // not an asset allowlist; external definitions still load after built-ins.
    definitions.sort_by_key(|definition| definition.scope.to_string() == "source.c++");
    Ok(definitions)
}

pub const LIGHT_THEME: &str = "builtin:Catppuccin Latte";
pub const DARK_THEME: &str = "builtin:Catppuccin Mocha";

pub fn themes() -> Result<Vec<(&'static str, Theme)>, String> {
    for required in [LIGHT_THEME, DARK_THEME] {
        if !THEMES.iter().any(|(id, _)| *id == required) {
            return Err(format!("missing default highlight theme: {required}"));
        }
    }
    THEMES
        .iter()
        .map(|(id, source)| {
            ThemeSet::load_from_reader(&mut Cursor::new(source))
                .map_err(|e| format!("{id}: {e}"))
                .and_then(|mut theme| {
                    if theme.settings.foreground.is_none() || theme.scopes.is_empty() {
                        return Err(format!(
                            "{id}: theme needs foreground and at least one scope rule"
                        ));
                    }
                    // Upstream OneHalfDark calls itself OneHalfLight. Correct
                    // only its display metadata; keep resource bytes intact.
                    if *id == "builtin:OneHalfDark" {
                        theme.name = Some("One Half Dark".into());
                    } else if *id == "builtin:OneHalfLight" {
                        theme.name = Some("One Half Light".into());
                    }
                    Ok((*id, theme))
                })
        })
        .collect()
}
