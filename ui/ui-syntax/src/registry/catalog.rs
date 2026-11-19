//! The accepted catalog snapshot and the catalog types a consumer reads:
//! language detection hints and theme selection.
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Arc,
};

use syntect::{
    highlighting::Theme,
    parsing::{Scope, SyntaxReference, SyntaxSet},
};

use crate::bundled;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResourceKind {
    Syntax,
    Theme,
    Directory,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceDiagnostic {
    pub kind: ResourceKind,
    pub path: Option<PathBuf>,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguageInfo {
    /// Stable manual language identity: the grammar's Sublime scope.
    pub id: String,
    pub name: String,
    pub extensions: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThemeInfo {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResourceStatus {
    pub syntax_revision: u64,
    pub theme_revision: u64,
    pub diagnostics: Vec<ResourceDiagnostic>,
}

pub struct Snapshot {
    pub syntaxes: Arc<SyntaxSet>,
    pub themes: BTreeMap<String, Arc<Theme>>,
    pub syntax_revision: u64,
    pub theme_revision: u64,
}

impl Snapshot {
    pub fn syntax(&self, id: &str) -> &SyntaxReference {
        let id = if id == "source.jsx" { "source.tsx" } else { id };
        Scope::new(id)
            .ok()
            .and_then(|scope| self.syntaxes.find_syntax_by_scope(scope))
            .unwrap_or_else(|| self.syntaxes.find_syntax_plain_text())
    }

    /// The canonical language ID for this accepted grammar allocation. Does no
    /// I/O: the path and first line come from the owning file resource.
    pub fn detect(&self, path: &Path, first_line: &str) -> String {
        if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("jsx"))
        {
            return "source.jsx".into();
        }
        let syntaxes = &self.syntaxes;
        // Preserve case-sensitive upstream extensions before Syntect's
        // case-insensitive fallback: .c/.C and .m/.M name different languages.
        // Search backwards so accepted external definitions retain precedence.
        let by_extension = |extension: &str| {
            syntaxes
                .syntaxes()
                .iter()
                .rev()
                .find(|syntax| syntax.file_extensions.iter().any(|ext| ext == extension))
                .or_else(|| syntaxes.find_syntax_by_extension(extension))
        };
        let syntax = path
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(by_extension)
            .or_else(|| {
                path.extension()
                    .and_then(|extension| extension.to_str())
                    .and_then(by_extension)
            })
            .or_else(|| syntaxes.find_syntax_by_first_line(first_line))
            .unwrap_or_else(|| syntaxes.find_syntax_plain_text());
        syntax.scope.to_string()
    }
    pub fn theme(&self, dark: bool, selected: Option<&str>) -> (Arc<Theme>, Option<String>) {
        let fallback = if dark {
            bundled::DARK_THEME
        } else {
            bundled::LIGHT_THEME
        };
        let error = selected
            .filter(|id| !self.themes.contains_key(*id))
            .map(|id| format!("Highlight theme '{id}' is unavailable; using {fallback}"));
        let id = selected
            .filter(|id| self.themes.contains_key(*id))
            .unwrap_or(fallback);
        (self.themes[id].clone(), error)
    }
}
