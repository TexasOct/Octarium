#[test]
fn experimental_acp_is_registered_alongside_pi_and_native_codex() {
    let directory = super::dependencies().agent_directory().unwrap();
    let options = directory.descriptors();
    assert_eq!(options.len(), 3);
    for key in ["pi", "codex", "codex-acp"] {
        assert!(options.iter().any(|option| option.key.as_str() == key));
    }
    assert!(
        options
            .iter()
            .any(|option| option.name == octarium_acp::agent::DISPLAY_NAME)
    );
}
