use super::*;

#[test]
fn independent_observer_never_hides_or_guesses_links_to_native_inventory() {
    let inventory: SubagentSnapshot = serde_json::from_value(serde_json::json!({
        "kind":"pi-subagents.async-status-snapshot","version":1,"generatedAt":1,
        "caps":{"maxRuns":20,"maxChildrenPerNode":8,"maxDepth":3,"maxStringLength":160,"maxSerializedBytes":32768},
        "omitted":{"runs":0,"children":0,"byteLimitExceeded":false},
        "runs":[{"id":"native-run","kind":"subagent","label":"same","state":"running","children":[]}]
    })).unwrap();
    let mut observed: ObservationSnapshot = serde_json::from_value(serde_json::json!({
        "kind":"minipi.subagents.snapshot","version":1,"ownerSessionUuid":"owner","epoch":"epoch","revision":1,
        "inventoryMode":"independent-companion", "coverage":{"complete":false,"modes":[],"limitations":[]},
        "activeExecutions":0,"omitted":{"roots":0,"nodes":0,"history":0},
        "roots":[{"identity":{"ownerSessionUuid":"owner","providerId":"pi-session-observer","runId":"session","nodeId":"capture"},
            "kind":"agent","label":"same","state":"paused","freshness":"disconnected","children":[]}]
    })).unwrap();
    let rows = inventory_rows(Some(&inventory), Some(&observed), &HashSet::new());
    assert_eq!(
        rows.len(),
        2,
        "same labels are not execution correspondence"
    );
    assert!(rows[0].observation.is_none());
    assert!(rows[1].observation.is_some());
    observed.roots.clear();
    assert_eq!(
        inventory_rows(Some(&inventory), Some(&observed), &HashSet::new()).len(),
        1
    );
}

#[test]
fn full_inventory_keeps_uncaptured_workflow_host_nested_and_only_unions_unique_foreground() {
    use serde_json::json;
    let identity = |run: &str| json!({"ownerSessionUuid":"owner","providerId":"pi-subagents","runId":run,"nodeId":"child"});
    let target = |run: &str| {
        let mut value = identity(run);
        value["epoch"] = json!("epoch");
        value
    };
    let inventory: SubagentSnapshot = serde_json::from_value(json!({"kind":"pi-subagents.async-status-snapshot","version":1,"generatedAt":1,
        "caps":{"maxRuns":20,"maxChildrenPerNode":8,"maxDepth":3,"maxStringLength":160,"maxSerializedBytes":32768},
        "observationCompanion":{"version":1,"ownerSessionUuid":"owner","epoch":"epoch"},
        "omitted":{"runs":0,"children":0,"byteLimitExceeded":false},"runs":[
            {"id":"workflow","kind":"workflow","label":"worker","state":"running","children":[
                {"id":"captured","kind":"step","label":"worker","state":"running","observationTarget":target("linked")},
                {"id":"nested","kind":"workflow","label":"nested","state":"complete","children":[{"id":"uncaptured","kind":"step","label":"worker","state":"complete"}]},
                {"id":"host","kind":"host-step","label":"CI","state":"complete","hostStep":{"kind":"ci","state":"done"}}]},
            {"id":"historical","kind":"subagent","label":"worker","state":"complete"}]})).unwrap();
    let mut observed: ObservationSnapshot = serde_json::from_value(json!({"kind":"minipi.subagents.snapshot","version":1,"ownerSessionUuid":"owner","epoch":"epoch","revision":1,"inventoryMode":"full-tree-companion",
        "coverage":{"complete":false,"modes":[],"limitations":[]},"activeExecutions":2,"omitted":{"roots":0,"nodes":0,"history":0},
        "roots":[
            {"identity":identity("linked"),"kind":"agent","execution":"foreground","label":"worker","state":"running"},
            {"identity":identity("true-foreground"),"kind":"agent","execution":"foreground","label":"worker","state":"running"},
            {"identity":identity("async-companion"),"kind":"agent","execution":"async","label":"worker","state":"running"}]})).unwrap();
    let projected = inventory_rows(Some(&inventory), Some(&observed), &HashSet::new());
    assert_eq!(projected.len(), 7);
    assert_eq!(projected.iter().filter(|r| r.depth == 0).count(), 3);
    assert_eq!(
        projected
            .iter()
            .filter(|r| r.observation.as_ref()
                == Some(&serde_json::from_value(target("linked")).unwrap()))
            .count(),
        1
    );
    assert!(projected.iter().any(|r| r.host.is_some()));
    assert!(
        projected
            .iter()
            .any(|r| r.child.as_deref() == Some("uncaptured"))
    );
    observed.roots.clear();
    assert_eq!(
        inventory_rows(Some(&inventory), Some(&observed), &HashSet::new()).len(),
        6,
        "empty bounded companion never hides full inventory"
    );
}
fn node(id: &str, label: &str, kind: SubagentNodeKind, nested: Vec<SubagentNode>) -> SubagentNode {
    SubagentNode {
        observation_target: None,
        id: id.into(),
        label: label.into(),
        kind,
        state: SubagentState::Running,
        started_at: None,
        updated_at: None,
        ended_at: None,
        activity: None,
        host_step: None,
        children: nested,
    }
}
#[test]
fn observation_copy_prefers_messages_and_preserves_literal_fallback() {
    let mut inspection: ObservationInspection = ObservationInspection {
        history: None,
        source: "exact widget source".into(),
        reply: serde_json::from_value(serde_json::json!({
            "kind":"minipi.subagents.inspect-reply", "version":1, "requestId":"copy",
            "target":{"ownerSessionUuid":"owner", "providerId":"provider",
                "runId":"run", "nodeId":"child", "epoch":"epoch"}, "revision":1,
            "messages":[{"role":"assistant", "kind":"text", "text":"structured 😀"},
                {"role":"tool", "kind":"toolResult", "text":"tool evidence"}],
            "transcript":"  conflicting literal 😀 \n",
            "fields":{"task":"absent", "transcript":"available", "output":"absent"},
            "truncated":{"task":false,"messages":0,"transcript":false,"finalOutput":false}
        }))
        .unwrap(),
    };
    assert_eq!(
        observation_source(&inspection, DetailTab::Transcript).as_deref(),
        Some("structured 😀\n\ntool evidence")
    );
    inspection.reply.messages.clear();
    assert_eq!(
        observation_source(&inspection, DetailTab::Transcript).as_deref(),
        Some("  conflicting literal 😀 \n")
    );
    inspection.reply.transcript = None;
    assert_eq!(observation_source(&inspection, DetailTab::Transcript), None);
}

#[test]
fn bounded_copy_without_typed_evidence_preserves_legacy_text_and_literal_fallback() {
    let raw = serde_json::json!({
        "kind":"minipi.subagents.inspect-reply", "version":1, "requestId":"legacy-copy",
        "target":{"ownerSessionUuid":"owner", "providerId":"provider", "runId":"run", "nodeId":"child", "epoch":"epoch"},
        "revision":1, "messages":[], "transcript":"  literal fallback 😀\n",
        "fields":{"task":"absent", "transcript":"available", "output":"absent"},
        "truncated":{"task":false,"messages":0,"transcript":false,"finalOutput":false},
        "stream":{"attempt":"legacy", "sequence":1, "sessionId":"child", "messages":[
            {"key":"one", "role":"assistant", "kind":"text", "phase":"complete", "text":"  legacy preview 😀\n",
             "rawMessage":{"content":"unadapted wire must not become UI evidence"}}
        ]}
    });
    let mut inspection = ObservationInspection {
        history: None,
        source: raw.to_string(),
        reply: serde_json::from_value(raw).unwrap(),
    };
    assert!(
        inspection.reply.stream.as_ref().unwrap().messages[0]
            .normalized
            .is_none()
    );
    assert_eq!(
        observation_source(&inspection, DetailTab::Transcript).as_deref(),
        Some("  legacy preview 😀\n")
    );
    inspection.reply.stream.as_mut().unwrap().messages.clear();
    assert_eq!(
        observation_source(&inspection, DetailTab::Transcript).as_deref(),
        Some("  literal fallback 😀\n")
    );
    inspection.reply.transcript = None;
    assert_eq!(observation_source(&inspection, DetailTab::Transcript), None);
}

#[test]
fn child_identity_is_scoped_and_single_step_fold_does_not_duplicate_nodes() {
    let fixture: SubagentSnapshot = serde_json::from_value(serde_json::json!({
        "kind":"pi-subagents.async-status-snapshot", "version":1, "generatedAt":1,
        "caps":{"maxRuns":20,"maxChildrenPerNode":8,"maxDepth":3,"maxStringLength":160,"maxSerializedBytes":32768},
        "omitted":{"runs":0,"children":0,"byteLimitExceeded":false},"runs":[]
    })).unwrap();
    let mut snapshot = fixture;
    snapshot.runs = vec![
        node(
            "one",
            "one",
            SubagentNodeKind::Subagent,
            vec![node("step:0", "one", SubagentNodeKind::Step, vec![])],
        ),
        node(
            "two",
            "two",
            SubagentNodeKind::Workflow,
            vec![node("step:0", "different", SubagentNodeKind::Step, vec![])],
        ),
        node(
            "three",
            "three",
            SubagentNodeKind::Workflow,
            vec![node("step:0", "different", SubagentNodeKind::Step, vec![])],
        ),
    ];
    let result = rows(&snapshot, &HashSet::new());
    assert_eq!(result.len(), 5);
    assert_ne!(result[2].key, result[4].key);
    assert_eq!(result[2].run, "two");
    assert_eq!(result[4].run, "three");
    let collapsed = HashSet::from([result[1].key.clone()]);
    assert_eq!(rows(&snapshot, &collapsed).len(), 4);
    snapshot.runs[0].children[0].state = SubagentState::Failed;
    assert_eq!(rows(&snapshot, &HashSet::new()).len(), 6);
}

#[test]
fn folded_step_preserves_supplied_activity_without_adding_parent_counts() {
    let mut child = node(
        "step:0",
        "Build",
        SubagentNodeKind::Step,
        vec![node("next", "Check", SubagentNodeKind::Step, vec![])],
    );
    child.activity = Some(
        serde_json::from_value(
            serde_json::json!({"turnCount":5,"toolCount":2,"currentTool":"cargo"}),
        )
        .unwrap(),
    );
    let mut parent = node("run", "Build", SubagentNodeKind::Subagent, vec![child]);
    parent.activity =
        Some(serde_json::from_value(serde_json::json!({"turnCount":7,"state":"working"})).unwrap());
    let folded = activity(&parent).unwrap();
    assert_eq!(folded.turn_count, Some(7));
    assert_eq!(folded.tool_count, Some(2));
    assert_eq!(folded.current_tool.as_deref(), Some("cargo"));
    assert_eq!(folded.state.as_deref(), Some("working"));
    assert_eq!(children(&parent).len(), 1);
}

#[test]
fn copy_uses_validated_batch_active_branch_and_original_unknown_records() {
    use serde_json::json;
    let records = json!([
        {"type":"message","id":"root","parentId":null,"message":{"role":"user","content":"original"}},
        {"type":"message","id":"abandoned","parentId":"root","message":{"role":"user","content":"excluded"}},
        {"type":"future","id":"selected","parentId":"root","opaque":{"preserve":[1,true,"literal"]}}
    ]);
    let mut inspection = SubagentInspection {
        source: "wire tail".into(),
        reply: serde_json::from_value(json!({"kind":"pi-subagents.inspect-reply","version":1,
            "requestId":"copy","asyncId":"run","messages":[]}))
        .unwrap(),
        history: Some(minipi_pi::history::entry::decode_history_batch(
            json!({"entries":records,"leafId":"selected"}),
        )),
    };
    assert_eq!(
        source(&inspection, DetailTab::Transcript),
        Some(format!("{}\n{}", records[0], records[2]))
    );
    let duplicate = inspection.history.as_ref().unwrap().entries[0].clone();
    inspection.history.as_mut().unwrap().entries.push(duplicate);
    assert_eq!(source(&inspection, DetailTab::Transcript), None);
}

#[test]
fn native_companion_preserves_stock_inventory_even_without_optional_marker() {
    let inventory: SubagentSnapshot = serde_json::from_value(serde_json::json!({
        "kind":"pi-subagents.async-status-snapshot","version":1,"generatedAt":1,
        "caps":{"maxRuns":20,"maxChildrenPerNode":8,"maxDepth":3,"maxStringLength":160,"maxSerializedBytes":32768},
        "omitted":{"runs":5,"children":3,"byteLimitExceeded":false},
        "runs":[{"id":"stock-workflow","kind":"workflow","label":"native","state":"running","children":[{"id":"uncaptured","kind":"step","label":"same","state":"complete"}]}]
    })).unwrap();
    let observed: ObservationSnapshot = serde_json::from_value(serde_json::json!({
        "kind":"minipi.subagents.snapshot","version":1,"ownerSessionUuid":"owner","epoch":"epoch","revision":1,
        "inventoryMode":"native-tree-companion","coverage":{"complete":false,"modes":[],"limitations":[]},"activeExecutions":0,
        "omitted":{"roots":0,"nodes":0,"history":0},"roots":[]
    })).unwrap();
    let rows = inventory_rows(Some(&inventory), Some(&observed), &HashSet::new());
    assert_eq!(
        rows.len(),
        2,
        "native rows must not disappear behind an empty observation companion"
    );
    assert!(
        rows.iter()
            .any(|row| row.child.as_deref() == Some("uncaptured"))
    );
}
