use std::os::unix::fs::PermissionsExt;

use super::*;

fn fixture(kind: TerminalAgentKind) -> (tempfile::TempDir, Context, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = fs::canonicalize(dir.path()).unwrap();
    let program = root.join("agent");
    fs::write(&program, "#!/bin/sh\nprintf '%s\\n' '{}'\n").unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    let context = Context::capture(kind, &program, &root).unwrap();
    (dir, context, root)
}

#[test]
fn opaque_restore_binds_kind_workspace_executable_and_environment() {
    let (_dir, context, root) = fixture(TerminalAgentKind::Pi);
    let mut events = vec![O::ResumeLocator {
        locator: native("session-one", Some(&root.join("s.jsonl"))),
    }];
    context.wrap(&mut events);
    let O::ResumeLocator { locator: Some(raw) } = &events[0] else {
        panic!()
    };
    let restore = TerminalAgentRestore::new(TerminalAgentKind::Pi).with_locator(Some(raw.clone()));
    let (captured, session) = decode(&restore, &root).unwrap();
    assert_eq!(session.id, "session-one");
    captured.validate_environment().unwrap();
    let mut changed = captured.clone();
    changed
        .environment
        .insert("CODEX_HOME".into(), "/different".into());
    assert!(changed.validate_environment().is_err());
    assert!(decode(&restore, &root.join("missing")).is_err());
    assert!(
        decode(
            &TerminalAgentRestore::new(TerminalAgentKind::Codex).with_locator(Some(raw.clone())),
            &root
        )
        .is_err()
    );
    assert!(decode(&TerminalAgentRestore::new(TerminalAgentKind::Pi), &root).is_err());
    assert!(native("--last", None).is_none());
    assert!(native("id", Some(Path::new("relative"))).is_none());
}

#[test]
fn transcript_preflight_requires_the_exact_native_header_and_existing_file() {
    for (kind, header) in [
        (
            TerminalAgentKind::Pi,
            serde_json::json!({"type":"session","id":"same"}),
        ),
        (
            TerminalAgentKind::Codex,
            serde_json::json!({"type":"session_meta","payload":{"id":"same"}}),
        ),
        (
            TerminalAgentKind::ClaudeCode,
            serde_json::json!({"type":"user","sessionId":"same"}),
        ),
    ] {
        let (_dir, context, root) = fixture(kind);
        let file = root.join("session.jsonl");
        let session = NativeSession {
            id: "same".into(),
            file: Some(file.clone()),
        };
        assert!(context.preflight(&session).is_err());
        fs::write(&file, format!("{header}\n")).unwrap();
        context.preflight(&session).unwrap();
        assert!(
            context
                .preflight(&NativeSession {
                    id: "foreign".into(),
                    file: Some(file.clone())
                })
                .is_err()
        );
        fs::write(&file, "{\"type\":\"message\",\"id\":\"same\"}\n").unwrap();
        assert!(context.preflight(&session).is_err());
    }
}

#[test]
fn opencode_preflight_never_treats_missing_session_as_create_permission() {
    let (_dir, context, root) = fixture(TerminalAgentKind::OpenCode);
    let script = "#!/bin/sh\n[ \"$1\" = --standalone ] && [ \"$2\" = api ] && [ \"$3\" = session.get ] && [ \"$4\" = --param ] || exit 2\nprintf '%s\\n' '{\"data\":{\"id\":\"ses-one\"}}'\n";
    fs::write(context.executable(), script).unwrap();
    context
        .preflight(&NativeSession {
            id: "ses-one".into(),
            file: None,
        })
        .unwrap();
    assert!(
        context
            .preflight(&NativeSession {
                id: "missing".into(),
                file: None
            })
            .is_err()
    );
    fs::write(
        context.executable(),
        "#!/bin/sh\nprintf '%s\\n' '{\"data\":{\"id\":\"ses-one\"}}'\nexit 1\n",
    )
    .unwrap();
    assert!(
        context
            .preflight(&NativeSession {
                id: "ses-one".into(),
                file: None
            })
            .is_err()
    );
    assert!(!root.join("created-session").exists());
}
