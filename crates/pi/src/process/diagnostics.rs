//! Payload-free diagnostics on the existing application stderr channel.
use std::{
    io::Write,
    sync::{OnceLock, mpsc},
};

use serde_json::{Value, json};

use crate::{
    domain::SessionId,
    protocol::{DecodedRecord, PiEvent},
};

// At most this many pending records plus one being written, process-wide.
const QUEUE_CAPACITY: usize = 256;

struct DiagnosticSink {
    sender: mpsc::SyncSender<Value>,
}

impl DiagnosticSink {
    fn start(writer: impl Write + Send + 'static) -> std::io::Result<Self> {
        let (sender, receiver) = mpsc::sync_channel::<Value>(QUEUE_CAPACITY);
        // Detach: teardown and process exit must never wait for blocked stderr.
        // No runtime worker owns this thread or its JoinHandle.
        std::thread::Builder::new()
            .name("minipi-diagnostics".into())
            .spawn(move || {
                let mut writer = writer;
                for record in receiver {
                    if writer.write_all(format!("{record}\n").as_bytes()).is_err() {
                        break;
                    }
                }
            })?;
        Ok(Self { sender })
    }

    fn emit(&self, record: Value) -> bool {
        // Full/disconnected sinks drop new records. Never wait for IO.
        self.sender.try_send(record).is_ok()
    }
}

/// Callers must never pass raw messages, errors or commands.
/// Best effort: full, failed or unavailable sinks discard records.
pub fn emit(session: &SessionId, generation: u64, fields: Value) {
    static SINK: OnceLock<Option<DiagnosticSink>> = OnceLock::new();
    if let Some(sink) = SINK.get_or_init(|| DiagnosticSink::start(std::io::stderr()).ok()) {
        sink.emit(envelope(session, generation, fields));
    }
}

fn envelope(session: &SessionId, generation: u64, fields: Value) -> Value {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let elapsed_ms = START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_millis();
    let timestamp_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    json!({"diagnostic":"minipi.runtime", "timestamp_ms":timestamp_ms, "elapsed_ms":elapsed_ms,
        "host_pid":std::process::id(), "session":session.0, "generation":generation, "fields":fields})
}

pub fn event_fields(event: &PiEvent) -> Option<Value> {
    Some(match event {
        PiEvent::AgentStart => json!({"event":"agent_start"}),
        PiEvent::AgentEnd { will_retry } => json!({"event":"agent_end", "will_retry":will_retry}),
        PiEvent::AgentSettled => json!({"event":"agent_settled"}),
        PiEvent::MessageEnd { message } => json!({"event":"message_end", "stop_reason":
            match message.stop_reason.as_deref() {
                Some(value @ ("stop" | "length" | "toolUse" | "error" | "aborted")) => Some(value),
                Some(_) => Some("unknown"), None => None,
            }, "is_assistant":message.role == crate::protocol::MessageRole::Assistant, "is_error":message.is_error, "has_error_message":message.error_message.is_some()}),
        PiEvent::CompactionStart { .. } => json!({"event":"compaction_start"}),
        PiEvent::CompactionEnd {
            aborted,
            will_retry,
            error_message,
            ..
        } => json!({
            "event":"compaction_end", "aborted":aborted, "will_retry":will_retry,
            "has_error_message":error_message.is_some()}),
        PiEvent::RetryStart { raw } => json!({"event":"retry_start",
            "attempt":raw.get("attempt").and_then(Value::as_u64),
            "max_attempts":raw.get("maxAttempts").and_then(Value::as_u64),
            "delay_ms":raw.get("delayMs").and_then(Value::as_u64)}),
        PiEvent::RetryEnd { success, .. } => json!({"event":"retry_end", "success":success}),
        _ => return None,
    })
}

pub(super) fn record_fields(record: &DecodedRecord) -> Option<Value> {
    match record {
        DecodedRecord::Event(event) => event_fields(event),
        DecodedRecord::Response(response) if response.command.as_deref() == Some("get_state") => {
            let mut fields = json!({"event":"get_state", "success":response.success,
                "has_error":response.error.is_some(), "request_id":request_id(response.id.as_deref())});
            if let Some(data) = &response.data {
                for key in [
                    "isStreaming",
                    "isCompacting",
                    "autoCompactionEnabled",
                    "autoRetryEnabled",
                ] {
                    if let Some(value) = data.get(key).and_then(Value::as_bool) {
                        fields[key] = json!(value);
                    }
                }
                for key in ["pendingMessageCount", "messageCount", "retryAttempt"] {
                    if let Some(value) = data.get(key).and_then(Value::as_u64) {
                        fields[key] = json!(value);
                    }
                }
            }
            Some(fields)
        }
        _ => None,
    }
}

pub(super) fn request_id(id: Option<&str>) -> Option<&str> {
    id.filter(|id| {
        id.len() <= 32
            && id.strip_prefix("gui-").is_some_and(|suffix| {
                !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit())
            })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::decode_record;
    #[test]
    fn blocked_writer_bounds_queue_and_does_not_block_emit_or_sink_drop() {
        use std::time::Duration;
        struct BlockedWriter {
            entered: Option<mpsc::Sender<()>>,
            release: mpsc::Receiver<()>,
            output: Vec<u8>,
            finished: mpsc::Sender<Vec<u8>>,
        }
        impl Write for BlockedWriter {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                if let Some(entered) = self.entered.take() {
                    entered.send(()).unwrap();
                    self.release.recv().unwrap();
                }
                self.output.extend_from_slice(bytes);
                Ok(bytes.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        impl Drop for BlockedWriter {
            fn drop(&mut self) {
                let _ = self.finished.send(std::mem::take(&mut self.output));
            }
        }
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let (finished_tx, finished_rx) = mpsc::channel();
        let sink = DiagnosticSink::start(BlockedWriter {
            entered: Some(entered_tx),
            release: release_rx,
            output: Vec::new(),
            finished: finished_tx,
        })
        .unwrap();
        assert!(sink.emit(json!({"index":0})));
        entered_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        let (done_tx, done_rx) = mpsc::channel();
        let producer = std::thread::spawn(move || {
            let accepted = (1..=QUEUE_CAPACITY)
                .filter(|i| sink.emit(json!({"index":i})))
                .count();
            let rejected = (0..10000)
                .filter(|_| !sink.emit(json!({"discard":true})))
                .count();
            drop(sink); // Must finish even while its writer remains blocked.
            done_tx.send((accepted, rejected)).unwrap();
        });
        let result = done_rx.recv_timeout(Duration::from_secs(2));
        // Release even on failure so the test does not strand a blocked writer.
        release_tx.send(()).unwrap();
        assert_eq!(result.unwrap(), (QUEUE_CAPACITY, 10000));
        producer.join().unwrap();
        let bytes = finished_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        let records: Vec<Value> = String::from_utf8(bytes)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(records.len(), QUEUE_CAPACITY + 1);
        for (index, record) in records.iter().enumerate() {
            assert_eq!(record["index"], index);
        }
    }

    #[test]
    fn envelope_correlates_session_generation_and_time_across_lifecycle() {
        let session = SessionId("diagnostics-session".into());
        let events = [
            PiEvent::AgentStart,
            PiEvent::AgentEnd { will_retry: false },
            PiEvent::AgentSettled,
        ];
        for event in events {
            let record = envelope(&session, 42, event_fields(&event).unwrap());
            assert_eq!(record["session"], "diagnostics-session");
            assert_eq!(record["generation"], 42);
            assert_eq!(record["host_pid"], std::process::id());
            assert!(record["timestamp_ms"].as_u64().unwrap() > 0);
            assert!(record["elapsed_ms"].is_u64());
        }
        let record = envelope(&session, 43, json!({"event":"agent_start"}));
        assert_eq!(record["generation"], 43);
    }
    #[test]
    fn lifecycle_metadata_does_not_leak_payloads_or_errors() {
        let record = decode_record(json!({"type":"message_end", "message":{
            "role":"assistant", "content":[{"type":"text","text":"SECRET_BODY"}],
            "stopReason":"error", "errorMessage":"Bearer SECRET_TOKEN"}}));
        let fields = record_fields(&record).unwrap();
        assert_eq!(fields["stop_reason"], "error");
        assert_eq!(fields["has_error_message"], true);
        assert!(!fields.to_string().contains("SECRET"));
        let state = decode_record(
            json!({"type":"response", "command":"get_state", "id":"SECRET_ID",
            "success":true, "data":{"isStreaming":true,"pendingMessageCount":2,"sessionId":"SECRET_ID",
            "apiKey":"SECRET_KEY","messages":["SECRET_BODY"],"model":{"apiKey":"SECRET_KEY"}}}),
        );
        let fields = record_fields(&state).unwrap();
        assert_eq!(fields["isStreaming"], true);
        assert_eq!(fields["pendingMessageCount"], 2);
        assert!(fields["request_id"].is_null());
        assert!(!fields.to_string().contains("SECRET"));
        assert_eq!(request_id(Some("gui-12")), Some("gui-12"));
        for event in [
            PiEvent::RetryStart {
                raw: json!({"attempt":2,"delayMs":300,"error":"SECRET"}),
            },
            PiEvent::CompactionEnd {
                result: Some(json!({"summary":"SECRET"})),
                aborted: true,
                will_retry: false,
                error_message: Some("SECRET".into()),
                raw: json!({"secret":"SECRET"}),
            },
        ] {
            assert!(!event_fields(&event).unwrap().to_string().contains("SECRET"));
        }
    }
}
