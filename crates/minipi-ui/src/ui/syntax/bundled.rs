//! Unmodified upstream resources. See resources/syntax/README.md for revisions.
use std::io::Cursor;

use syntect::{
    highlighting::{Theme, ThemeSet},
    parsing::{SyntaxDefinition, SyntaxSetBuilder},
};

macro_rules! packages {
    ($($path:literal),* $(,)?) => {
        const PACKAGES: &[(&str, &str)] = &[$(($path, include_str!(concat!("../../../resources/syntax/grammars/packages/", $path)))),*];
    };
}

packages!(
    "CSS/CSS.sublime-syntax",
    "Go/Go.sublime-syntax",
    "HTML/HTML.sublime-syntax",
    "JavaScript/JavaScript.sublime-syntax",
    "JavaScript/JSON.sublime-syntax",
    "JavaScript/Regular Expressions (JavaScript).sublime-syntax",
    "Markdown/Markdown.sublime-syntax",
    "Python/Python.sublime-syntax",
    "Python/Regular Expressions (Python).sublime-syntax",
    "Rust/Rust.sublime-syntax",
    "ShellScript/Bash.sublime-syntax",
    "ShellScript/commands-builtin-shell-bash.sublime-syntax",
    "ShellScript/Shell-Unix-Generic.sublime-syntax",
    "SQL/SQL.sublime-syntax",
    "YAML/YAML.sublime-syntax",
);

const EXTRA: &[(&str, &str)] = &[
    (
        "TypeScript.sublime-syntax",
        include_str!("../../../resources/syntax/grammars/TypeScript.sublime-syntax"),
    ),
    (
        "TypeScriptReact.sublime-syntax",
        include_str!("../../../resources/syntax/grammars/TypeScriptReact.sublime-syntax"),
    ),
    (
        "TOML.sublime-syntax",
        include_str!("../../../resources/syntax/grammars/TOML.sublime-syntax"),
    ),
    (
        "mermaid.sublime-syntax",
        include_str!("../../../resources/syntax/grammars/mermaid.sublime-syntax"),
    ),
];

pub(super) fn definitions() -> Result<Vec<SyntaxDefinition>, String> {
    let mut builder = SyntaxSetBuilder::new();
    builder.add_plain_text_syntax();
    let mut definitions = builder.syntaxes().to_vec();
    for (name, source) in PACKAGES.iter().chain(EXTRA) {
        definitions.push(
            SyntaxDefinition::load_from_str(source, true, Some(name))
                .map_err(|e| format!("{name}: {e}"))?,
        );
    }
    Ok(definitions)
}

pub(super) const LIGHT_THEME: &str = "builtin:InspiredGitHub";
pub(super) const DARK_THEME: &str = "builtin:base16-ocean.dark";

pub(super) fn themes() -> Result<Vec<(&'static str, Theme)>, String> {
    [
        (
            LIGHT_THEME,
            include_str!("../../../resources/syntax/themes/InspiredGitHub.tmTheme"),
        ),
        (
            DARK_THEME,
            include_str!("../../../resources/syntax/themes/base16-ocean.dark.tmTheme"),
        ),
    ]
    .into_iter()
    .map(|(id, source)| {
        ThemeSet::load_from_reader(&mut Cursor::new(source))
            .map(|theme| (id, theme))
            .map_err(|e| format!("{id}: {e}"))
    })
    .collect()
}
