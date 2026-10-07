use super::{
    ClosePhase, Instant, RuntimeAttachError, RuntimeState, WorkspaceSwitchCommit,
    WorkspaceSwitchError, WorkspaceSwitchPrepare, resource,
};

#[test]
fn workspace_prepare_cancel_preserves_dormant_resource() {
    let mut resource = resource("session-1");
    let before = resource.runtime_generation();
    assert_eq!(
        resource.prepare_workspace_switch(7),
        Ok(WorkspaceSwitchPrepare::Ready { generation: None })
    );
    assert_eq!(resource.close_phase(), ClosePhase::Open);
    assert_eq!(resource.runtime_generation(), before);
    assert_eq!(resource.cancel_workspace_switch(7), Ok(()));
    assert_eq!(resource.close_phase(), ClosePhase::Open);
    assert_eq!(resource.runtime_generation(), before);
    assert_eq!(
        resource.commit_workspace_switch(7, None, Instant::now()),
        Err(WorkspaceSwitchError::NoPreparation)
    );
}

#[test]
fn workspace_prepare_requires_decision_and_commit_checks_generation() {
    let mut resource = resource("session-1");
    resource.attach_runtime(1).unwrap();
    resource.set_runtime_state(RuntimeState::Running);
    assert_eq!(
        resource.prepare_workspace_switch(9),
        Ok(WorkspaceSwitchPrepare::NeedsDecision {
            generation: Some(1)
        })
    );
    assert_eq!(
        resource.commit_workspace_switch(9, Some(1), Instant::now()),
        Err(WorkspaceSwitchError::DecisionRequired)
    );
    resource.approve_workspace_switch(9, Some(1)).unwrap();
    assert_eq!(resource.attach_runtime(2), Err(RuntimeAttachError::Closing));
    resource.note_exit(None);
    assert_eq!(
        resource.commit_workspace_switch(9, Some(1), Instant::now()),
        Err(WorkspaceSwitchError::StalePreparation)
    );
    assert_eq!(resource.close_phase(), ClosePhase::Open);
    assert_eq!(resource.runtime_generation(), None);
}

#[test]
fn workspace_decision_requires_fresh_preparation_after_runtime_exits() {
    let mut resource = resource("session-1");
    resource.attach_runtime(1).unwrap();
    resource.set_runtime_state(RuntimeState::Running);
    resource.prepare_workspace_switch(10).unwrap();
    resource.note_exit(None);
    assert_eq!(
        resource.commit_workspace_switch(10, Some(1), Instant::now()),
        Err(WorkspaceSwitchError::StalePreparation)
    );
    assert_eq!(
        resource.commit_workspace_switch(10, None, Instant::now()),
        Err(WorkspaceSwitchError::StalePreparation)
    );
    resource.cancel_workspace_switch(10).unwrap();
    assert_eq!(
        resource.prepare_workspace_switch(11),
        Ok(WorkspaceSwitchPrepare::Ready { generation: None })
    );
    assert_eq!(
        resource.commit_workspace_switch(11, None, Instant::now()),
        Ok(WorkspaceSwitchCommit::Released)
    );
}

#[test]
fn workspace_commit_releases_dormant_only_after_approval() {
    let mut resource = resource("session-1");
    assert_eq!(
        resource.prepare_workspace_switch(11),
        Ok(WorkspaceSwitchPrepare::Ready { generation: None })
    );
    assert_eq!(
        resource.commit_workspace_switch(11, None, Instant::now()),
        Ok(WorkspaceSwitchCommit::Released)
    );
    assert_eq!(resource.close_phase(), ClosePhase::Closed);
}

#[test]
fn workspace_preflight_is_pure_and_new_work_requires_approval() {
    let mut resource = resource("session-1");
    resource.attach_runtime(1).unwrap();
    resource.set_runtime_state(RuntimeState::Idle);
    resource.prepare_workspace_switch(55).unwrap();
    assert_eq!(resource.validate_workspace_switch(55, Some(1)), Ok(()));
    assert_eq!(resource.close_phase(), ClosePhase::Open);
    assert_eq!(resource.runtime_generation(), Some(1));
    resource.set_runtime_state(RuntimeState::Running);
    assert_eq!(
        resource.validate_workspace_switch(55, Some(1)),
        Err(WorkspaceSwitchError::DecisionRequired)
    );
    assert_eq!(
        resource.commit_workspace_switch(55, Some(1), Instant::now()),
        Err(WorkspaceSwitchError::DecisionRequired)
    );
    resource.approve_workspace_switch(55, Some(1)).unwrap();
    assert_eq!(resource.validate_workspace_switch(55, Some(1)), Ok(()));
    assert_eq!(
        resource.cancel_workspace_switch(54),
        Err(WorkspaceSwitchError::StalePreparation)
    );
    resource.cancel_workspace_switch(55).unwrap();
    assert_eq!(resource.close_phase(), ClosePhase::Open);
    assert_eq!(resource.runtime_generation(), Some(1));
}
