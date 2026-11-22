use serde_json::json;

use super::OfflineSettings;
use crate::pi::{history::saved::RecordedSelection, protocol::ThinkingLevel};

#[test]
fn installed_sdk_discovery_regressions() {
    use std::{
        io::Read as _,
        process::{Command, Stdio},
    };
    let mut child =
        Command::new(std::env::var_os("OCTARIUM_NODE_PATH").unwrap_or_else(|| "node".into()))
            .arg("--test")
            .arg(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/node/offline-settings.test.mjs"
            ))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("could not start Node SDK discovery regression tests");
    // Keep draining after the diagnostic limit so verbose failures cannot block Node.
    let drain = |mut pipe: Box<dyn std::io::Read + Send>| {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let mut buffer = [0; 8192];
            loop {
                let count = pipe.read(&mut buffer).expect("could not read Node tests");
                if count == 0 {
                    return bytes;
                }
                let retained = count.min((1024 * 1024_usize).saturating_sub(bytes.len()));
                bytes.extend_from_slice(&buffer[..retained]);
            }
        })
    };
    let stdout = drain(Box::new(child.stdout.take().expect("piped stdout")));
    let stderr = drain(Box::new(child.stderr.take().expect("piped stderr")));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    let mut timed_out = false;
    loop {
        if child
            .try_wait()
            .expect("could not poll Node tests")
            .is_some()
        {
            break;
        }
        if std::time::Instant::now() >= deadline {
            let _ = child.kill();
            timed_out = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let status = child.wait().expect("could not collect Node tests");
    let stdout = stdout.join().expect("Node stdout reader failed");
    let stderr = stderr.join().expect("Node stderr reader failed");
    assert!(
        !timed_out && status.success(),
        "Node SDK discovery tests failed (timed out: {timed_out}): {}\n{}",
        String::from_utf8_lossy(&stdout),
        String::from_utf8_lossy(&stderr)
    );
}

#[test]
fn saved_message_defaults_use_continuation_for_recorded_and_fallback_models() {
    let data: OfflineSettings = serde_json::from_value(json!({
        "models":[{"provider":"p","id":"a","name":"A","reasoning":true}],
        "capabilities":[{"model":{"provider":"p","modelId":"a"},"levels":["low","high"],
            "defaultThinking":"high","continuationThinking":"low","isVirtual":false}],
        "default":{"model":{"provider":"p","modelId":"a"},"thinking":"high"}
    }))
    .unwrap();
    for model in [None, Some(data.models[0].identity())] {
        for has_messages in [false, true] {
            for thinking in [None, Some(ThinkingLevel::Max)] {
                let recorded = RecordedSelection {
                    model: model.clone(),
                    thinking: thinking.clone(),
                    has_messages,
                    ..Default::default()
                };
                let selected = OfflineSettings::selection(
                    &data.models,
                    &data.capabilities,
                    &data.default,
                    Some(&recorded),
                    "s",
                );
                assert_eq!(
                    selected.model.as_ref().unwrap().identity(),
                    data.models[0].identity()
                );
                assert_eq!(
                    selected.thinking_level,
                    thinking.or(Some(if has_messages {
                        ThinkingLevel::Low
                    } else {
                        ThinkingLevel::High
                    }))
                );
            }
        }
    }
}

#[test]
fn unavailable_registered_virtual_model_keeps_identity_without_forcing_fallback_thinking() {
    let data: OfflineSettings = serde_json::from_value(json!({
        "models":[{"provider":"physical","id":"answer","name":"Answer","reasoning":true}],
        "capabilities":[{"model":{"provider":"router","modelId":"auto"},
            "levels":["low"],"defaultThinking":"low","continuationThinking":"low","isVirtual":true}],
        "default":{"model":{"provider":"physical","modelId":"answer"},"thinking":"high"}
    })).unwrap();
    let mut recorded = RecordedSelection {
        model: Some(data.models[0].identity()),
        preceding_model_change: Some(data.capabilities[0].model.clone()),
        has_messages: true,
        ..Default::default()
    };
    assert_eq!(
        OfflineSettings::recorded_identity(&data.capabilities, Some(&recorded)),
        Some(&data.capabilities[0].model)
    );
    let select = |recorded: &RecordedSelection| {
        OfflineSettings::selection(
            &data.models,
            &data.capabilities,
            &data.default,
            Some(recorded),
            "s",
        )
    };
    let selected = select(&recorded);
    assert!(selected.model.is_none());
    assert!(selected.thinking_level.is_none());
    recorded.thinking = Some(ThinkingLevel::High);
    assert_eq!(select(&recorded).thinking_level, Some(ThinkingLevel::High));
}
