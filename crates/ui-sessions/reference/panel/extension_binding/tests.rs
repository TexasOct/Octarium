use octarium_domain::session::message::{ExtensionMethod, ExtensionRequest};

use super::{DialogValues, ExtensionBinding};

fn request(id: &str, prefill: &str) -> ExtensionRequest {
    ExtensionRequest {
        id: id.to_owned(),
        method: ExtensionMethod::Editor,
        title: None,
        message: None,
        options: Vec::new(),
        placeholder: None,
        prefill: Some(prefill.to_owned()),
        timeout_ms: None,
        raw: serde_json::Value::Null,
    }
}

fn values(input: &str, editor: &str) -> Option<DialogValues> {
    Some(DialogValues {
        input: input.to_owned(),
        editor: editor.to_owned(),
    })
}

#[test]
fn switches_restore_independent_input_and_editor_source_bytes() {
    let mut binding = ExtensionBinding::default();
    let a = request("a", "initial\tA\n");
    let b = request("b", "initial\tB\n");
    assert_eq!(
        binding.sync(Some(&a), "", ""),
        values("initial\tA\n", "initial\tA\n")
    );
    assert_eq!(
        binding.sync(Some(&b), "input\tA\n", "editor\tA\n\n"),
        values("initial\tB\n", "initial\tB\n")
    );
    assert_eq!(
        binding.sync(Some(&a), "input\tB\n", "editor\tB\n"),
        values("input\tA\n", "editor\tA\n\n")
    );
    assert_eq!(
        binding.sync(Some(&b), "", ""),
        values("input\tB\n", "editor\tB\n")
    );
    assert_eq!(
        binding.sync(Some(&a), "", ""),
        values("", ""),
        "empty drafts override prefill independently"
    );
}

#[test]
fn same_identity_preserves_live_widgets_and_bindings_are_independent() {
    let mut first = ExtensionBinding::default();
    let mut second = ExtensionBinding::default();
    let a = request("same", "first\t\n");
    let changed = request("same", "changed\t\n");
    assert_eq!(
        first.sync(Some(&a), "", ""),
        values("first\t\n", "first\t\n")
    );
    assert_eq!(
        second.sync(Some(&changed), "", ""),
        values("changed\t\n", "changed\t\n")
    );
    assert_eq!(
        first.sync(Some(&changed), "live input", "live editor\n"),
        None
    );
    first.sync(
        Some(&request("other", "")),
        "private\t\n",
        "private editor\t\n",
    );
    assert_eq!(second.sync(Some(&a), "second input", "second editor"), None);
    assert!(second.input_drafts.is_empty());
    assert_eq!(
        first.sync(Some(&a), "", ""),
        values("private\t\n", "private editor\t\n")
    );
}

#[test]
fn eligibility_requires_bound_and_current_pending_identity() {
    let mut binding = ExtensionBinding::default();
    let a = request("a", "");
    let b = request("b", "");
    assert!(!binding.answer_eligible("a", Some(&a)));
    binding.sync(Some(&a), "", "");
    assert!(binding.answer_eligible("a", Some(&a)));
    assert!(!binding.answer_eligible("a", Some(&b)));
    assert!(!binding.answer_eligible("b", Some(&b)));
    assert!(!binding.answer_eligible("a", None));
}

#[test]
fn refusal_preserves_drafts_and_acceptance_removes_only_matched_drafts() {
    let mut binding = ExtensionBinding::default();
    let a = request("a", "prefill A");
    let b = request("b", "prefill B");
    binding.sync(Some(&a), "", "");
    binding.sync(Some(&b), "unsent\tA\n", "unsent editor\tA\n");
    binding.sync(Some(&a), "unsent\tB\n", "unsent editor\tB\n");
    binding.answer_result("a", false);
    assert_eq!(
        binding.input_drafts.get("a").map(String::as_str),
        Some("unsent\tA\n")
    );
    assert_eq!(
        binding.editor_drafts.get("a").map(String::as_str),
        Some("unsent editor\tA\n")
    );
    binding.answer_result("b", true);
    assert_eq!(
        binding.input_drafts.get("b").map(String::as_str),
        Some("unsent\tB\n")
    );
    binding.answer_result("a", true);
    assert!(!binding.input_drafts.contains_key("a"));
    assert!(!binding.editor_drafts.contains_key("a"));
    assert_eq!(binding.sync(Some(&a), "live\t\n", "live editor\t\n"), None);
    assert_eq!(
        binding.sync(None, "live\t\n", "live editor\t\n"),
        values("", "")
    );
    assert_eq!(
        binding.sync(Some(&b), "", ""),
        values("unsent\tB\n", "unsent editor\tB\n")
    );
}

#[test]
fn observed_expiry_clears_widgets_and_drops_the_completed_request() {
    let mut binding = ExtensionBinding::default();
    let a = request("a", "prefill\t\n");
    let b = request("b", "");
    binding.sync(Some(&a), "", "");
    binding.sync(Some(&b), "expired input\t\n", "expired editor\t\n");
    binding.sync(Some(&a), "other input", "other editor");
    assert_eq!(
        binding.sync(None, "expired input\t\n", "expired editor\t\n"),
        values("", "")
    );
    assert!(!binding.input_drafts.contains_key("a"));
    assert!(!binding.editor_drafts.contains_key("a"));
    assert_eq!(binding.sync(None, "", ""), None);
    assert_eq!(
        binding.sync(Some(&a), "", ""),
        values("prefill\t\n", "prefill\t\n")
    );
    assert_eq!(
        binding.sync(Some(&b), "", ""),
        values("other input", "other editor")
    );
}

#[test]
fn accepted_answer_is_not_archived_when_next_request_arrives_directly() {
    let mut binding = ExtensionBinding::default();
    let a = request("a", "original prefill\t\n");
    let b = request("b", "next");
    binding.sync(Some(&a), "", "");
    binding.answer_result("a", true);
    assert_eq!(
        binding.sync(Some(&b), "submitted input\t\n", "submitted editor\t\n"),
        values("next", "next")
    );
    assert_eq!(
        binding.sync(Some(&a), "B", "B editor"),
        values("original prefill\t\n", "original prefill\t\n")
    );
}
