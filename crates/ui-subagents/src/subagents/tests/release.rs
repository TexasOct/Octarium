//! Finished rows leave the list after the linger window; the retained snapshot
//! and any inspected row keep their place.
use super::*;

fn publish(source: &mut SessionSource, cx: &mut VisualTestContext, build: &str) {
    let mut snapshot: octarium_domain::session::subagents::SubagentSnapshot = serde_json::from_value(
        json!({
            "kind":"pi-subagents.async-status-snapshot","version":1,"generatedAt":2,
            "caps":{"maxRuns":20,"maxChildrenPerNode":8,"maxDepth":3,"maxStringLength":160,"maxSerializedBytes":32768},
            "omitted":{"runs":0,"children":0,"byteLimitExceeded":false},
            "runs":[
                {"id":"one","kind":"subagent","label":"Build","state":build,"children":[
                    {"id":"step:0","kind":"step","label":"Build","state":build}]},
                {"id":"two","kind":"workflow","label":"Review","state":"running","children":[
                    {"id":"step:0","kind":"step","label":"Check","state":"queued"}]}
            ]
        }),
    )
    .unwrap();
    let observed = super::support::link_companion(&mut snapshot);
    source.update(cx, |authority| {
        authority.apply_session_event(
            (PiEvent::Subagents(SubagentEvent::Snapshot(Some(Box::new(snapshot))))).into(),
        );
        authority
            .conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Observation(
                ObservationEvent::Snapshot(Some(Box::new(observed))),
            )));
    });
    draw(cx);
}

fn labels(surface: &Entity<SubagentsSurface>, cx: &VisualTestContext) -> Vec<String> {
    surface.read_with(cx, |surface, _| {
        surface
            .display_rows()
            .into_iter()
            .map(|row| row.label)
            .collect()
    })
}

#[gpui_kit::test]
fn finished_row_leaves_the_list_after_the_linger_window(cx: &mut TestAppContext) {
    let (surface, mut source, _, cx) = setup(cx);
    publish(&mut source, cx, "complete");
    assert_eq!(
        labels(&surface, cx),
        ["Build", "Check"],
        "a finished row keeps its place while the window is open"
    );
    let retained = surface.read_with(cx, |surface, _| {
        surface
            .rows(&Default::default())
            .into_iter()
            .map(|row| row.key)
            .collect::<Vec<_>>()
    });
    surface.update(cx, |surface, cx| {
        surface.set_finished_linger(std::time::Duration::ZERO, cx)
    });
    draw(cx);
    assert_eq!(
        labels(&surface, cx),
        ["Check"],
        "only the finished row is released"
    );
    assert_eq!(
        surface.read_with(cx, |surface, _| {
            surface
                .rows(&Default::default())
                .into_iter()
                .map(|row| row.key)
                .collect::<Vec<_>>()
        }),
        retained,
        "the producer's tree is untouched by the display window"
    );
}

#[gpui_kit::test]
fn finished_child_waits_for_its_running_parent(cx: &mut TestAppContext) {
    let (surface, mut source, _, cx) = setup(cx);
    publish(&mut source, cx, "complete");
    toggle_tree(cx);
    surface.update(cx, |surface, cx| {
        surface.set_finished_linger(std::time::Duration::ZERO, cx)
    });
    draw(cx);
    // `one` is a finished run, so its folded step leaves with it; `two` is still
    // running and keeps its queued step in the tree.
    let keys = surface.read_with(cx, |surface, _| {
        surface
            .display_rows()
            .into_iter()
            .map(|row| row.key)
            .collect::<Vec<_>>()
    });
    assert_eq!(keys, ["/3:two", "/3:two/6:step:0"]);
}

#[gpui_kit::test]
fn inspected_row_survives_its_release_window(cx: &mut TestAppContext) {
    let (surface, mut source, requests, cx) = setup(cx);
    publish(&mut source, cx, "complete");
    cx.update(|window, cx| window.click("sa-node-/3:one", cx));
    draw(cx);
    let request = requests.borrow()[0].clone();
    emit(&mut source, reply(&request, "exact task\n"), cx);
    surface.update(cx, |surface, cx| {
        surface.set_finished_linger(std::time::Duration::ZERO, cx)
    });
    draw(cx);
    let visible = labels(&surface, cx);
    assert!(
        visible.contains(&"Build".to_owned()),
        "the row being inspected stays visible: {visible:?}"
    );
    surface.update(cx, |surface, cx| surface.close_inspection(cx));
    draw(cx);
    assert_eq!(labels(&surface, cx), ["Check"]);
}
