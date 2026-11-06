//! Embedded Fluent resources, active-to-English fallback, and safe diagnostics.

use fluent_bundle::{FluentArgs, FluentBundle, FluentResource};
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

pub struct Catalog {
    english: FluentBundle<FluentResource>,
    chinese: FluentBundle<FluentResource>,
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
        let english = load(SupportedLocale::EnUs, ENGLISH_RESOURCE, &mut diagnostics);
        let chinese = load(SupportedLocale::ZhCn, CHINESE_RESOURCE, &mut diagnostics);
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

fn load(
    locale: SupportedLocale,
    ftl: &str,
    diagnostics: &mut Diagnostics,
) -> FluentBundle<FluentResource> {
    let langid: LanguageIdentifier = locale.tag().parse().expect("static locale tag");
    let mut bundle = FluentBundle::new(vec![langid]);
    // External values must remain byte-identical; no invisible isolation characters.
    bundle.set_use_isolating(false);
    match FluentResource::try_new(ftl.to_owned()) {
        Ok(resource) => {
            if bundle.add_resource(resource).is_err() {
                diagnostics.record(locale, "catalog", DiagnosticKind::AddResource);
            }
        }
        Err((resource, _)) => {
            diagnostics.record(locale, "catalog", DiagnosticKind::Parse);
            if bundle.add_resource(resource).is_err() {
                diagnostics.record(locale, "catalog", DiagnosticKind::AddResource);
            }
        }
    }
    bundle
}

fn format_message(
    bundle: &FluentBundle<FluentResource>,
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
