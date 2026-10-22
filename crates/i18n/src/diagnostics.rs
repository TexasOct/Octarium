//! Sanitized catalog diagnostics. Only static message identifiers are retained.

use std::collections::HashSet;

use minipi_domain::settings::locale::SupportedLocale;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DiagnosticKind {
    Parse,
    AddResource,
    MissingKey,
    Format,
    TimeZone,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Diagnostic {
    pub locale: SupportedLocale,
    pub key: &'static str,
    pub kind: DiagnosticKind,
}

#[derive(Default)]
pub struct Diagnostics {
    seen: HashSet<Diagnostic>,
    entries: Vec<Diagnostic>,
}

impl Diagnostics {
    pub fn record(&mut self, locale: SupportedLocale, key: &'static str, kind: DiagnosticKind) {
        let entry = Diagnostic { locale, key, kind };
        if self.seen.insert(entry.clone()) {
            #[cfg(debug_assertions)]
            eprintln!("i18n {:?} {:?} {}", locale, kind, key);
            self.entries.push(entry);
        }
    }

    pub fn entries(&self) -> &[Diagnostic] {
        &self.entries
    }
}
