use super::*;

#[test]
fn host_adapter_file_codec_preserves_relative_and_absolute_wire() {
    let mut registry = PanelRegistry::default();
    register_file_kind(&mut registry).unwrap();
    assert!(register_file_kind(&mut registry).is_err());
    for file in [
        WorkspaceFileId::new("./src//a.rs").unwrap(),
        WorkspaceFileId::from_absolute_path("/outside/文档.md").unwrap(),
    ] {
        let key = file_key(registry.scope(), &file).unwrap();
        let saved = registry.encode_key(&key).unwrap();
        assert_eq!(
            saved,
            octarium_ui_framework::encode_panel_state(&WorkspacePanelPayload::File(file))
        );
        assert_eq!(registry.decode_key(&saved).unwrap(), Some(key));
    }
    let invalid = WorkspaceFileId::new("bad\nname").unwrap();
    assert!(file_key(registry.scope(), &invalid).is_err());
}

#[test]
fn host_adapter_file_close_waits_for_original_ready() {
    assert_eq!(
        file_close_resolution(&CloseState::Ready),
        CloseResolution::Accepted
    );
    assert_eq!(
        file_close_resolution(&CloseState::Cancelled),
        CloseResolution::Cancelled
    );
    assert_eq!(
        file_close_resolution(&CloseState::Blocked("receipt failed".into())),
        CloseResolution::Refused
    );
    for state in [
        CloseState::Deferred,
        CloseState::DecisionRequired,
        CloseState::ConflictDecisionRequired,
        CloseState::RecreateConfirmationRequired,
    ] {
        assert_eq!(file_close_resolution(&state), CloseResolution::Pending);
    }
}
