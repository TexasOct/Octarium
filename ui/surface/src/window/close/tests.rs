use std::cell::Cell;

use super::*;

#[derive(Clone, Debug, PartialEq)]
struct Capture(u64, u64);

impl CloseScope for Capture {
    fn close_scope(&self) -> u64 {
        self.0
    }
}

#[test]
fn unknown_close_keeps_the_original_and_does_not_admit_a_replacement() {
    let original = Capture(3, 1);
    let replacement = Capture(3, 2);
    let mut queue = CloseQueue::default();
    let id = queue
        .request(original.clone(), ClosePrompt::default())
        .unwrap();
    assert_eq!(queue.confirm(id), Some(original.clone()));
    assert_eq!(queue.confirm(id), None);
    assert!(queue.fail(id, &original, "receipt lost".into(), true));
    queue.cancel(id);
    assert_eq!(
        queue.request(replacement.clone(), ClosePrompt::default()),
        None
    );
    assert!(!queue.resolve(id, &replacement));
    assert!(queue.resolve(id, &original));
    assert!(queue.requests.is_empty());
}

struct Summary(&'static str);

impl CloseSummary for Summary {
    fn id(&self) -> &'static str {
        self.0
    }

    fn row(&self, count: usize) -> Option<ClosePromptItem> {
        (count > 0).then(|| ClosePromptItem {
            icon: self.0,
            label: UiText::verbatim(count.to_string()),
            danger: false,
        })
    }
}

#[test]
fn summary_keeps_registration_order_and_omits_empty_groups() {
    let mut groups = CloseGroups::default();
    groups.register(&Summary("files"));
    groups.register(&Summary("sessions"));
    groups.register(&Summary("terminals"));
    let rows = groups.rows_for(|id| match id {
        "files" => 2,
        "terminals" => 1,
        _ => 0,
    });
    assert_eq!(
        rows.iter().map(|row| row.icon).collect::<Vec<_>>(),
        ["files", "terminals"]
    );
    assert_eq!(rows[0].label, UiText::verbatim("2"));
    assert_eq!(rows[1].label, UiText::verbatim("1"));
}

#[test]
fn save_decisions_sort_before_process_closes() {
    let mut kinds = [
        CloseKind::Confirm(ClosePrompt::default()),
        CloseKind::Direct,
        CloseKind::Decide(ClosePrompt::default()),
    ];
    kinds.sort_by_key(CloseKind::order);
    assert!(matches!(kinds[0], CloseKind::Decide(_)));
}

struct DecisionJob(Cell<Option<CloseDecision>>);

impl CloseJob for DecisionJob {
    fn poll(&self) -> CloseProgress {
        match self.0.get() {
            None => CloseProgress::Pending,
            Some(CloseDecision::KeepOpen) => CloseProgress::Cancelled,
            Some(_) => CloseProgress::Closed,
        }
    }

    fn decide(&self, decision: CloseDecision) -> Result<(), String> {
        self.0.set(Some(decision));
        Ok(())
    }

    fn needs_decision(&self) -> bool {
        self.0.get().is_none()
    }
}

#[test]
fn erased_handle_polls_the_same_job_across_a_decision() {
    let handle = CloseHandle::new(DecisionJob(Cell::new(None)));
    assert!(handle.needs_decision());
    assert_eq!(handle.poll(), CloseProgress::Pending);
    assert_eq!(handle.poll(), CloseProgress::Pending);
    handle.decide(CloseDecision::KeepOpen).unwrap();
    assert!(!handle.needs_decision());
    assert_eq!(handle.poll(), CloseProgress::Cancelled);
}
