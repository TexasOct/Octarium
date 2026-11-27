use std::os::unix::fs::PermissionsExt;

use super::*;

fn fixture(mac: bool) -> (tempfile::TempDir, RuntimeOptions, PathBuf) {
    let temp = tempfile::Builder::new()
        .prefix("runtime spaces é ")
        .tempdir()
        .unwrap();
    let executable = temp.path().join(if mac {
        "Octarium.app/Contents/MacOS/octarium-ui"
    } else {
        "usr/bin/octarium-ui"
    });
    std::fs::create_dir_all(executable.parent().unwrap()).unwrap();
    let root = temp.path().join("user installation");
    std::fs::create_dir_all(root.join("bin")).unwrap();
    let root = root.canonicalize().unwrap();
    let package = root.join("node_modules/@earendil-works/pi-coding-agent");
    std::fs::create_dir_all(package.join("dist/bundle")).unwrap();
    let entrypoint = package.join("dist/bundle/cli.js");
    std::fs::write(&entrypoint, "").unwrap();
    let probe = serde_json::json!({"node":root.join("bin/node"), "package": package, "entrypoint":entrypoint, "node_version":"24.18.0", "pi_version":"1.4.0", "pi_ai_version":"1.4.0"});
    let script = format!(
        "#!/bin/sh\nif [ \"$1\" = --input-type=module ]; then\nprintf '%s' '{}'\nelse\nprintf '%s\\n' \"$@\"\nfi\n",
        probe.to_string().replace('\'', "'\\''")
    );
    std::fs::write(root.join("bin/node"), script).unwrap();
    std::fs::set_permissions(
        root.join("bin/node"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    (
        temp,
        RuntimeOptions {
            executable,
            node: None,
            pi: None,
            sdk: None,
            path: root.join("bin").into_os_string(),
            search: Vec::new(),
        },
        root,
    )
}

#[test]
fn relocated_mac_and_linux_launch_absolute_argv_with_spaces() {
    for mac in [true, false] {
        let (_temp, options, root) = fixture(mac);
        let runtime = resolve(&options).unwrap();
        assert_eq!(runtime.node, root.join("bin/node"));
        let output = runtime
            .launch()
            .command()
            .args(["--mode", "rpc", "--session-dir", "/a directory/é"])
            .output()
            .unwrap();
        let args = String::from_utf8(output.stdout).unwrap();
        assert_eq!(
            args.lines().collect::<Vec<_>>(),
            vec![
                runtime.entrypoint.to_str().unwrap(),
                "--mode",
                "rpc",
                "--session-dir",
                "/a directory/é"
            ]
        );
        assert!(
            runtime
                .helper_command()
                .get_envs()
                .any(|(key, value)| key == "OCTARIUM_PI_SDK_PATH"
                    && value == Some(runtime.package.as_os_str()))
        );
    }
}
#[test]
fn installed_layout_does_not_require_or_select_a_payload() {
    for mac in [true, false] {
        let (_temp, options, root) = fixture(mac);
        // Octarium-only packaging creates no runtime payload. Even a stale
        // payload from an older install must not supersede user discovery.
        assert!(resolve(&options).is_ok());
        let stale = options
            .executable
            .parent()
            .unwrap()
            .join("../Resources/runtime");
        std::fs::create_dir_all(&stale).unwrap();
        std::fs::write(stale.join("manifest.json"), "invalid historical payload").unwrap();
        assert!(resolve(&options).is_ok());
        assert_eq!(resolve(&options).unwrap().node, root.join("bin/node"));
        let mut missing = options.clone();
        missing.path = OsString::new();
        assert!(resolve(&missing).unwrap_err().contains("node"));
    }
}
#[test]
fn invalid_partial_overrides_never_fall_back() {
    let (_temp, mut options, root) = fixture(false);
    options.node = Some("/missing/explicit-node".into());
    assert!(resolve(&options).unwrap_err().contains("explicit-node"));
    options.node = Some(root.join("bin/node").into_os_string());
    options.pi = Some("/missing/explicit-pi".into());
    assert!(resolve(&options).unwrap_err().contains("explicit-pi"));
}
