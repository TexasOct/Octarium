//! Runtime rendering: verbatim external text and deduplicated fallback diagnostics.

use octarium_domain::settings::locale::SupportedLocale;

use crate::{
    catalog::{Catalog, load},
    message::{MessageId, UiText, UiValue},
};

#[test]
fn catalogs_share_parsed_messages_but_keep_diagnostics_independent() {
    let mut first = Catalog::new();
    let second = Catalog::new();
    for (left, right) in [
        (&first.english, &second.english),
        (&first.chinese, &second.chinese),
    ] {
        let left = left.get_message("locale-tooltip").unwrap();
        let right = right.get_message("locale-tooltip").unwrap();
        assert!(std::ptr::eq(left.value().unwrap(), right.value().unwrap()));
    }
    first.record_timezone_fallback(SupportedLocale::EnUs);
    assert_eq!(first.diagnostics().len(), 1);
    assert!(second.diagnostics().is_empty());
}

#[test]
fn threads_share_parsed_resources_without_sharing_formatters_or_diagnostics() {
    let run = |count: u64| {
        std::thread::spawn(move || {
            let mut catalog = Catalog::new();
            let pattern = catalog
                .english
                .get_message("locale-tooltip")
                .unwrap()
                .value()
                .unwrap() as *const _ as usize;
            let rendered = catalog.tr(
                SupportedLocale::EnUs,
                MessageId::SessionOperationsCount,
                &[("count", UiValue::Unsigned(count))],
            );
            catalog.record_timezone_fallback(SupportedLocale::EnUs);
            catalog.record_timezone_fallback(SupportedLocale::EnUs);
            (pattern, rendered, catalog.diagnostics().to_vec())
        })
    };
    let first = run(1);
    let second = run(2);
    let (first_pattern, first_text, first_diagnostics) = first.join().unwrap();
    let (second_pattern, second_text, second_diagnostics) = second.join().unwrap();
    assert_eq!(first_pattern, second_pattern);
    assert_eq!(first_text, "1 operation");
    assert_eq!(second_text, "2 operations");
    assert_eq!(first_diagnostics, second_diagnostics);
    assert_eq!(
        first_diagnostics.len(),
        1,
        "deduplication stays catalog-local"
    );
    assert!(Catalog::new().diagnostics().is_empty());
}

#[test]
fn cached_parse_failures_are_reported_to_each_catalogs_own_diagnostics() {
    use crate::{
        catalog::{ParsedResource, bundle},
        diagnostics::{DiagnosticKind, Diagnostics},
    };
    let malformed = ParsedResource::new("invalid = {\n");
    assert!(malformed.parse_error);
    let mut first = Diagnostics::with_logger(None);
    let mut second = Diagnostics::with_logger(None);
    let _ = bundle(SupportedLocale::EnUs, &malformed, &mut first);
    let _ = bundle(SupportedLocale::EnUs, &malformed, &mut first);
    assert!(second.entries().is_empty());
    let _ = bundle(SupportedLocale::EnUs, &malformed, &mut second);
    assert_eq!(first.entries(), second.entries());
    assert_eq!(first.entries().len(), 1);
    assert_eq!(first.entries()[0].kind, DiagnosticKind::Parse);
}

#[test]
fn workspace_title_and_operation_counts_use_semantic_localized_copy() {
    let mut catalog = Catalog::new();
    for (locale, title, counts) in [
        (
            SupportedLocale::EnUs,
            "Workspaces",
            ["0 operations", "1 operation", "2 operations"],
        ),
        (
            SupportedLocale::ZhCn,
            "工作空间",
            ["0 个操作", "1 个操作", "2 个操作"],
        ),
    ] {
        assert_eq!(
            catalog.tr(locale, MessageId::NavigatorWorkspaces, &[]),
            title
        );
        for (count, expected) in counts.into_iter().enumerate() {
            assert_eq!(
                catalog.tr(
                    locale,
                    MessageId::SessionOperationsCount,
                    &[("count", UiValue::Unsigned(count as u64))],
                ),
                expected,
            );
        }
    }
}

#[test]
fn external_text_is_not_looked_up_or_modified() {
    let mut catalog = Catalog::new();
    let payload = "用户 /tmp/🦀\nraw: { $not-a-key }";
    assert_eq!(
        catalog.render(SupportedLocale::ZhCn, &UiText::verbatim(payload)),
        payload
    );
    let wrapped = UiText::message(MessageId::CoreReadFailed)
        .with_arg("path", UiValue::Text(payload.into()))
        .with_arg("reason", UiValue::Text("ENOENT".into()));
    assert!(
        catalog
            .render(SupportedLocale::ZhCn, &wrapped)
            .contains(payload)
    );
}

#[test]
fn deduplicates_fallback_diagnostics() {
    let mut catalog = Catalog::new();
    catalog.chinese = load(SupportedLocale::ZhCn, "", &mut catalog.diagnostics);
    for _ in 0..2 {
        assert_eq!(
            catalog.tr(SupportedLocale::ZhCn, MessageId::LocaleTooltip, &[]),
            "Choose language"
        );
    }
    assert_eq!(
        catalog
            .diagnostics()
            .iter()
            .filter(|d| d.key == "locale-tooltip")
            .count(),
        1
    );
}

#[test]
fn task_panel_count_and_disclosure_are_localized() {
    let mut catalog = Catalog::new();
    for (locale, count, expand, collapse, tree) in [
        (
            SupportedLocale::EnUs,
            "Tasks · 7",
            "Expand full task",
            "Collapse task",
            "Full tree",
        ),
        (
            SupportedLocale::ZhCn,
            "任务 · 7",
            "展开完整任务",
            "收起任务",
            "完整树",
        ),
    ] {
        assert_eq!(
            catalog.tr(
                locale,
                MessageId::SubagentsTasksCount,
                &[("count", UiValue::Unsigned(7))]
            ),
            count
        );
        for (key, expected) in [
            (MessageId::SubagentsExpandTask, expand),
            (MessageId::SubagentsCollapseTask, collapse),
            (MessageId::SubagentsFullTree, tree),
        ] {
            assert_eq!(catalog.tr(locale, key, &[]), expected);
        }
    }
}
