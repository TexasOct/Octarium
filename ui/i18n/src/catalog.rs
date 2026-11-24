//! Embedded Fluent resources, active-to-English fallback, and safe diagnostics.

use std::sync::{Arc, OnceLock};

use fluent_bundle::{FluentArgs, FluentResource, concurrent::FluentBundle};
use octarium_domain::settings::locale::SupportedLocale;
use unic_langid::LanguageIdentifier;

use super::{
    diagnostics::{DiagnosticKind, Diagnostics},
    message::{MessageId, UiText, UiValue},
};

const ENGLISH_RESOURCE: &str = include_str!("../locales/en-US.ftl");
const CHINESE_RESOURCE: &str = include_str!("../locales/zh-CN.ftl");

#[cfg(test)]
mod tests;

/// Immutable parsed resources are process-wide; formatter memoizers and
/// diagnostic/logger custody remain local to each catalog.
struct ParsedResource {
    resource: Arc<FluentResource>,
    parse_error: bool,
}

impl ParsedResource {
    fn new(ftl: &str) -> Self {
        let (resource, parse_error) = match FluentResource::try_new(ftl.to_owned()) {
            Ok(resource) => (resource, false),
            Err((resource, _)) => (resource, true),
        };
        Self {
            resource: Arc::new(resource),
            parse_error,
        }
    }
}

fn resources() -> &'static [ParsedResource; 2] {
    static RESOURCES: OnceLock<[ParsedResource; 2]> = OnceLock::new();
    RESOURCES.get_or_init(|| {
        [
            ParsedResource::new(ENGLISH_RESOURCE),
            ParsedResource::new(CHINESE_RESOURCE),
        ]
    })
}

pub struct Catalog {
    english: FluentBundle<Arc<FluentResource>>,
    chinese: FluentBundle<Arc<FluentResource>>,
    diagnostics: Diagnostics,
}

impl Default for Catalog {
    fn default() -> Self {
        Self::new()
    }
}

impl Catalog {
    pub fn new() -> Self {
        let mut diagnostics = Diagnostics::default();
        let [english, chinese] = resources();
        let english = bundle(SupportedLocale::EnUs, english, &mut diagnostics);
        let chinese = bundle(SupportedLocale::ZhCn, chinese, &mut diagnostics);
        Self {
            english,
            chinese,
            diagnostics,
        }
    }

    pub fn diagnostics(&self) -> &[super::diagnostics::Diagnostic] {
        self.diagnostics.entries()
    }

    pub fn record_timezone_fallback(&mut self, locale: SupportedLocale) {
        self.diagnostics
            .record(locale, "time-absolute", DiagnosticKind::TimeZone);
    }

    pub fn render(&mut self, locale: SupportedLocale, text: &UiText) -> String {
        match text {
            UiText::Verbatim(value) => value.clone(),
            UiText::Message { id, args } => self.tr(locale, *id, args),
        }
    }

    pub fn tr(
        &mut self,
        locale: SupportedLocale,
        id: MessageId,
        args: &[(&'static str, UiValue)],
    ) -> String {
        let key = id.key();
        let mut values = FluentArgs::new();
        for (name, value) in args {
            match value {
                UiValue::Text(value) => values.set(*name, value.as_str()),
                UiValue::Integer(value) => values.set(*name, *value),
                UiValue::Unsigned(value) => values.set(*name, *value),
                UiValue::Decimal(value) => values.set(*name, *value),
            }
        }
        if locale == SupportedLocale::ZhCn
            && let Some(text) =
                format_message(&self.chinese, id, &values, locale, &mut self.diagnostics)
        {
            return text;
        }
        if let Some(text) = format_message(
            &self.english,
            id,
            &values,
            SupportedLocale::EnUs,
            &mut self.diagnostics,
        ) {
            return text;
        }
        key.to_owned()
    }
}

#[cfg(test)]
fn load(
    locale: SupportedLocale,
    ftl: &str,
    diagnostics: &mut Diagnostics,
) -> FluentBundle<Arc<FluentResource>> {
    bundle(locale, &ParsedResource::new(ftl), diagnostics)
}

fn bundle(
    locale: SupportedLocale,
    resource: &ParsedResource,
    diagnostics: &mut Diagnostics,
) -> FluentBundle<Arc<FluentResource>> {
    let langid: LanguageIdentifier = locale.tag().parse().expect("static locale tag");
    let mut bundle = FluentBundle::new_concurrent(vec![langid]);
    // External values must remain byte-identical; no invisible isolation characters.
    bundle.set_use_isolating(false);
    if resource.parse_error {
        diagnostics.record(locale, "catalog", DiagnosticKind::Parse);
    }
    if bundle.add_resource(resource.resource.clone()).is_err() {
        diagnostics.record(locale, "catalog", DiagnosticKind::AddResource);
    }
    bundle
}

fn format_message(
    bundle: &FluentBundle<Arc<FluentResource>>,
    id: MessageId,
    args: &FluentArgs<'_>,
    locale: SupportedLocale,
    diagnostics: &mut Diagnostics,
) -> Option<String> {
    let key = id.key();
    let pattern = match bundle.get_message(key).and_then(|message| message.value()) {
        Some(pattern) => pattern,
        None => {
            diagnostics.record(locale, key, DiagnosticKind::MissingKey);
            return None;
        }
    };
    let mut errors = Vec::new();
    let value = bundle
        .format_pattern(pattern, Some(args), &mut errors)
        .into_owned();
    if !errors.is_empty() || value.trim().is_empty() {
        diagnostics.record(locale, key, DiagnosticKind::Format);
        return None;
    }
    Some(value)
}
