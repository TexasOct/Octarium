use octarium_domain::session::tool::{ToolCategory, ToolPresentation};

use super::{bounded, presentation};

#[test]
fn source_owned_facts_keep_category_and_target_without_interpreting_names() {
    let mut facts = ToolPresentation::default();
    facts.category = ToolCategory::Read;
    facts.target = Some("/repo/src/main.rs".into());
    facts.preview = "12".into();
    let header = presentation(Some(&facts));
    assert_eq!(header.category, ToolCategory::Read);
    assert_eq!(header.target, facts.target);
    assert_eq!(header.preview, "12");
    assert_eq!(presentation(None).category, ToolCategory::Generic);
    assert!(presentation(None).target.is_none());
}

#[test]
fn arbitrary_agent_facts_support_commands_and_multiple_targets() {
    let mut command = ToolPresentation::default();
    command.category = ToolCategory::Execute;
    command.preview = "printf '文'".into();
    assert_eq!(presentation(Some(&command)).preview, "printf '文'");
    let mut files = ToolPresentation::default();
    files.category = ToolCategory::Edit;
    files.target = Some("a.rs, b.rs".into());
    let summary = presentation(Some(&files));
    assert_eq!(summary.target.as_deref(), Some("a.rs, b.rs"));
    assert!(summary.preview.is_empty());
}

#[test]
fn summaries_preserve_punctuation_and_unicode() {
    assert_eq!(
        bounded("  [done]  \"quoted\"\n\tvalue"),
        "[done] \"quoted\" value"
    );
    assert_eq!(bounded(&"界".repeat(61)), format!("{}…", "界".repeat(60)));
}

#[test]
fn ansi_summaries_clean_before_truncating_and_preserve_literal_brackets() {
    let source = format!("\x1b[2m\x1b[31m{}\x1b[0m", "界".repeat(61));
    assert_eq!(bounded(&source), format!("{}…", "界".repeat(60)));
    assert_eq!(
        bounded("\x1b]52;c;secret\x07\x1b[31mERROR\x1b[0m\n detail"),
        "ERROR detail"
    );
    assert_eq!(bounded(r"[31m literal \x1b[0m"), r"[31m literal \x1b[0m");
    let mut facts = ToolPresentation::default();
    facts.preview = "\x1b[32mok\x1b[0m".into();
    assert_eq!(presentation(Some(&facts)).preview, "ok");
    assert_eq!(facts.preview, "\x1b[32mok\x1b[0m");
}
