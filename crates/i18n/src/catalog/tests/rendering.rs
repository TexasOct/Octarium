//! Runtime rendering: verbatim external text and deduplicated fallback diagnostics.

use octarium_domain::settings::locale::SupportedLocale;

use crate::{
    catalog::{Catalog, load},
    message::{MessageId, UiText, UiValue},
};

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
